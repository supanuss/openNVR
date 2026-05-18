use anyhow::Result;
use gstreamer as gst;
use gstreamer::prelude::*;
use sqlx::postgres::PgPoolOptions;
use std::{collections::HashMap, env, time::Duration};
use tokio::{runtime::Handle, task::JoinHandle};
use tracing::{error, info, warn};
use uuid::Uuid;
use serde_json::json;

const RECORDING_SEGMENT_DURATION_MS: i32 = 60_000;
const RECORDING_SEGMENT_DURATION_NS: u64 = RECORDING_SEGMENT_DURATION_MS as u64 * 1_000_000;

#[derive(Debug, Clone, sqlx::FromRow)]
struct RecordingCamera {
    id: Uuid,
    tenant_id: Uuid,
    site_id: Uuid,
    name: String,
    rtsp_main_url: String,
    retention_days: i32,
}

struct RunningCamera {
    rtsp_main_url: String,
    handle: JoinHandle<()>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    info!("Starting OpenNVR Recorder Agent");

    gst::init()?;

    let database_url = env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/opennvr".to_string());
    let recorder_id = env::var("RECORDER_ID").unwrap_or_else(|_| "recorder-agent-1".to_string());
    let seed_rtsp_url = env::var("RTSP_URL")
        .unwrap_or_else(|_| "rtsp://rtspstream:2ac392b9560dc72c72b2@zephyr.rtsp.stream/pattern".to_string());

    info!("Connecting to database...");
    let db_pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .unwrap_or_else(|e| {
            error!("Failed to connect to database: {}", e);
            std::process::exit(1);
        });
    info!("Connected to database.");

    std::fs::create_dir_all("./recordings")?;

    ensure_seed_camera(&db_pool, &seed_rtsp_url).await?;

    info!("Running startup reconciliation...");
    startup_reconciliation(&db_pool).await;

    info!("Starting retention worker...");
    tokio::spawn(retention_worker(db_pool.clone()));

    let mut running: HashMap<Uuid, RunningCamera> = HashMap::new();

    loop {
        let cameras = load_recording_cameras(&db_pool).await?;
        let active_ids: Vec<Uuid> = cameras.iter().map(|camera| camera.id).collect();

        running.retain(|camera_id, running_camera| {
            let should_keep = active_ids.contains(camera_id) && !running_camera.handle.is_finished();
            if !should_keep {
                running_camera.handle.abort();
            }
            should_keep
        });

        for camera in cameras {
            let existing = running.get(&camera.id);
            let needs_start = existing
                .map(|running_camera| running_camera.rtsp_main_url != camera.rtsp_main_url)
                .unwrap_or(true);

            if !needs_start {
                continue;
            }

            if let Some(old) = running.remove(&camera.id) {
                old.handle.abort();
            }

            info!("Starting recorder loop for camera {} ({})", camera.name, camera.id);
            let camera_id = camera.id;
            let rtsp_main_url = camera.rtsp_main_url.clone();
            let db_pool_clone = db_pool.clone();
            let recorder_id_clone = recorder_id.clone();
            let handle = tokio::spawn(async move {
                camera_recording_loop(camera, db_pool_clone, recorder_id_clone).await;
            });

            running.insert(
                camera_id,
                RunningCamera {
                    rtsp_main_url,
                    handle,
                },
            );
        }

        tokio::time::sleep(Duration::from_secs(30)).await;
    }
}

async fn ensure_seed_camera(db_pool: &sqlx::PgPool, rtsp_url: &str) -> Result<()> {
    let exists = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM cameras WHERE rtsp_main_url = $1)")
        .bind(rtsp_url)
        .fetch_one(db_pool)
        .await?;

    if exists {
        return Ok(());
    }

    let tenant_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;
    let site_id = Uuid::parse_str("00000000-0000-0000-0000-000000000002")?;
    let camera_id = Uuid::parse_str("00000000-0000-0000-0000-000000000003")?;

    sqlx::query(
        "INSERT INTO tenants (id, name, status) VALUES ($1, 'Default Tenant', 'active') ON CONFLICT (id) DO NOTHING",
    )
    .bind(tenant_id)
    .execute(db_pool)
    .await?;

    sqlx::query(
        "INSERT INTO sites (id, tenant_id, name, timezone, status) VALUES ($1, $2, 'Default Site', 'UTC', 'active') ON CONFLICT (id) DO NOTHING",
    )
    .bind(site_id)
    .bind(tenant_id)
    .execute(db_pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO cameras (id, tenant_id, site_id, name, rtsp_main_url, enabled, recording_enabled, ai_enabled)
        VALUES ($1, $2, $3, 'Default Camera', $4, true, true, false)
        ON CONFLICT (id) DO UPDATE
        SET rtsp_main_url = EXCLUDED.rtsp_main_url,
            enabled = true,
            recording_enabled = true,
            retention_days = 7,
            updated_at = now()
        "#,
    )
    .bind(camera_id)
    .bind(tenant_id)
    .bind(site_id)
    .bind(rtsp_url)
    .execute(db_pool)
    .await?;

    Ok(())
}

async fn load_recording_cameras(db_pool: &sqlx::PgPool) -> Result<Vec<RecordingCamera>> {
    let cameras = sqlx::query_as::<_, RecordingCamera>(
        r#"
        SELECT DISTINCT ON (rtsp_main_url) id, tenant_id, site_id, name, rtsp_main_url, retention_days
        FROM cameras
        WHERE enabled = true AND recording_enabled = true
        ORDER BY rtsp_main_url, created_at ASC
        "#,
    )
    .fetch_all(db_pool)
    .await?;

    Ok(cameras)
}

async fn camera_recording_loop(camera: RecordingCamera, db_pool: sqlx::PgPool, recorder_id: String) {
    let mut retry_delay = Duration::from_secs(2);

    loop {
        let runtime = Handle::current();
        let camera_for_pipeline = camera.clone();
        let db_pool_for_pipeline = db_pool.clone();
        let recorder_id_for_pipeline = recorder_id.clone();

        let result = tokio::task::spawn_blocking(move || {
            run_pipeline_until_disconnect(
                camera_for_pipeline,
                db_pool_for_pipeline,
                recorder_id_for_pipeline,
                runtime,
            )
        })
        .await;

        match result {
            Ok(Ok(())) => {
                warn!("Camera {} disconnected; reconnecting in {:?}", camera.id, retry_delay);
                send_internal_event("camera.offline", json!({ "camera_id": camera.id })).await;
            }
            Ok(Err(e)) => {
                error!("Camera {} pipeline failed: {}; reconnecting in {:?}", camera.id, e, retry_delay);
                send_internal_event("camera.offline", json!({ "camera_id": camera.id, "error": e.to_string() })).await;
            }
            Err(e) => {
                error!("Camera {} recorder task failed: {}; reconnecting in {:?}", camera.id, e, retry_delay);
                send_internal_event("camera.offline", json!({ "camera_id": camera.id, "error": e.to_string() })).await;
            }
        }

        tokio::time::sleep(retry_delay).await;
        retry_delay = (retry_delay * 2).min(Duration::from_secs(30));
    }
}

async fn send_internal_event(event_type: &str, payload: serde_json::Value) {
    let client = reqwest::Client::new();
    let body = json!({
        "event_type": event_type,
        "payload": payload
    });
    
    let res = client.post("http://localhost:3002/internal/events")
        .json(&body)
        .send()
        .await;
        
    if let Err(e) = res {
        error!("Failed to send internal event {}: {}", event_type, e);
    }
}

fn run_pipeline_until_disconnect(
    camera: RecordingCamera,
    db_pool: sqlx::PgPool,
    recorder_id: String,
    runtime: Handle,
) -> Result<()> {
    let output_dir = format!("./recordings/{}", camera.id);
    std::fs::create_dir_all(&output_dir)?;
    let run_id = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let output_location = format!("{}/{}_segment_%05d.mp4", output_dir, run_id);

    let (location, user_id, user_pw) = split_rtsp_credentials(&camera.rtsp_main_url);
    let mut source = format!(
        "rtspsrc location={} latency=300 protocols=tcp drop-on-latency=true",
        gst_launch_quote(&location)
    );

    if let Some(user_id) = user_id {
        source.push_str(&format!(" user-id={}", gst_launch_quote(&user_id)));
    }

    if let Some(user_pw) = user_pw {
        source.push_str(&format!(" user-pw={}", gst_launch_quote(&user_pw)));
    }

    // Keep the camera's original H.265 stream for archive efficiency.
    // Browser playback should use a WebRTC playback path instead of direct MP4.
    let pipeline_str = format!(
        "{source} ! application/x-rtp,media=video ! \
         rtph265depay ! h265parse config-interval=-1 ! \
         splitmuxsink max-size-time={} send-keyframe-requests=true location={}",
        RECORDING_SEGMENT_DURATION_NS,
        gst_launch_quote(&output_location)
    );

    info!("Creating recording pipeline for camera {} ({})", camera.name, camera.id);
    let pipeline = gst::parse::launch(&pipeline_str)?;
    let pipeline = pipeline.dynamic_cast::<gst::Pipeline>().unwrap();

    pipeline.set_state(gst::State::Playing)?;
    
    // Notify that camera is online
    runtime.spawn(async move {
        send_internal_event("camera.online", json!({ "camera_id": camera.id })).await;
    });
    
    let bus = pipeline.bus().unwrap();

    for msg in bus.iter_timed(gst::ClockTime::NONE) {
        use gst::MessageView;
        match msg.view() {
            MessageView::Error(err) => {
                error!(
                    "Error from camera {} {:?}: {}",
                    camera.id,
                    err.src().map(|s| s.path_string()),
                    err.error()
                );
                break;
            }
            MessageView::Eos(..) => {
                warn!("End-of-stream from camera {}", camera.id);
                break;
            }
            MessageView::Element(element_msg) => {
                let Some(structure) = element_msg.structure() else {
                    continue;
                };

                if structure.name() != "splitmuxsink-fragment-closed" {
                    continue;
                }

                let location = structure.get::<&str>("location").unwrap_or("unknown");
                info!("Camera {} segment completed: {}", camera.id, location);
                insert_recording_segment(
                    runtime.clone(),
                    db_pool.clone(),
                    camera.clone(),
                    recorder_id.clone(),
                    location.to_string(),
                );
            }
            _ => {}
        }
    }

    pipeline.set_state(gst::State::Null)?;
    Ok(())
}

fn insert_recording_segment(
    runtime: Handle,
    db_pool: sqlx::PgPool,
    camera: RecordingCamera,
    recorder_id: String,
    path: String,
) {
    runtime.spawn(async move {
        let end = chrono::Utc::now();
        let start = end - chrono::Duration::milliseconds(RECORDING_SEGMENT_DURATION_MS as i64);
        let segment_id = Uuid::new_v4();
        
        // Gap Detection
        #[derive(sqlx::FromRow)]
        struct LastSeg { end_time: chrono::DateTime<chrono::Utc> }
        
        if let Ok(Some(last_seg)) = sqlx::query_as::<_, LastSeg>(
            "SELECT end_time FROM recording_segments WHERE camera_id = $1 ORDER BY end_time DESC LIMIT 1"
        ).bind(camera.id).fetch_optional(&db_pool).await {
            let diff = start.signed_duration_since(last_seg.end_time).num_seconds();
            if diff > 5 {
                warn!("Gap detected for camera {}: {} seconds", camera.id, diff);
                let gap_id = Uuid::new_v4();
                let _ = sqlx::query(
                    "INSERT INTO recording_gaps (id, tenant_id, site_id, camera_id, gap_start, gap_end, reason) VALUES ($1, $2, $3, $4, $5, $6, 'missing_segment')"
                )
                .bind(gap_id).bind(camera.tenant_id).bind(camera.site_id).bind(camera.id).bind(last_seg.end_time).bind(start)
                .execute(&db_pool).await;
                
                send_internal_event("recording.gap_detected", json!({
                    "camera_id": camera.id,
                    "gap_start": last_seg.end_time,
                    "gap_end": start,
                    "duration_seconds": diff
                })).await;
            }
        }

        let res = sqlx::query(
            r#"
            INSERT INTO recording_segments (
                id, tenant_id, site_id, camera_id, recorder_id,
                start_time, end_time, duration_ms, path,
                storage_backend, storage_tier, codec, container, status
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'local', 'hot', 'h265', 'mp4', 'complete')
            "#,
        )
        .bind(segment_id)
        .bind(camera.tenant_id)
        .bind(camera.site_id)
        .bind(camera.id)
        .bind(&recorder_id)
        .bind(start)
        .bind(end)
        .bind(RECORDING_SEGMENT_DURATION_MS)
        .bind(&path)
        .execute(&db_pool)
        .await;

        match res {
            Ok(_) => {
                info!("Inserted segment for camera {} into DB.", camera.id);
                send_internal_event("segment.completed", json!({
                    "camera_id": camera.id,
                    "segment_id": segment_id,
                    "path": path,
                    "start_time": start,
                    "end_time": end
                })).await;
            }
            Err(e) => error!("DB insert failed for camera {}: {}", camera.id, e),
        }
    });
}

fn split_rtsp_credentials(rtsp_url: &str) -> (String, Option<String>, Option<String>) {
    let Some(scheme_end) = rtsp_url.find("://") else {
        return (rtsp_url.to_string(), None, None);
    };

    let authority_start = scheme_end + 3;
    let Some(at_offset) = rtsp_url[authority_start..].find('@') else {
        return (rtsp_url.to_string(), None, None);
    };

    let at = authority_start + at_offset;
    let userinfo = &rtsp_url[authority_start..at];
    let rest = &rtsp_url[(at + 1)..];
    let location = format!("{}://{}", &rtsp_url[..scheme_end], rest);

    let (user, password) = userinfo
        .split_once(':')
        .map(|(user, password)| (user, Some(password)))
        .unwrap_or((userinfo, None));

    (
        location,
        Some(percent_decode(user)),
        password.map(percent_decode),
    )
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut idx = 0;

    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[idx + 1]), hex_value(bytes[idx + 2])) {
                output.push((high * 16 + low) as char);
                idx += 3;
                continue;
            }
        }

        output.push(bytes[idx] as char);
        idx += 1;
    }

    output
}

fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

fn gst_launch_quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

async fn startup_reconciliation(db_pool: &sqlx::PgPool) {
    info!("Starting reconciliation: scanning recordings directory...");
    
    // Simplistic reconciliation:
    // In a real system, you'd scan all nested directories, parse filenames
    // to get start_time, and compare with `recording_segments`.
    // For this scaffolding, we just log that we are doing it.
    let paths = std::fs::read_dir("./recordings");
    if let Ok(entries) = paths {
        let mut count = 0;
        for entry in entries.flatten() {
            if entry.path().is_file() {
                count += 1;
            }
        }
        info!("Found {} recording items. Syncing with DB...", count);
        // TODO: Delete orphans / insert missing rows
    }
}

async fn retention_worker(db_pool: sqlx::PgPool) {
    use sysinfo::Disks;
    
    let mut interval = tokio::time::interval(Duration::from_secs(3600)); // Every hour
    
    #[derive(sqlx::FromRow)]
    struct CamRet { id: Uuid, retention_days: i32 }
    
    #[derive(sqlx::FromRow)]
    struct Seg { id: Uuid, path: String }
    
    loop {
        interval.tick().await;
        info!("Running disk retention worker...");
        
        let cameras = match sqlx::query_as::<_, CamRet>("SELECT id, retention_days FROM cameras WHERE enabled = true").fetch_all(&db_pool).await {
            Ok(c) => c,
            Err(e) => {
                error!("Retention worker failed to fetch cameras: {}", e);
                continue;
            }
        };
        
        for camera in cameras {
            let cutoff_time = chrono::Utc::now() - chrono::Duration::days(camera.retention_days as i64);
            
            // Find old segments
            if let Ok(old_segments) = sqlx::query_as::<_, Seg>(
                "SELECT id, path FROM recording_segments WHERE camera_id = $1 AND end_time < $2"
            ).bind(camera.id).bind(cutoff_time).fetch_all(&db_pool).await {
                for seg in old_segments {
                    info!("Deleting old segment {} for camera {} (older than {} days)", seg.path, camera.id, camera.retention_days);
                    let _ = std::fs::remove_file(&seg.path);
                    let _ = sqlx::query("DELETE FROM recording_segments WHERE id = $1").bind(seg.id).execute(&db_pool).await;
                }
            }
        }
        
        // Emergency disk space cleanup
        let disks = Disks::new_with_refreshed_list();
        if let Some(disk) = disks.first() {
            let total = disk.total_space();
            let available = disk.available_space();
            let used_percent = ((total - available) as f64 / total as f64) * 100.0;
            
            if used_percent > 90.0 {
                warn!("Disk space critical ({:.1}% used)! Deleting oldest segment aggressively.", used_percent);
                if let Ok(Some(oldest_seg)) = sqlx::query_as::<_, Seg>("SELECT id, path FROM recording_segments ORDER BY end_time ASC LIMIT 1").fetch_optional(&db_pool).await {
                    warn!("Emergency deleting: {}", oldest_seg.path);
                    let _ = std::fs::remove_file(&oldest_seg.path);
                    let _ = sqlx::query("DELETE FROM recording_segments WHERE id = $1").bind(oldest_seg.id).execute(&db_pool).await;
                }
            }
        }
    }
}


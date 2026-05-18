use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use common::models::Camera;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use tracing::{error, info};
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    db: sqlx::PgPool,
    janus_internal_url: String,
    janus_public_url: String,
    http: Client,
}

#[derive(Debug, Serialize)]
struct LiveMountpoint {
    camera_id: Uuid,
    stream_id: i64,
    janus_url: String,
}

#[derive(Debug, Deserialize)]
struct JanusDataId {
    id: i64,
}

#[derive(Debug, Deserialize)]
struct JanusDataResponse {
    data: JanusDataId,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    info!("Starting Stream Orchestrator");

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/opennvr".to_string());
    let janus_internal_url =
        std::env::var("JANUS_INTERNAL_URL").unwrap_or_else(|_| "http://localhost:8088/janus".to_string());
    let janus_public_url =
        std::env::var("JANUS_PUBLIC_URL").unwrap_or_else(|_| "http://localhost:8088/janus".to_string());

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .unwrap_or_else(|e| {
            error!("Failed to connect to database: {}", e);
            panic!("Database connection required");
        });

    let state = Arc::new(AppState {
        db: pool,
        janus_internal_url,
        janus_public_url,
        http: Client::new(),
    });

    let app = Router::new()
        .route("/api/v1/live/{camera_id}", get(get_live_mountpoint))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = TcpListener::bind("0.0.0.0:3003").await?;
    info!("Stream Orchestrator listening on 0.0.0.0:3003");
    axum::serve(listener, app).await?;

    Ok(())
}

async fn get_live_mountpoint(
    State(state): State<Arc<AppState>>,
    Path(camera_id): Path<Uuid>,
) -> Result<Json<LiveMountpoint>, (StatusCode, String)> {
    let camera = sqlx::query_as::<_, Camera>(
        "SELECT * FROM cameras WHERE id = $1 AND enabled = true",
    )
    .bind(camera_id)
    .fetch_optional(&state.db)
    .await
    .map_err(internal_error)?
    .ok_or_else(|| (StatusCode::NOT_FOUND, "Camera not found or disabled".to_string()))?;

    let stream_id = stream_id_for_camera(camera.id);
    ensure_rtsp_mountpoint(&state, &camera, stream_id).await?;

    Ok(Json(LiveMountpoint {
        camera_id,
        stream_id,
        janus_url: state.janus_public_url.clone(),
    }))
}

fn stream_id_for_camera(camera_id: Uuid) -> i64 {
    let bytes = camera_id.as_bytes();
    let mut value = 0u64;
    for byte in bytes.iter().take(8) {
        value = (value << 8) | u64::from(*byte);
    }

    100_000 + (value % 1_900_000_000) as i64
}

async fn ensure_rtsp_mountpoint(
    state: &AppState,
    camera: &Camera,
    stream_id: i64,
) -> Result<(), (StatusCode, String)> {
    let session_id = janus_create_session(state).await?;
    let handle_id = janus_attach_streaming(state, session_id).await?;

    let info = janus_message(
        state,
        session_id,
        handle_id,
        json!({
            "request": "info",
            "id": stream_id
        }),
    )
    .await?;

    if info.pointer("/plugindata/data/streaming").and_then(Value::as_str) == Some("info") {
        return Ok(());
    }

    let create = janus_message(
        state,
        session_id,
        handle_id,
        json!({
            "request": "create",
            "type": "rtsp",
            "id": stream_id,
            "description": camera.name.as_str(),
            "is_private": false,
            "audio": false,
            "video": true,
            "url": camera.rtsp_main_url.as_str(),
            "rtsp_reconnect_delay": 5,
            "rtsp_failcheck": true
        }),
    )
    .await?;

    if create.pointer("/plugindata/data/streaming").and_then(Value::as_str) == Some("created") {
        return Ok(());
    }

    Err((
        StatusCode::BAD_GATEWAY,
        format!("Janus did not create mountpoint: {create}"),
    ))
}

async fn janus_create_session(state: &AppState) -> Result<i64, (StatusCode, String)> {
    let response = state
        .http
        .post(&state.janus_internal_url)
        .json(&json!({
            "janus": "create",
            "transaction": transaction_id()
        }))
        .send()
        .await
        .map_err(internal_error)?
        .error_for_status()
        .map_err(internal_error)?
        .json::<JanusDataResponse>()
        .await
        .map_err(internal_error)?;

    Ok(response.data.id)
}

async fn janus_attach_streaming(
    state: &AppState,
    session_id: i64,
) -> Result<i64, (StatusCode, String)> {
    let response = state
        .http
        .post(format!("{}/{}", state.janus_internal_url, session_id))
        .json(&json!({
            "janus": "attach",
            "plugin": "janus.plugin.streaming",
            "transaction": transaction_id()
        }))
        .send()
        .await
        .map_err(internal_error)?
        .error_for_status()
        .map_err(internal_error)?
        .json::<JanusDataResponse>()
        .await
        .map_err(internal_error)?;

    Ok(response.data.id)
}

async fn janus_message(
    state: &AppState,
    session_id: i64,
    handle_id: i64,
    body: Value,
) -> Result<Value, (StatusCode, String)> {
    state
        .http
        .post(format!("{}/{}/{}", state.janus_internal_url, session_id, handle_id))
        .json(&json!({
            "janus": "message",
            "transaction": transaction_id(),
            "body": body
        }))
        .send()
        .await
        .map_err(internal_error)?
        .error_for_status()
        .map_err(internal_error)?
        .json::<Value>()
        .await
        .map_err(internal_error)
}

fn transaction_id() -> String {
    Uuid::new_v4().simple().to_string()
}

fn internal_error<E: std::fmt::Display>(error: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

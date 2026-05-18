use axum::{
    routing::{get},
    Router, Json, extract::{State, Path, Query}, http::StatusCode,
};
use chrono::{DateTime, Duration, Utc};
use common::models::RecordingSegment;
use serde::Deserialize;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tower_http::services::ServeDir;
use tracing::{info, error};
use uuid::Uuid;

struct AppState {
    db: sqlx::PgPool,
}

#[derive(Debug, Deserialize)]
struct TimelineQuery {
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    info!("Starting Playback Service");

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/opennvr".to_string());

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .unwrap_or_else(|e| {
            error!("Failed to connect to database: {}", e);
            panic!("Database connection required");
        });

    let shared_state = Arc::new(AppState { db: pool });

    // Serve static files from the recordings directory
    let serve_recordings = ServeDir::new("./recordings")
        .append_index_html_on_directories(false);

    let app = Router::new()
        .route("/api/v1/timeline/{camera_id}", get(get_timeline))
        .nest_service("/recordings", serve_recordings)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(shared_state);

    let listener = TcpListener::bind("0.0.0.0:3001").await?;
    info!("Playback Service listening on 0.0.0.0:3001");
    axum::serve(listener, app).await?;

    Ok(())
}

async fn get_timeline(
    State(state): State<Arc<AppState>>,
    Path(camera_id): Path<Uuid>,
    Query(query): Query<TimelineQuery>,
) -> Result<Json<Vec<RecordingSegment>>, (StatusCode, String)> {
    let end = query.end.unwrap_or_else(Utc::now);
    let start = query.start.unwrap_or_else(|| end - Duration::hours(24));

    let segments = sqlx::query_as::<_, RecordingSegment>(
        r#"
        SELECT *
        FROM recording_segments
        WHERE camera_id = $1
          AND start_time <= $3
          AND GREATEST(end_time, start_time + (duration_ms * INTERVAL '1 millisecond')) >= $2
        ORDER BY start_time ASC
        LIMIT 10000
        "#
    )
    .bind(camera_id)
    .bind(start)
    .bind(end)
    .fetch_all(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(segments))
}

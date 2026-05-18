use axum::{
    routing::get,
    Router, Json, extract::{State, Path, ws::{Message, WebSocket, WebSocketUpgrade}}, http::StatusCode,
};
use common::models::Camera;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::{info, error};

struct AppState {
    db: sqlx::PgPool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    info!("Starting VMS API");

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/opennvr".to_string());

    let pool = match PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
    {
        Ok(pool) => {
            info!("Connected to database");
            pool
        }
        Err(e) => {
            error!("Failed to connect to database: {}", e);
            // We don't want to crash immediately if DB is down during initial setup
            // but for a real app, you might panic! here.
            panic!("Database connection required");
        }
    };

    let tenant_id = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap();
    let site_id = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap();

    sqlx::query(
        "INSERT INTO tenants (id, name, status) VALUES ($1, 'Default Tenant', 'active') ON CONFLICT (id) DO NOTHING"
    )
    .bind(tenant_id)
    .execute(&pool)
    .await?;

    sqlx::query(
        "INSERT INTO sites (id, tenant_id, name, timezone, status) VALUES ($1, $2, 'Default Site', 'UTC', 'active') ON CONFLICT (id) DO NOTHING"
    )
    .bind(site_id)
    .bind(tenant_id)
    .execute(&pool)
    .await?;

    let shared_state = Arc::new(AppState { db: pool });

    let app = Router::new()
        .route("/api/v1/cameras", get(list_cameras).post(create_camera))
        .route("/api/v1/cameras/{camera_id}", get(get_camera).patch(update_camera).delete(delete_camera))
        .route("/api/v1/edge/connect", get(edge_connect))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(shared_state);

    let listener = TcpListener::bind("0.0.0.0:3000").await?;
    info!("VMS API listening on 0.0.0.0:3000");
    axum::serve(listener, app).await?;

    Ok(())
}

async fn edge_connect(ws: WebSocketUpgrade) -> axum::response::Response {
    ws.on_upgrade(handle_edge_socket)
}

async fn handle_edge_socket(mut socket: WebSocket) {
    info!("Edge agent connected");

    while let Some(result) = socket.recv().await {
        match result {
            Ok(Message::Text(text)) => {
                info!("Received edge message: {}", text);
            }
            Ok(Message::Close(_)) => {
                info!("Edge agent disconnected");
                break;
            }
            Ok(_) => {}
            Err(e) => {
                error!("Edge websocket error: {}", e);
                break;
            }
        }
    }
}

async fn list_cameras(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<Camera>>, (StatusCode, String)> {
    let cameras = sqlx::query_as::<_, Camera>("SELECT * FROM cameras")
        .fetch_all(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(cameras))
}

use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct CreateCameraDto {
    tenant_id: Uuid,
    site_id: Uuid,
    name: String,
    rtsp_main_url: String,
    retention_days: Option<i32>,
}

#[derive(Deserialize)]
struct UpdateCameraDto {
    name: Option<String>,
    rtsp_main_url: Option<String>,
    enabled: Option<bool>,
    retention_days: Option<i32>,
}

async fn get_camera(
    State(state): State<Arc<AppState>>,
    Path(camera_id): Path<Uuid>,
) -> Result<Json<Camera>, (StatusCode, String)> {
    let camera = sqlx::query_as::<_, Camera>("SELECT * FROM cameras WHERE id = $1")
        .bind(camera_id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        
    match camera {
        Some(c) => Ok(Json(c)),
        None => Err((StatusCode::NOT_FOUND, "Camera not found".to_string())),
    }
}

async fn create_camera(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateCameraDto>,
) -> Result<(StatusCode, Json<Camera>), (StatusCode, String)> {
    let new_id = Uuid::new_v4();
    let camera = sqlx::query_as::<_, Camera>(
        r#"
        INSERT INTO cameras (id, tenant_id, site_id, name, rtsp_main_url, retention_days)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING *
        "#
    )
    .bind(new_id)
    .bind(payload.tenant_id)
    .bind(payload.site_id)
    .bind(payload.name)
    .bind(payload.rtsp_main_url)
    .bind(payload.retention_days.unwrap_or(7))
    .fetch_one(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((StatusCode::CREATED, Json(camera)))
}

async fn update_camera(
    State(state): State<Arc<AppState>>,
    Path(camera_id): Path<Uuid>,
    Json(payload): Json<UpdateCameraDto>,
) -> Result<Json<Camera>, (StatusCode, String)> {
    let camera = sqlx::query_as::<_, Camera>(
        r#"
        UPDATE cameras
        SET 
            name = COALESCE($1, name),
            rtsp_main_url = COALESCE($2, rtsp_main_url),
            enabled = COALESCE($3, enabled),
            retention_days = COALESCE($4, retention_days),
            updated_at = now()
        WHERE id = $5
        RETURNING *
        "#
    )
    .bind(payload.name)
    .bind(payload.rtsp_main_url)
    .bind(payload.enabled)
    .bind(payload.retention_days)
    .bind(camera_id)
    .fetch_one(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(camera))
}

async fn delete_camera(
    State(state): State<Arc<AppState>>,
    Path(camera_id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let result = sqlx::query("DELETE FROM cameras WHERE id = $1")
        .bind(camera_id)
        .execute(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "Camera not found".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}

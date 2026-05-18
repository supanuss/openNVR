use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct Tenant {
    pub id: Uuid,
    pub name: String,
    pub status: String,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct Site {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub timezone: String,
    pub status: String,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct Camera {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub site_id: Uuid,
    pub name: String,
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub rtsp_main_url: String,
    pub rtsp_sub_url: Option<String>,
    pub onvif_url: Option<String>,
    pub main_codec: Option<String>,
    pub sub_codec: Option<String>,
    pub enabled: bool,
    pub recording_enabled: bool,
    pub ai_enabled: bool,
    pub retention_days: i32,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct CameraAssignment {
    pub id: Uuid,
    pub camera_id: Uuid,
    pub recorder_id: String,
    pub assigned_at: Option<DateTime<Utc>>,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct RecordingSegment {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub site_id: Uuid,
    pub camera_id: Uuid,
    pub recorder_id: String,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub duration_ms: i32,
    pub path: String,
    pub storage_backend: String,
    pub storage_tier: String,
    pub codec: String,
    pub container: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub fps: Option<sqlx::types::BigDecimal>,
    pub bitrate: Option<i32>,
    pub size_bytes: Option<i64>,
    pub checksum_sha256: Option<String>,
    pub status: String,
    pub created_at: Option<DateTime<Utc>>,
}

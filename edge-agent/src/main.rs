use futures_util::{StreamExt, SinkExt};
use serde::{Deserialize, Serialize};
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use url::Url;
use tracing::{info, warn, error};
use tokio::time::{sleep, Duration};
use p2p_webrtc_agent::{WebRtcManager, WebRtcSession};
use std::sync::Arc;
use axum::{routing::post, Router, Json};
use tokio::net::TcpListener;

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case")]
enum CloudCommand {
    StartLive { camera_id: String, session_id: String },
    StartPlayback { camera_id: String, session_id: String, start_time: String, end_time: String },
    WebrtcSdp { session_id: String, sdp: String, sdp_type: String },
    WebrtcIce { session_id: String, candidate: String, sdp_mid: String, sdp_mline_index: u16 },
    Ping { session_id: String },
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case")]
enum CloudResponse {
    Register { site_id: String, token: String },
    WebrtcSdp { session_id: String, sdp: String, sdp_type: String },
    WebrtcIce { session_id: String, candidate: String, sdp_mid: String, sdp_mline_index: u16 },
    Error { message: String },
    Event { event_type: String, payload: serde_json::Value },
}

#[derive(Deserialize, Debug)]
struct InternalEvent {
    event_type: String,
    payload: serde_json::Value,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    info!("Starting Edge Agent for Cloud Connection with P2P Support");

    let webrtc_manager = Arc::new(WebRtcManager::new());
    
    // Start internal webhook server
    let app = Router::new().route("/internal/events", post(handle_internal_event));
    let listener = TcpListener::bind("0.0.0.0:3002").await?;
    info!("Internal Event Webhook listening on 0.0.0.0:3002");
    
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let cloud_url = std::env::var("CLOUD_WSS_URL")
        .unwrap_or_else(|_| "ws://localhost:3000/api/v1/edge/connect".to_string());
    let url = Url::parse(&cloud_url)?;

    loop {
        info!("Attempting outbound connection to cloud: {}", url);
        match connect_async(url.as_str()).await {
            Ok((ws_stream, response)) => {
                info!("Connected successfully. HTTP Status: {}", response.status());
                
                let (mut write, mut read) = ws_stream.split();
                
                let handshake = CloudResponse::Register {
                    site_id: "site-123".to_string(),
                    token: "secret-token".to_string(),
                };
                
                if let Ok(msg_str) = serde_json::to_string(&handshake) {
                    if let Err(e) = write.send(Message::Text(msg_str.into())).await {
                        error!("Failed to send registration: {}", e);
                    } else {
                        info!("Sent registration payload to cloud broker.");
                    }
                }

                while let Some(msg) = read.next().await {
                    match msg {
                        Ok(Message::Text(text)) => {
                            info!("Received raw command from cloud: {}", text);
                            match serde_json::from_str::<CloudCommand>(&text) {
                                Ok(cmd) => handle_cloud_command(cmd, webrtc_manager.clone()).await,
                                Err(e) => warn!("Failed to parse cloud command: {} (raw: {})", e, text),
                            }
                        }
                        Ok(Message::Close(_)) => {
                            warn!("Cloud connection closed by server.");
                            break;
                        }
                        Err(e) => {
                            error!("Error reading from websocket: {}", e);
                            break;
                        }
                        _ => {}
                    }
                }
            }
            Err(e) => {
                error!("Failed to connect to cloud: {}. Retrying in 5 seconds...", e);
            }
        }
        
        sleep(Duration::from_secs(5)).await;
    }
}

async fn handle_internal_event(Json(event): Json<InternalEvent>) -> String {
    info!("Received internal event: {} - {:?}", event.event_type, event.payload);
    // In a real system, we'd send this down the active WebSocket to the cloud.
    // For now we just log it as part of the scaffolding.
    "OK".to_string()
}

async fn handle_cloud_command(cmd: CloudCommand, webrtc: Arc<WebRtcManager>) {
    match cmd {
        CloudCommand::StartLive { camera_id, session_id } => {
            let session = WebRtcSession { session_id, camera_id: camera_id.clone() };
            // Hardcoded RTSP for scaffolding
            let rtsp_url = "rtsp://localhost:8554/stream";
            let _ = webrtc.start_live(&session, rtsp_url).await;
        }
        CloudCommand::StartPlayback { camera_id, session_id, start_time: _, end_time: _ } => {
            let session = WebRtcSession { session_id, camera_id };
            let file_path = "./recordings/example.mp4";
            let _ = webrtc.start_playback(&session, file_path).await;
        }
        CloudCommand::WebrtcSdp { session_id, sdp, sdp_type } => {
            let _ = webrtc.handle_remote_sdp(&session_id, &sdp_type, &sdp).await;
        }
        CloudCommand::WebrtcIce { session_id, candidate, sdp_mline_index, .. } => {
            let _ = webrtc.add_ice_candidate(&session_id, &candidate, sdp_mline_index).await;
        }
        CloudCommand::Ping { session_id } => {
            let _ = webrtc.ping_session(&session_id).await;
        }
    }
}

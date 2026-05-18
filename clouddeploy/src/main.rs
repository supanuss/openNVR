use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, State},
    routing::get,
    Router,
};
use dashmap::DashMap;
use futures_util::{StreamExt, SinkExt};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case")]
enum BrowserMessage {
    StartLive { camera_id: String, session_id: String, edge_id: String, mode: String },
    StartPlayback { camera_id: String, session_id: String, edge_id: String, start_time: String, end_time: String },
    WebrtcOffer { session_id: String, edge_id: String, sdp: String, sdp_type: String },
    WebrtcIce { session_id: String, edge_id: String, candidate: String, sdp_mid: String, sdp_mline_index: u16 },
    Ping { session_id: String, edge_id: String },
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case")]
enum EdgeMessage {
    Register { site_id: String, token: String },
    WebrtcAnswer { session_id: String, sdp: String, sdp_type: String },
    WebrtcIce { session_id: String, candidate: String, sdp_mid: String, sdp_mline_index: u16 },
    Event { event_type: String, payload: serde_json::Value },
    Error { message: String },
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case")]
enum CloudCommand {
    StartLive { camera_id: String, session_id: String },
    StartPlayback { camera_id: String, session_id: String, start_time: String, end_time: String },
    WebrtcSdp { session_id: String, sdp: String, sdp_type: String },
    WebrtcIce { session_id: String, candidate: String, sdp_mid: String, sdp_mline_index: u16 },
    Ping { session_id: String },
}

struct AppState {
    db: sqlx::PgPool,
    // Map edge_id -> Sender channel to send commands to Edge
    edge_connections: DashMap<String, mpsc::Sender<Message>>,
    // Map session_id -> Sender channel to send SDP/ICE back to Browser
    browser_connections: DashMap<String, mpsc::Sender<Message>>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    info!("Starting Cloud Signaling & Edge Connection Manager");

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/opennvr".to_string());

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await
        .expect("Failed to connect to database");

    let state = Arc::new(AppState {
        db: pool,
        edge_connections: DashMap::new(),
        browser_connections: DashMap::new(),
    });

    let app = Router::new()
        .route("/api/v1/edge/connect", get(edge_handler))
        .route("/api/v1/browser/connect", get(browser_handler))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3001").await?;
    info!("Signaling Server listening on 0.0.0.0:3001");
    axum::serve(listener, app).await?;

    Ok(())
}

async fn edge_handler(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> axum::response::Response {
    ws.on_upgrade(|socket| handle_edge_socket(socket, state))
}

async fn browser_handler(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> axum::response::Response {
    ws.on_upgrade(|socket| handle_browser_socket(socket, state))
}

async fn handle_edge_socket(mut socket: WebSocket, state: Arc<AppState>) {
    // Expect registration message first
    let edge_id = if let Some(Ok(Message::Text(text))) = socket.recv().await {
        if let Ok(EdgeMessage::Register { site_id, token }) = serde_json::from_str(&text) {
            info!("Edge registered with site_id: {}", site_id);
            // Mock edge_id (In production, use token to find edge_id in DB)
            let edge_id = uuid::Uuid::new_v4().to_string(); // Temporary
            edge_id
        } else {
            warn!("Invalid registration message");
            return;
        }
    } else {
        return;
    };

    let (tx, mut rx) = mpsc::channel(100);
    state.edge_connections.insert(edge_id.clone(), tx);

    let (mut sender, mut receiver) = socket.split();

    // Task to send messages from tx -> actual WebSocket
    let mut send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sender.send(msg).await.is_err() {
                break;
            }
        }
    });

    // Task to receive messages from Edge -> handle them
    let state_clone = state.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = receiver.next().await {
            if let Ok(msg) = serde_json::from_str::<EdgeMessage>(&text) {
                match msg {
                    EdgeMessage::WebrtcAnswer { session_id, sdp, sdp_type } => {
                        // Route back to Browser
                        if let Some(browser_tx) = state_clone.browser_connections.get(&session_id) {
                            let resp = serde_json::json!({
                                "action": "webrtc_answer",
                                "session_id": session_id,
                                "sdp": sdp,
                                "sdp_type": sdp_type
                            });
                            let _ = browser_tx.send(Message::Text(resp.to_string().into())).await;
                        }
                    }
                    EdgeMessage::WebrtcIce { session_id, candidate, sdp_mid, sdp_mline_index } => {
                        // Check if candidate is relay, block if p2p_only (Simplified logic here)
                        if candidate.contains("relay") {
                            warn!("Blocked relay candidate for session {}", session_id);
                            continue;
                        }
                        
                        // Route back to Browser
                        if let Some(browser_tx) = state_clone.browser_connections.get(&session_id) {
                            let resp = serde_json::json!({
                                "action": "webrtc_ice",
                                "session_id": session_id,
                                "candidate": candidate,
                                "sdp_mid": sdp_mid,
                                "sdp_mline_index": sdp_mline_index
                            });
                            let _ = browser_tx.send(Message::Text(resp.to_string().into())).await;
                        }
                    }
                    EdgeMessage::Event { event_type, payload } => {
                        info!("Edge event {}: {:?}", event_type, payload);
                    }
                    _ => {}
                }
            }
        }
    });

    tokio::select! {
        _ = (&mut send_task) => recv_task.abort(),
        _ = (&mut recv_task) => send_task.abort(),
    };

    info!("Edge {} disconnected", edge_id);
    state.edge_connections.remove(&edge_id);
}

async fn handle_browser_socket(mut socket: WebSocket, state: Arc<AppState>) {
    let session_id = uuid::Uuid::new_v4().to_string(); // In a real system, the browser would authenticate and send an ID
    
    let (tx, mut rx) = mpsc::channel(100);
    // Note: We might want to key this by a session_id provided by the browser in StartLive
    // For scaffolding, we just keep the socket open and handle messages.

    let (mut sender, mut receiver) = socket.split();

    let mut send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sender.send(msg).await.is_err() {
                break;
            }
        }
    });

    let state_clone = state.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = receiver.next().await {
            if let Ok(msg) = serde_json::from_str::<BrowserMessage>(&text) {
                match msg {
                    BrowserMessage::StartLive { camera_id, session_id, edge_id, mode } => {
                        info!("Browser requested Live for camera {} on edge {}", camera_id, edge_id);
                        state_clone.browser_connections.insert(session_id.clone(), tx.clone());
                        
                        if let Some(edge_tx) = state_clone.edge_connections.get(&edge_id) {
                            let cmd = CloudCommand::StartLive { camera_id, session_id };
                            let _ = edge_tx.send(Message::Text(serde_json::to_string(&cmd).unwrap().into())).await;
                        } else {
                            warn!("Target Edge {} is offline", edge_id);
                        }
                    }
                    BrowserMessage::WebrtcOffer { session_id, edge_id, sdp, sdp_type } => {
                        if let Some(edge_tx) = state_clone.edge_connections.get(&edge_id) {
                            let cmd = CloudCommand::WebrtcSdp { session_id, sdp, sdp_type };
                            let _ = edge_tx.send(Message::Text(serde_json::to_string(&cmd).unwrap().into())).await;
                        }
                    }
                    BrowserMessage::WebrtcIce { session_id, edge_id, candidate, sdp_mid, sdp_mline_index } => {
                        if let Some(edge_tx) = state_clone.edge_connections.get(&edge_id) {
                            let cmd = CloudCommand::WebrtcIce { session_id, candidate, sdp_mid, sdp_mline_index };
                            let _ = edge_tx.send(Message::Text(serde_json::to_string(&cmd).unwrap().into())).await;
                        }
                    }
                    BrowserMessage::Ping { session_id, edge_id } => {
                        if let Some(edge_tx) = state_clone.edge_connections.get(&edge_id) {
                            let cmd = CloudCommand::Ping { session_id };
                            let _ = edge_tx.send(Message::Text(serde_json::to_string(&cmd).unwrap().into())).await;
                        }
                    }
                    _ => {}
                }
            }
        }
    });

    tokio::select! {
        _ = (&mut send_task) => recv_task.abort(),
        _ = (&mut recv_task) => send_task.abort(),
    };

    info!("Browser socket disconnected");
    // Memory leak if we don't clean up browser_connections by session_id, 
    // but without knowing the session_ids created, we'd need a reverse map.
}

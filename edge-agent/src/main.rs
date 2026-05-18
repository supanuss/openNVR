use futures_util::{StreamExt, SinkExt};
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use url::Url;
use tracing::{info, warn, error};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    info!("Starting Edge Agent for Cloud Connection");

    // The cloud endpoint URL
    let cloud_url = std::env::var("CLOUD_WSS_URL")
        .unwrap_or_else(|_| "ws://localhost:3000/api/v1/edge/connect".to_string());
    
    let url = Url::parse(&cloud_url)?;
    info!("Attempting outbound connection to cloud: {}", url);

    // In a real scenario, this would have reconnect logic and mTLS
    match connect_async(url.as_str()).await {
        Ok((ws_stream, response)) => {
            info!("Connected successfully. HTTP Status: {}", response.status());
            
            let (mut write, mut read) = ws_stream.split();
            
            // Send an initial handshake
            let handshake = r#"{"action": "register", "site_id": "site-123", "token": "secret-token"}"#;
            write.send(Message::Text(handshake.into())).await?;
            info!("Sent registration payload to cloud broker.");

            // Listen for commands from the cloud
            while let Some(msg) = read.next().await {
                match msg {
                    Ok(Message::Text(text)) => {
                        info!("Received command from cloud: {}", text);
                        // E.g. {"command": "start_relay", "camera_id": "123", "gateway": "janus"}
                        // We would then tell the orchestrator/recorder-agent to start the stream.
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
            error!("Failed to connect to cloud: {}", e);
        }
    }

    Ok(())
}

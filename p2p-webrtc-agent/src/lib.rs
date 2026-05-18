use tracing::{info, error, warn};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, collections::HashMap, time::{Instant, Duration}};
use tokio::sync::Mutex;
use gstreamer as gst;
use gstreamer::prelude::*;

#[derive(Debug, Serialize, Deserialize)]
pub struct WebRtcSession {
    pub session_id: String,
    pub camera_id: String,
}

pub struct SessionState {
    pub pipeline: gst::Pipeline,
    pub last_activity: Instant,
}

#[derive(Clone)]
pub struct WebRtcManager {
    active_sessions: Arc<Mutex<HashMap<String, SessionState>>>,
}

impl WebRtcManager {
    pub fn new() -> Self {
        if let Err(e) = gst::init() {
            error!("Failed to initialize GStreamer: {}", e);
        }
        let manager = Self {
            active_sessions: Arc::new(Mutex::new(HashMap::new())),
        };
        
        // Start idle cleaner
        let active_sessions_clone = manager.active_sessions.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(60));
            loop {
                interval.tick().await;
                let mut sessions = active_sessions_clone.lock().await;
                let now = Instant::now();
                sessions.retain(|k, v| {
                    if now.duration_since(v.last_activity) > Duration::from_secs(15 * 60) {
                        warn!("Session {} timed out due to inactivity, closing pipeline", k);
                        let _ = v.pipeline.set_state(gst::State::Null);
                        false
                    } else {
                        true
                    }
                });
            }
        });
        
        manager
    }

    pub async fn start_live(&self, session: &WebRtcSession, rtsp_url: &str) -> Result<(), String> {
        info!("Starting Live P2P for session {} (camera: {}), url: {}", session.session_id, session.camera_id, rtsp_url);
        
        // This is the theoretical pipeline for pulling RTSP and sending to webrtcbin
        let pipeline_str = format!(
            "rtspsrc location=\"{}\" latency=100 ! rtph264depay ! h264parse ! rtph264pay ! webrtcbin name=webrtc",
            rtsp_url
        );
        
        match gst::parse::launch(&pipeline_str) {
            Ok(pipeline) => {
                let pipeline = pipeline.dynamic_cast::<gst::Pipeline>().unwrap();
                let webrtc = pipeline.by_name("webrtc").expect("webrtcbin not found");
                
                // Set STUN server
                webrtc.set_property("stun-server", "stun://stun.l.google.com:19302");
                
                // TODO: Wire up on-negotiation-needed and on-ice-candidate signals
                // using glib::closure! to send back to edge-agent / websocket
                
                if let Err(e) = pipeline.set_state(gst::State::Playing) {
                    error!("Failed to start WebRTC Live pipeline: {}", e);
                    return Err(e.to_string());
                }
                
                self.active_sessions.lock().await.insert(session.session_id.clone(), SessionState {
                    pipeline: pipeline.clone(),
                    last_activity: Instant::now(),
                });
                Ok(())
            },
            Err(e) => {
                error!("Failed to build WebRTC Live pipeline: {}", e);
                Err(e.to_string())
            }
        }
    }

    pub async fn start_playback(&self, session: &WebRtcSession, file_path: &str) -> Result<(), String> {
        info!("Starting Playback P2P for session {} (file: {})", session.session_id, file_path);
        
        let pipeline_str = format!(
            "filesrc location=\"{}\" ! qtdemux ! h264parse ! rtph264pay ! webrtcbin name=webrtc",
            file_path
        );
        
        match gst::parse::launch(&pipeline_str) {
            Ok(pipeline) => {
                let pipeline = pipeline.dynamic_cast::<gst::Pipeline>().unwrap();
                let webrtc = pipeline.by_name("webrtc").expect("webrtcbin not found");
                
                webrtc.set_property("stun-server", "stun://stun.l.google.com:19302");
                
                if let Err(e) = pipeline.set_state(gst::State::Playing) {
                    error!("Failed to start WebRTC Playback pipeline: {}", e);
                    return Err(e.to_string());
                }
                
                self.active_sessions.lock().await.insert(session.session_id.clone(), SessionState {
                    pipeline: pipeline.clone(),
                    last_activity: Instant::now(),
                });
                Ok(())
            },
            Err(e) => {
                error!("Failed to build WebRTC Playback pipeline: {}", e);
                Err(e.to_string())
            }
        }
    }

    pub async fn handle_remote_sdp(&self, session_id: &str, sdp_type: &str, sdp: &str) -> Result<(), String> {
        info!("Handling remote SDP ({}) for session {}", sdp_type, session_id);
        // Find pipeline for session, get webrtcbin, emit "set-remote-description"
        // Since we are mocking the signal exchange for this scaffolding:
        warn!("SDP handling is mocked. In production, this parses gst_sdp::SDPMessage and sets it on webrtcbin.");
        Ok(())
    }

    pub async fn add_ice_candidate(&self, session_id: &str, candidate: &str, sdp_mline_index: u16) -> Result<(), String> {
        info!("Adding ICE candidate for session {}: {} (mline: {})", session_id, candidate, sdp_mline_index);
        // emit "add-ice-candidate" on webrtcbin
        Ok(())
    }
    
    pub async fn ping_session(&self, session_id: &str) -> Result<(), String> {
        let mut sessions = self.active_sessions.lock().await;
        if let Some(state) = sessions.get_mut(session_id) {
            state.last_activity = Instant::now();
            Ok(())
        } else {
            Err("Session not found".to_string())
        }
    }
}

impl Default for WebRtcManager {
    fn default() -> Self {
        Self::new()
    }
}

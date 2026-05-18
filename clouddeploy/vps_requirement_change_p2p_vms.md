# Requirement Change: VPS / Cloud Server
## VMS Cloud แบบ Signaling-only, P2P-first, ไม่แบก Video Bandwidth

> เอกสารนี้ระบุ requirement change สำหรับ **VPS / Cloud Web Host**  
> เป้าหมายคือให้ VPS ทำหน้าที่ Web UI, API, Auth, Metadata และ WebRTC Signaling เท่านั้น โดยไม่ relay video ใน default mode

---

## 1. Summary of Change

### เปลี่ยนจากเดิม

```text
Edge pushes video to VPS
Browser watches video from VPS
VPS relay video bandwidth
```

### เป็นแบบใหม่

```text
VPS ทำเฉพาะ:
- Web UI
- Auth / RBAC
- API
- Signaling
- Metadata
- Health dashboard

Video path:
Browser <---- WebRTC P2P ----> Edge
```

---

## 2. VPS Main Responsibility

VPS ต้องทำหน้าที่:

```text
1. Serve Web UI
2. Authenticate users
3. Manage tenants/sites/cameras metadata
4. Maintain outbound connection from Edge
5. Create live/playback session
6. Exchange SDP/ICE between Browser and Edge
7. Store audit log
8. Store health/status metadata
9. Show monitoring dashboard
10. Optionally provide STUN
```

VPS ไม่ควรทำใน default mode:

```text
- ไม่ relay video
- ไม่เก็บ continuous recording
- ไม่ transcode video
- ไม่รับ RTSP จากกล้องโดยตรง
- ไม่ทำ TURN relay ใน strict p2p_only mode
```

---

## 3. Cloud System Architecture

```text
[Browser / Mobile]
      |
      | HTTPS / WSS
      v
[VPS Cloud]
      |
      +-- web-ui
      |     - camera list
      |     - live view page
      |     - playback page
      |     - health dashboard
      |
      +-- vms-api
      |     - auth / RBAC
      |     - tenant/site/camera metadata
      |     - live session API
      |     - playback session API
      |
      +-- signaling-server
      |     - WebSocket
      |     - SDP exchange
      |     - ICE candidate exchange
      |     - session state
      |
      +-- edge-connection-manager
      |     - keeps Edge outbound WSS connection
      |     - command dispatch
      |     - heartbeat
      |
      +-- metadata-db
      |     - users
      |     - cameras
      |     - live sessions
      |     - audit logs
      |     - health data
      |
      +-- optional STUN server
            - helps NAT discovery
            - does not relay media
```

---

## 4. Functional Requirement Changes

### 4.1 Web UI

VPS ต้อง host web application

Required pages:

```text
- Login
- Site list
- Camera list
- Live view
- Playback timeline
- Edge health
- Camera health
- Recording gap alert
- Audit log
```

Live page ต้องแสดง connection mode:

```text
- LAN direct
- P2P direct
- Relay fallback disabled
- Failed: relay required
```

ต้องแสดง selected ICE candidate type:

```text
host
srflx
prflx
relay
```

ถ้าเจอ relay ใน strict mode ต้อง block หรือ alert เพราะแปลว่า video จะผ่าน relay

---

### 4.2 API/Auth

VPS ต้องมี API สำหรับ:

```text
- user login
- tenant management
- site management
- camera metadata management
- live session creation
- playback session creation
- audit query
- health query
```

API ตัวอย่าง:

```http
POST /api/v1/auth/login
GET  /api/v1/sites
GET  /api/v1/cameras
POST /api/v1/cameras/{camera_id}/live-sessions
POST /api/v1/cameras/{camera_id}/playback-sessions
GET  /api/v1/edges
GET  /api/v1/edges/{edge_id}/health
GET  /api/v1/audit-logs
```

---

### 4.3 Signaling Server

VPS ต้องมี WebSocket signaling server

หน้าที่:

```text
- pair Browser session กับ Edge session
- exchange SDP offer/answer
- exchange ICE candidates
- validate live session token
- enforce session expiration
- close inactive session
```

Signaling messages:

```json
{
  "type": "live.start",
  "session_id": "uuid",
  "camera_id": "uuid",
  "profile": "sub_h264",
  "mode": "p2p_only"
}
```

```json
{
  "type": "webrtc.offer",
  "session_id": "uuid",
  "sdp": "..."
}
```

```json
{
  "type": "webrtc.answer",
  "session_id": "uuid",
  "sdp": "..."
}
```

```json
{
  "type": "webrtc.ice",
  "session_id": "uuid",
  "candidate": "candidate:..."
}
```

```json
{
  "type": "webrtc.state",
  "session_id": "uuid",
  "ice_connection_state": "connected",
  "selected_candidate_type": "srflx"
}
```

---

### 4.4 Edge Connection Manager

VPS ต้องรับ connection ที่ Edge เปิดออกมา

```text
Edge -> VPS WSS 443/TCP
```

Requirement:

```text
- authenticate Edge
- maintain heartbeat
- detect offline Edge
- route command to correct Edge
- buffer short-lived command if needed
- reject stale Edge token
```

Commands:

```text
- live.start
- live.stop
- playback.start
- playback.stop
- camera.validate
- health.request
- config.update
```

---

### 4.5 P2P-only Enforcement

VPS ต้องมี mode:

```text
p2p_only = true
```

เมื่อเปิด mode นี้:

```text
- VPS must not provide TURN relay credential
- VPS must not relay RTP/media
- VPS must reject relay candidate if detected
- UI must show failure if P2P cannot connect
```

Allowed ICE candidate types:

```text
host
srflx
prflx
```

Blocked in p2p_only:

```text
relay
```

---

### 4.6 STUN Server

VPS สามารถมี STUN server ได้ เพราะ STUN ไม่ relay video

Allowed:

```text
STUN 3478/UDP
```

STUN ใช้เพื่อช่วยให้ Edge/Browser รู้ public-facing address ของตัวเอง

Not allowed by default:

```text
TURN relay
```

ถ้าต้องเปิด TURN ในอนาคต ต้องทำเป็น explicit fallback mode:

```text
relay_fallback_enabled = false by default
```

---

## 5. Non-functional Requirements

### 5.1 Bandwidth Requirement

VPS bandwidth ใน default P2P mode ควรใช้เฉพาะ control/signaling

Expected VPS traffic:

```text
- Web UI assets
- API calls
- WebSocket signaling
- SDP / ICE messages
- status/metrics
- audit logs
```

Not expected:

```text
- continuous video stream
- RTSP relay
- WebRTC relay media
- recording upload by default
```

Acceptance target:

```text
During 1 live session:
VPS network usage should remain near signaling-only level
Video bitrate must not appear on VPS network interface
```

---

### 5.2 Scalability

VPS scale โดย session/signaling ไม่ใช่ video bandwidth

Baseline VPS can support many sessions because media is P2P:

```text
Small VPS:
- 2 vCPU
- 4 GB RAM
- 40-80 GB SSD
- suitable for MVP / small deployment

Recommended VPS:
- 4 vCPU
- 8 GB RAM
- 100-200 GB SSD
- suitable for production pilot

Larger VPS:
- 8+ vCPU
- 16+ GB RAM
- for many tenants/sites/signaling connections
```

---

### 5.3 Availability

```text
- VPS restart must not break local recording
- Edge should reconnect automatically
- Browser live session may need reconnect after VPS restart
- API and signaling should run behind reverse proxy
```

Recommended:

```text
- systemd or Docker Compose for MVP
- Kubernetes/K3s for production
- daily DB backup
- offsite backup for metadata DB
```

---

## 6. VPS Software Requirement

### Required

```text
- Linux Ubuntu Server 22.04/24.04 LTS
- Nginx/Caddy/Traefik reverse proxy
- TLS certificate
- Rust services
- PostgreSQL
- Redis optional
- WebSocket support
- Prometheus/Grafana optional
```

### Optional

```text
- coturn configured as STUN-only
- NATS for command bus
- object storage for exported clips only
- S3-compatible backup
```

### Not required by default

```text
- NVIDIA GPU
- video transcoder
- media relay
- large storage for continuous video
```

---

## 7. Network Requirement

### Public inbound ports on VPS

```text
443/TCP  - HTTPS + WebSocket signaling
80/TCP   - optional redirect to HTTPS
3478/UDP - optional STUN
```

### Do not expose by default

```text
TURN relay port range
RTSP ports
RTP relay ports
media UDP relay ports
```

ถ้าเปิด TURN fallback ในอนาคต ต้องเปิด:

```text
3478/UDP or TCP
49152-65535/UDP or configured relay port range
```

แต่จะทำให้ VPS เริ่มแบก video bandwidth

---

## 8. Security Requirement

### Authentication

```text
- user auth: OIDC/OAuth2 or JWT
- Edge auth: mTLS or signed device token
- WebSocket auth required
- short-lived live session token
```

### Authorization

Scope:

```text
tenant -> site -> camera -> action
```

Actions:

```text
camera.view_live
camera.view_playback
camera.export
camera.configure
site.manage
edge.manage
audit.view
```

### Audit

VPS ต้องบันทึก:

```text
- user login/logout
- live session started/stopped
- playback session started/stopped
- failed P2P connection
- camera config changed
- Edge connected/disconnected
- recording gap reported
```

---

## 9. Data Model Requirement

### Edges

```sql
CREATE TABLE edges (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL,
  site_id UUID NOT NULL,
  name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'offline',
  last_seen_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ DEFAULT now()
);
```

### Live Sessions

```sql
CREATE TABLE live_sessions (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL,
  site_id UUID NOT NULL,
  camera_id UUID NOT NULL,
  edge_id UUID NOT NULL,
  user_id UUID NOT NULL,

  mode TEXT NOT NULL DEFAULT 'p2p_only',
  status TEXT NOT NULL DEFAULT 'creating',

  selected_candidate_type TEXT,
  ice_connection_state TEXT,

  started_at TIMESTAMPTZ,
  ended_at TIMESTAMPTZ,
  expires_at TIMESTAMPTZ NOT NULL,
  created_at TIMESTAMPTZ DEFAULT now()
);
```

### Edge Health

```sql
CREATE TABLE edge_health_reports (
  id UUID PRIMARY KEY,
  edge_id UUID NOT NULL,
  cpu_usage NUMERIC,
  memory_usage NUMERIC,
  disk_free_bytes BIGINT,
  camera_online_count INTEGER,
  camera_offline_count INTEGER,
  active_live_sessions INTEGER,
  reported_at TIMESTAMPTZ NOT NULL
);
```

---

## 10. Observability Requirement

VPS metrics:

```text
vms_edges_connected
vms_signaling_sessions_active
vms_live_sessions_active
vms_live_sessions_failed_total
vms_webrtc_candidate_type_total
vms_api_requests_total
vms_ws_connections_active
vms_edge_heartbeat_lag_seconds
```

Important dashboard panels:

```text
- connected edges
- online cameras
- live sessions
- P2P success rate
- P2P failure reason
- selected ICE candidate type
- VPS network throughput
- API latency
```

Alert rules:

```text
- Edge offline > 60 seconds
- P2P failure rate > threshold
- selected_candidate_type = relay in p2p_only mode
- VPS outbound bandwidth unexpectedly high
- DB backup failed
```

---

## 11. Failure Handling

### Edge offline

VPS should:

```text
- mark Edge offline
- disable live button or show offline
- keep camera metadata
- show last seen time
- alert operator
```

### P2P failed

VPS should:

```text
- mark session failed
- store ICE failure reason
- show "P2P failed; relay required by this network"
- not automatically start TURN in p2p_only mode
```

### VPS restart

Expected:

```text
- Edge reconnects automatically
- users re-login or reconnect session
- local recording unaffected
```

---

## 12. VPS Acceptance Criteria

VPS implementation is accepted when:

```text
1. User can login to Web UI
2. Edge can register through outbound WSS
3. VPS can show Edge online/offline
4. VPS can create live session
5. VPS can exchange SDP/ICE between Browser and Edge
6. Browser can view Edge stream via P2P
7. VPS network interface does not carry video bitrate
8. selected_candidate_type is shown in UI
9. relay candidate is blocked in p2p_only mode
10. Audit log records live/playback actions
```

---

## 13. Implementation Priority

```text
P0:
- Web UI shell
- Auth
- Edge outbound WSS registration
- Signaling server
- Live session API

P1:
- P2P candidate reporting
- Edge health dashboard
- Audit log
- STUN configuration

P2:
- Playback session signaling
- Multi-tenant RBAC
- Alerting
- Optional relay fallback flag
```

---

## 14. Key Risks

```text
1. Some networks require TURN, but TURN is disabled in p2p_only mode
2. Users may expect remote viewing to always work even when P2P fails
3. VPS bandwidth may increase accidentally if relay fallback is enabled
4. WebSocket connection scaling must be tested with many Edge sites
5. Metadata DB backup is still critical even if video is local
```

---

## 15. Final VPS Requirement Statement

The VPS must act as a control plane and signaling server only. It must not carry video traffic in the default P2P-first design. All live and playback video should flow directly between Browser and Edge using WebRTC P2P. VPS bandwidth must remain limited to Web UI, API, metadata, health reports, and signaling messages.

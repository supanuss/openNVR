# Production-Ready VMS Core Implementation Plan  
## Rust + GStreamer + Janus/LiveKit, Cloud Viewing, H.265-ready, AI-ready

> เป้าหมาย: ทำ **Enterprise VMS Core** ด้วย Rust เป็นฐาน, ใช้ GStreamer สำหรับ ingest/record/playback/media processing, ไม่ใช้ MediaMTX, รองรับการดูผ่านเว็บ/Cloud และออกแบบให้ AI สามารถดึง stream หรือ recorded segment ไป process ต่อได้ในอนาคต

---

## 0) คำตอบเรื่อง H.265 แบบชัด ๆ

### 0.1 Recording รองรับ H.265 ได้

สำหรับฝั่งบันทึกวิดีโอ **รองรับ H.265 ได้ดี** เพราะไม่จำเป็นต้อง decode ถ้าเป็น continuous recording

หลักการคือ:

```text
RTSP H.265 camera
  -> rtspsrc
  -> rtph265depay
  -> h265parse
  -> mux / split segment
  -> fMP4 / MP4 / Matroska
  -> storage
```

ดังนั้น H.265 เหมาะมากสำหรับ VMS เพราะประหยัดพื้นที่กว่า H.264 โดยเฉพาะกล้องจำนวนมาก

### 0.2 AI processing รองรับ H.265 ได้

AI สามารถรองรับ H.265 ได้ถ้า pipeline decode ได้ เช่น:

```text
RTSP H.265
  -> depay / parse
  -> hardware decoder
  -> raw frames
  -> appsink
  -> AI worker
```

บน NVIDIA ให้ใช้ hardware decode ถ้าเป็นไปได้ เช่น NVDEC / NVIDIA GStreamer decoder ตาม platform:

```text
x86 + NVIDIA GPU:
- nvh265dec หรือ decoder ที่ GStreamer/NVIDIA stack มีให้
- หรือ decode ผ่าน FFmpeg/NVDEC ใน worker แยก

Jetson:
- nvv4l2decoder
```

### 0.3 WebRTC H.265 ยังไม่ควรเป็น baseline production

สำหรับดูบน browser ผ่าน WebRTC:

```text
H.265 direct WebRTC = ทำได้บาง environment แต่ไม่ควรใช้เป็น default production baseline
```

เหตุผล:

1. Browser support ยังไม่เท่ากันทุก OS/browser/device  
2. LiveKit official codec list ปัจจุบันเน้น H.264, VP8, VP9, AV1 ไม่ได้ list H.265 เป็น codec หลัก  
3. Janus เป็น WebRTC gateway ที่ route RTP ได้ แต่ H.265 ผ่าน Streaming plugin ต้องทดสอบจริงกับ SDP/fmtp/browser support ไม่ควร assume ว่า production-ready ทันที  
4. Enterprise VMS ต้องดูได้แน่นอนบน browser ลูกค้าทั่วไป จึงควรใช้ **H.264 live profile** เป็น default

### 0.4 Production recommendation

ให้ใช้ dual-profile approach:

```text
Main stream:
- H.265
- 4MP/8MP
- high bitrate
- ใช้สำหรับ recording / AI high quality / evidence

Sub stream:
- H.264
- 720p/1080p
- low bitrate
- ใช้สำหรับ web live view / mobile / multi-camera grid
```

ถ้ากล้องมี H.265 อย่างเดียว ให้ระบบมี transcoder fallback:

```text
H.265 camera
  -> GStreamer/NVIDIA decode
  -> H.264 encode
  -> Janus/LiveKit/WebRTC
```

---

# 1) Target Architecture

## 1.1 High-level design

```text
                         ┌─────────────────────────┐
                         │      Cloud Web Portal    │
                         │  React / Next.js / SPA   │
                         └───────────┬─────────────┘
                                     │ HTTPS / WSS
                                     ▼
┌────────────────────────────────────────────────────────────────┐
│                       Cloud Control Plane                       │
│ - auth / tenant / RBAC                                          │
│ - site registry                                                 │
│ - live-session broker                                           │
│ - cloud relay orchestration                                     │
│ - audit log                                                     │
│ - monitoring dashboard                                          │
└───────────────────────┬────────────────────────────────────────┘
                        │ outbound mTLS tunnel / WSS / NATS
                        ▼
┌────────────────────────────────────────────────────────────────┐
│                         Edge VMS Site                           │
│                                                                │
│  ┌──────────────────────┐      ┌─────────────────────────────┐  │
│  │ Rust VMS API          │      │ Stream Orchestrator          │  │
│  │ - camera registry     │◄────►│ - camera assignment          │  │
│  │ - live token          │      │ - worker health              │  │
│  │ - timeline API        │      │ - failover decision          │  │
│  └──────────┬───────────┘      └───────────┬─────────────────┘  │
│             │                              │                    │
│             ▼                              ▼                    │
│  ┌───────────────────────────────────────────────────────────┐   │
│  │ Rust + GStreamer Recorder Agent                            │   │
│  │ - RTSP pull                                                 │   │
│  │ - H.264/H.265 remux                                         │   │
│  │ - fMP4 segment writer                                       │   │
│  │ - recording gap detection                                   │   │
│  │ - AI tap branch                                             │   │
│  └───────────────┬──────────────────────┬────────────────────┘   │
│                  │                      │                        │
│                  ▼                      ▼                        │
│       ┌──────────────────┐    ┌───────────────────────┐          │
│       │ Local NVMe / PVC  │    │ Janus / LiveKit Relay  │          │
│       │ recordings        │    │ WebRTC live viewing    │          │
│       └────────┬─────────┘    └───────────┬───────────┘          │
│                │                          │                      │
│                ▼                          ▼                      │
│       ┌──────────────────┐        Browser / Mobile               │
│       │ PostgreSQL        │                                      │
│       │ segment index     │                                      │
│       └──────────────────┘                                      │
└────────────────────────────────────────────────────────────────┘
```

---

# 2) Core Components

## 2.1 `vms-api`

### Role

เป็น API หลักของ VMS

### Responsibilities

```text
- tenant management
- site management
- camera CRUD
- camera credential reference
- stream profile config
- live session creation
- playback session creation
- user permission / RBAC
- audit logging
- health summary
```

### Suggested Rust stack

```text
- axum
- tokio
- sqlx
- serde
- jsonwebtoken
- tonic gRPC
- tracing
- opentelemetry
```

### Important APIs

```http
POST   /api/v1/sites
GET    /api/v1/sites

POST   /api/v1/cameras
GET    /api/v1/cameras
GET    /api/v1/cameras/{camera_id}
PATCH  /api/v1/cameras/{camera_id}
DELETE /api/v1/cameras/{camera_id}

POST   /api/v1/cameras/{camera_id}/live-sessions
GET    /api/v1/cameras/{camera_id}/timeline?start=&end=
POST   /api/v1/cameras/{camera_id}/exports

GET    /api/v1/recorders
GET    /api/v1/recorders/{recorder_id}/health

POST   /api/v1/cameras/{camera_id}/ai-tap
```

---

## 2.2 `stream-orchestrator`

### Role

ตัวจัดการว่าแต่ละกล้องต้องรันที่ recorder/media node ไหน

### Responsibilities

```text
- camera-to-recorder assignment
- detect recorder failure
- rebalance camera
- restart camera pipeline
- apply recording policy
- apply live profile policy
- publish desired state to recorder-agent
```

### Assignment model

```text
camera-001 -> recorder-agent-node-a
camera-002 -> recorder-agent-node-a
camera-003 -> recorder-agent-node-b
```

### Why needed

VMS stream เป็น stateful workload จึงไม่ควร autoscale แบบสุ่มเหมือน HTTP service  
ต้องมี state mapping ชัดเจน ไม่เช่นนั้นจะเกิด:

```text
- duplicate recording
- recording gap
- camera RTSP session เกิน limit
- storage path conflict
- failover ตรวจสอบยาก
```

---

## 2.3 `recorder-agent`

### Role

หัวใจของ Edge VMS Core

### Responsibilities

```text
- pull RTSP from camera
- reconnect automatically
- record segment
- write metadata to DB
- detect recording gap
- expose internal health metrics
- optional live RTP/WebRTC bridge
- optional AI tap
```

### GStreamer H.264 recording pipeline

```text
rtspsrc location=rtsp://... protocols=tcp latency=300
  ! rtph264depay
  ! h264parse config-interval=-1
  ! splitmuxsink max-size-time=60000000000 location=/recordings/{camera_id}/%Y%m%dT%H%M%SZ.mp4
```

### GStreamer H.265 recording pipeline

```text
rtspsrc location=rtsp://... protocols=tcp latency=300
  ! rtph265depay
  ! h265parse
  ! splitmuxsink max-size-time=60000000000 location=/recordings/{camera_id}/%Y%m%dT%H%M%SZ.mp4
```

### Preferred segment duration

```text
Normal VMS:
- 60 seconds per segment

Low-latency timeline:
- 10–15 seconds per segment

Long retention / low DB row count:
- 120–300 seconds per segment
```

Recommended default:

```text
60 seconds
```

---

## 2.4 `live-gateway`

มี 2 alternatives

---

### Option A: Janus WebRTC Gateway

เหมาะถ้าต้องการคุม core เองมากที่สุด

```text
GStreamer pulls RTSP
  -> depay / parse
  -> RTP payloader
  -> UDP RTP to Janus Streaming Plugin
  -> Browser WebRTC
```

#### H.264 live path

```text
RTSP H.264 camera
  -> rtph264depay
  -> h264parse
  -> rtph264pay
  -> Janus
  -> WebRTC browser
```

#### H.265 live path

```text
RTSP H.265 camera
  -> rtph265depay
  -> h265parse
  -> rtph265pay
  -> Janus
  -> WebRTC browser
```

#### Production warning

H.265 direct WebRTC ต้องทำ compatibility test แยกตาม browser/OS/device  
จึงควร default เป็น H.264 live path ก่อน

---

### Option B: LiveKit as Cloud SFU

เหมาะถ้าต้องการ cloud viewing scale ใหญ่ และใช้ SDK ฝั่ง web/mobile ดี

```text
GStreamer
  -> WHIP / RTMP / SRT
  -> LiveKit Ingress
  -> LiveKit Room
  -> Browser / Mobile
```

#### Production warning

LiveKit official codec support ไม่ได้ list H.265 เป็น codec หลัก ดังนั้น H.265 camera ควรถูก transcode เป็น H.264/VP8/VP9/AV1 ตาม target client

---

## 2.5 `playback-service`

### Role

บริการสำหรับ playback timeline, seek, export clip

### Responsibilities

```text
- query segment index
- return available timeline ranges
- serve fMP4/MP4
- stitch multiple segments
- export evidence clip
- signed playback URL
- watermark / audit
```

### Playback dataflow

```text
Browser requests timeline
  -> vms-api
  -> PostgreSQL recording_segments
  -> returns ranges

Browser requests playback from T1 to T2
  -> playback-service
  -> find segments overlapping T1-T2
  -> stitch/remux
  -> stream to browser
```

---

## 2.6 `edge-agent`

### Role

เชื่อม Edge site กับ Cloud โดยไม่ต้องเปิด inbound port ที่ site

### Responsibilities

```text
- outbound mTLS connection to cloud
- receive cloud commands
- create live session
- start/stop cloud relay
- report site health
- report camera health
- report recording gaps
```

### Cloud viewing model

```text
Browser
  -> Cloud Portal
  -> Cloud API creates live session
  -> Cloud sends command to edge-agent
  -> Edge starts selected stream relay
  -> Browser watches WebRTC from cloud relay
```

---

## 2.7 `ai-tap-service`

### Role

เตรียม stream/frames/segments ให้ AI process ในอนาคต

### AI input modes

#### Mode A: Live stream pull

```text
AI worker
  -> pulls low-res H.264 RTSP/WebRTC-compatible stream
  -> detection/tracking
```

#### Mode B: Recorded segment batch

```text
AI worker
  -> reads recording_segments
  -> loads fMP4/MP4 segment
  -> object detection / LPR / embedding / VLM summary
```

#### Mode C: GStreamer tee + appsink

```text
RTSP
  -> tee
      branch 1: record
      branch 2: frame sample
          -> appsink
          -> Rust JPEG/RAW frame queue
          -> NATS/Redis/Kafka
          -> AI worker
```

---

# 3) Data Model

## 3.1 Tenants

```sql
CREATE TABLE tenants (
  id UUID PRIMARY KEY,
  name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active',
  created_at TIMESTAMPTZ DEFAULT now()
);
```

## 3.2 Sites

```sql
CREATE TABLE sites (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  timezone TEXT NOT NULL DEFAULT 'Asia/Bangkok',
  status TEXT NOT NULL DEFAULT 'active',
  created_at TIMESTAMPTZ DEFAULT now()
);
```

## 3.3 Cameras

```sql
CREATE TABLE cameras (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  site_id UUID NOT NULL REFERENCES sites(id),

  name TEXT NOT NULL,
  vendor TEXT,
  model TEXT,
  serial_number TEXT,

  rtsp_main_url TEXT NOT NULL,
  rtsp_sub_url TEXT,
  onvif_url TEXT,

  main_codec TEXT,
  sub_codec TEXT,

  enabled BOOLEAN NOT NULL DEFAULT true,
  recording_enabled BOOLEAN NOT NULL DEFAULT true,
  ai_enabled BOOLEAN NOT NULL DEFAULT false,

  created_at TIMESTAMPTZ DEFAULT now(),
  updated_at TIMESTAMPTZ DEFAULT now()
);
```

Production note:

```text
อย่าเก็บ credential plaintext ใน rtsp_main_url
ควรเก็บ secret reference เช่น vault_secret_id แล้ว compose URL ตอน runtime
```

---

## 3.4 Recorder assignments

```sql
CREATE TABLE camera_assignments (
  id UUID PRIMARY KEY,
  camera_id UUID NOT NULL REFERENCES cameras(id),
  recorder_id TEXT NOT NULL,
  assigned_at TIMESTAMPTZ DEFAULT now(),
  status TEXT NOT NULL DEFAULT 'active'
);

CREATE UNIQUE INDEX uq_active_camera_assignment
ON camera_assignments(camera_id)
WHERE status = 'active';
```

---

## 3.5 Recording segments

```sql
CREATE TABLE recording_segments (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  site_id UUID NOT NULL REFERENCES sites(id),
  camera_id UUID NOT NULL REFERENCES cameras(id),

  recorder_id TEXT NOT NULL,

  start_time TIMESTAMPTZ NOT NULL,
  end_time TIMESTAMPTZ NOT NULL,
  duration_ms INTEGER NOT NULL,

  path TEXT NOT NULL,
  storage_backend TEXT NOT NULL DEFAULT 'local',
  storage_tier TEXT NOT NULL DEFAULT 'hot',

  codec TEXT NOT NULL,
  container TEXT NOT NULL DEFAULT 'mp4',
  width INTEGER,
  height INTEGER,
  fps NUMERIC,
  bitrate INTEGER,

  size_bytes BIGINT,
  checksum_sha256 TEXT,

  status TEXT NOT NULL DEFAULT 'complete',
  created_at TIMESTAMPTZ DEFAULT now()
);

CREATE INDEX idx_segments_camera_time
ON recording_segments(camera_id, start_time, end_time);

CREATE INDEX idx_segments_tenant_time
ON recording_segments(tenant_id, start_time);
```

---

## 3.6 Recording gaps

```sql
CREATE TABLE recording_gaps (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL,
  site_id UUID NOT NULL,
  camera_id UUID NOT NULL,

  gap_start TIMESTAMPTZ NOT NULL,
  gap_end TIMESTAMPTZ,
  reason TEXT,
  severity TEXT NOT NULL DEFAULT 'warning',

  created_at TIMESTAMPTZ DEFAULT now()
);
```

---

## 3.7 Live sessions

```sql
CREATE TABLE live_sessions (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL,
  site_id UUID NOT NULL,
  camera_id UUID NOT NULL,

  user_id UUID NOT NULL,
  gateway_type TEXT NOT NULL, -- janus | livekit
  gateway_session_id TEXT,
  token_hash TEXT NOT NULL,

  status TEXT NOT NULL DEFAULT 'active',
  expires_at TIMESTAMPTZ NOT NULL,
  created_at TIMESTAMPTZ DEFAULT now()
);
```

---

## 3.8 AI jobs

```sql
CREATE TABLE ai_jobs (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL,
  site_id UUID NOT NULL,
  camera_id UUID NOT NULL,

  job_type TEXT NOT NULL, -- live_detect | batch_detect | lpr | embedding | vlm_summary
  source_type TEXT NOT NULL, -- live | segment | clip
  source_ref TEXT NOT NULL,

  status TEXT NOT NULL DEFAULT 'pending',
  priority INTEGER NOT NULL DEFAULT 100,

  created_at TIMESTAMPTZ DEFAULT now(),
  started_at TIMESTAMPTZ,
  finished_at TIMESTAMPTZ
);
```

---

## 3.9 Events

```sql
CREATE TABLE video_events (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL,
  site_id UUID NOT NULL,
  camera_id UUID NOT NULL,

  event_type TEXT NOT NULL, -- motion | person | vehicle | lpr | line_crossing
  start_time TIMESTAMPTZ NOT NULL,
  end_time TIMESTAMPTZ,

  confidence NUMERIC,
  metadata JSONB,

  snapshot_path TEXT,
  clip_path TEXT,

  created_at TIMESTAMPTZ DEFAULT now()
);

CREATE INDEX idx_events_camera_time
ON video_events(camera_id, start_time);

CREATE INDEX idx_events_metadata_gin
ON video_events USING GIN(metadata);
```

---

# 4) Function Implementation Plan

## Phase 0: Technical spike

### Goal

พิสูจน์ว่า pipeline หลักใช้งานได้จริง

### Tasks

```text
- RTSP H.264 ingest with GStreamer
- RTSP H.265 ingest with GStreamer
- record MP4/fMP4 segment
- push H.264 RTP to Janus
- test WebRTC viewing on Chrome/Safari/Edge
- test H.265 direct only as experimental
- test H.265 -> H.264 transcoding fallback
```

### Output

```text
- gst-launch commands
- Rust GStreamer minimal prototype
- Janus mountpoint prototype
- browser compatibility matrix
```

---

## Phase 1: Camera registry + live view

### Functions

```text
- add camera
- edit camera
- delete camera
- validate RTSP URL
- detect codec
- create live session
- view live stream on web
```

### Dataflow

```text
User adds camera
  -> vms-api stores camera
  -> stream-orchestrator validates RTSP
  -> recorder-agent probes stream
  -> camera status becomes online

User clicks live view
  -> vms-api checks RBAC
  -> creates live session
  -> tells recorder-agent/live-gateway to start relay
  -> returns WebRTC session info
  -> browser plays stream
```

### Required knowledge

```text
- RTSP authentication
- H.264/H.265 codec profiles
- WebRTC signaling
- Janus Streaming Plugin or LiveKit room model
- NAT traversal / STUN / TURN
```

---

## Phase 2: Recorder core

### Functions

```text
- start recording
- stop recording
- reconnect camera
- segment video
- write recording_segments
- detect recording gaps
- retention delete
```

### Dataflow

```text
orchestrator assigns camera
  -> recorder-agent starts GStreamer pipeline
  -> segment complete
  -> recorder-agent calculates metadata/checksum
  -> inserts recording_segments
  -> emits segment.completed event
```

### Failure cases to handle

```text
- camera offline
- RTSP auth failed
- packet loss
- timestamp discontinuity
- no keyframe for too long
- disk full
- DB unavailable
- segment file created but DB insert failed
- pod restart during segment write
```

### Required knowledge

```text
- GStreamer pipeline state machine
- RTSP reconnect behavior
- MP4/fMP4 segmenting
- DTS/PTS timestamps
- keyframes / GOP
- filesystem sync behavior
- idempotent DB writes
```

---

## Phase 3: Timeline playback

### Functions

```text
- get timeline ranges
- seek by timestamp
- playback segment
- stitch multiple segments
- export clip
- download evidence package
```

### Dataflow

```text
Browser requests timeline
  -> playback-service queries recording_segments
  -> returns ranges

Browser requests playback
  -> playback-service finds overlapping segments
  -> remux/stitch if needed
  -> returns stream URL or signed file URL
```

### Required knowledge

```text
- browser video playback behavior
- fragmented MP4 / MSE
- HTTP range request
- signed URL
- clip stitching with timestamp accuracy
```

---

## Phase 4: Cloud viewing

### Functions

```text
- register edge site
- edge-agent outbound connection
- cloud live session
- on-demand relay
- TURN fallback
- revoke session
```

### Dataflow

```text
User opens Cloud Portal
  -> selects camera
  -> Cloud API checks permission
  -> Cloud API sends command to edge-agent
  -> Edge starts stream relay
  -> Cloud gives WebRTC info to browser
  -> Browser views live stream
```

### Required knowledge

```text
- mTLS
- WebSocket/NATS command channel
- TURN server operation
- public/private IP NAT behavior
- WebRTC ICE candidate handling
- bandwidth control
```

---

## Phase 5: AI-ready pipeline

### Functions

```text
- create AI tap
- sample frame every N seconds
- publish frame to queue
- publish segment-complete event
- create AI batch job
- store AI metadata
```

### Dataflow

```text
recording segment complete
  -> event bus: segment.completed
  -> AI scheduler creates job
  -> AI worker reads segment
  -> AI worker produces detections/crops/embeddings
  -> video_events / object_tracks / vector DB
```

### Required knowledge

```text
- frame sampling policy
- GPU decode vs CPU decode
- object detection metadata format
- tracking ID lifecycle
- crop storage
- embedding storage
- async job retry
```

---

# 5) Dataflow Details

## 5.1 Live view dataflow with Janus

```text
Camera RTSP
  -> recorder-agent GStreamer
  -> depay/parse
  -> RTP pay
  -> UDP to Janus mountpoint
  -> Janus WebRTC
  -> Browser
```

### H.264 preferred

```text
rtph264pay pt=100 config-interval=1
```

### H.265 experimental

```text
rtph265pay pt=102
```

Important:

```text
- test SDP rtpmap/fmtp
- test Chrome/Safari/Edge
- require fallback to H.264
```

---

## 5.2 Live view dataflow with LiveKit

```text
Camera RTSP
  -> recorder-agent GStreamer
  -> optional transcode to H.264
  -> WHIP/RTMP push to LiveKit Ingress
  -> LiveKit Room
  -> Browser
```

Recommended:

```text
Use H.264 for ingress output
```

---

## 5.3 Recording dataflow

```text
Camera RTSP main stream
  -> GStreamer depay/parse
  -> splitmuxsink
  -> local file
  -> recorder-agent receives segment done event
  -> DB insert
  -> segment.completed event
```

---

## 5.4 Playback dataflow

```text
Browser
  -> playback-service
  -> query DB
  -> open segment files
  -> serve fMP4/MP4
  -> browser video player
```

---

## 5.5 AI dataflow

```text
segment.completed
  -> NATS subject: vms.segment.completed
  -> ai-scheduler
  -> ai-worker
  -> detection results
  -> video_events table
  -> optional vector DB
```

---

# 6) Kubernetes Production Design

## 6.1 Namespaces

```text
vms-core
vms-media
vms-storage
vms-monitoring
vms-ai
```

## 6.2 Workloads

```text
vms-api                 Deployment
stream-orchestrator     Deployment
recorder-agent          DaemonSet or StatefulSet
playback-service        Deployment
edge-agent              Deployment
janus                   Deployment / DaemonSet
livekit                 Deployment, optional
postgres                StatefulSet
nats                    StatefulSet
web-ui                  Deployment
```

## 6.3 Node roles

```text
control-node:
- vms-api
- orchestrator
- postgres
- nats
- web-ui

media-node:
- recorder-agent
- janus
- local NVMe

gpu-node:
- future AI worker
- future transcoder
```

## 6.4 Storage policy

```text
Hot:
- local NVMe per media node
- 3–7 days

Warm:
- NAS / Ceph / MinIO
- 7–30 days

Cold:
- object storage
- evidence/export/archive
```

## 6.5 Important anti-pattern

Avoid:

```text
All recorder pods write randomly to one shared PVC
```

Better:

```text
Each recorder node owns local recording path
DB stores segment location
Orchestrator knows which camera is assigned to which recorder
```

---

# 7) Security Design

## 7.1 Authentication

```text
- OIDC/OAuth2
- JWT short-lived access token
- refresh token rotation
```

## 7.2 Authorization

```text
RBAC levels:
- tenant_admin
- site_admin
- operator
- viewer
- auditor
```

Permission scope:

```text
tenant -> site -> camera -> action
```

Actions:

```text
- camera.view_live
- camera.view_playback
- camera.export
- camera.configure
- camera.delete
- ai.view_results
- admin.manage_users
```

## 7.3 Camera credentials

Do not store plaintext RTSP URL with password.

Use:

```text
- Vault
- Kubernetes Secret sealed/encrypted
- age/sops
- external secret operator
```

Store only:

```text
camera.secret_ref
```

## 7.4 Audit log

Audit all sensitive actions:

```text
- login/logout
- live view started
- playback viewed
- clip exported
- camera config changed
- user permission changed
- recording gap acknowledged
```

---

# 8) Observability

## 8.1 Metrics

Recorder metrics:

```text
vms_camera_online
vms_camera_fps
vms_camera_bitrate
vms_camera_packet_loss
vms_recording_segment_duration_seconds
vms_recording_gap_total
vms_recording_bytes_total
vms_recorder_disk_free_bytes
```

Live metrics:

```text
vms_live_sessions_active
vms_webrtc_viewers
vms_webrtc_ice_failures_total
vms_relay_bandwidth_bytes_total
```

AI-ready metrics:

```text
vms_ai_jobs_pending
vms_ai_jobs_failed_total
vms_ai_frame_queue_depth
```

## 8.2 Logs

Use structured JSON logs:

```json
{
  "ts": "2026-05-15T21:00:00+07:00",
  "service": "recorder-agent",
  "camera_id": "cam-001",
  "event": "segment_completed",
  "path": "/recordings/...",
  "duration_ms": 60000
}
```

## 8.3 Tracing

Trace ID should pass across:

```text
vms-api -> orchestrator -> recorder-agent -> playback-service
```

---

# 9) Things You Must Know Before Implementation

## 9.1 Media fundamentals

```text
- RTSP / RTP / RTCP
- H.264 vs H.265
- SPS/PPS/VPS
- keyframe / IDR
- GOP size
- PTS/DTS
- jitter buffer
- TCP vs UDP RTSP transport
```

## 9.2 GStreamer

```text
- element / pad / caps
- dynamic pads from rtspsrc
- bus message handling
- pipeline state changes
- EOS and error handling
- tee / queue
- splitmuxsink
- appsink/appsrc
```

## 9.3 WebRTC

```text
- SDP offer/answer
- ICE candidates
- STUN/TURN
- DTLS/SRTP
- codec negotiation
- browser codec compatibility
- SFU vs gateway
```

## 9.4 Storage

```text
- local disk throughput
- fsync and durability
- storage tiering
- object storage eventual consistency
- retention deletion
- segment index repair
```

## 9.5 Kubernetes

```text
- DaemonSet vs StatefulSet
- node affinity
- local PV
- pod disruption budget
- liveness/readiness/startup probes
- hostNetwork for WebRTC media ports if needed
- GPU operator later for AI
```

## 9.6 Enterprise operations

```text
- recording gap detection
- failover recorder
- multi-tenant RBAC
- audit log
- evidence export
- monitoring/alerting
- backup/restore
- database migration
```

---

# 10) Recommended Implementation Order

## Sprint 1: Minimal media spike

```text
- GStreamer RTSP H.264 record to MP4
- GStreamer RTSP H.265 record to MP4
- Verify playback in VLC/browser
- Basic Rust wrapper around pipeline
```

## Sprint 2: Rust recorder-agent

```text
- camera config loader
- start/stop pipeline
- reconnect logic
- segment callback
- local metadata JSON
```

## Sprint 3: Database index

```text
- PostgreSQL schema
- insert recording_segments
- segment integrity check
- timeline query
```

## Sprint 4: VMS API

```text
- camera CRUD
- live session API
- timeline API
- recorder status API
```

## Sprint 5: Web live view

```text
- Janus prototype with H.264
- React live viewer
- tokenized session
- TURN setup
```

## Sprint 6: Cloud viewing

```text
- edge-agent outbound connection
- cloud session broker
- on-demand relay
```

## Sprint 7: Playback and export

```text
- timeline UI
- playback service
- clip export
- audit log
```

## Sprint 8: AI-ready tap

```text
- segment.completed event
- frame sampler
- appsink prototype
- AI job table
```

---

# 11) H.265 Compatibility Strategy

## Recommended policy

```text
Recording:
- accept H.264 and H.265
- prefer camera main stream H.265 for storage efficiency

Live web:
- prefer H.264 substream
- allow H.265 only in experimental/client-capability mode

AI:
- decode H.265 with hardware if available
- otherwise use H.264 substream for real-time AI and H.265 main stream for batch evidence
```

## Capability matrix

| Layer | H.265 support | Production recommendation |
|---|---:|---|
| Recording | Yes | Use H.265 main stream |
| Playback downloaded MP4 | Yes, depends on client | Provide H.264 export option |
| WebRTC live direct | Partial / environment-dependent | Use H.264 default |
| Janus relay | Possible but must test | H.264 baseline first |
| LiveKit | Not baseline codec | Transcode to supported codec |
| AI decode | Yes with proper decoder | Use NVIDIA hardware decode |

---

# 12) Key Technical Risks

## Risk 1: Browser cannot decode camera codec

Mitigation:

```text
- require H.264 substream
- add H.265 -> H.264 transcoder fallback
- client capability negotiation
```

## Risk 2: Recording gap after pod restart

Mitigation:

```text
- short segment duration
- write temp file then atomic rename
- DB reconciliation on startup
- gap detector
```

## Risk 3: Camera RTSP instability

Mitigation:

```text
- TCP transport default
- reconnect with backoff
- health check
- vendor-specific timeout handling
```

## Risk 4: Disk full

Mitigation:

```text
- disk watermark
- retention worker
- per-camera quota
- stop low-priority recording before critical failure
```

## Risk 5: Cloud relay bandwidth cost

Mitigation:

```text
- relay on demand only
- use substream for cloud live
- limit multi-view resolution
- server-side viewer count
```

---

# 13) Minimal MVP Definition

MVP ที่ควรทำก่อน:

```text
1. Add RTSP camera
2. Show live H.264 stream on web
3. Record H.264/H.265 main stream into 60s segments
4. Store segment index in PostgreSQL
5. Timeline playback by camera/time
6. Basic cloud viewing through edge-agent
7. Basic audit log
8. Segment-completed event for future AI
```

ยังไม่ต้องทำใน MVP แรก:

```text
- ONVIF full support
- multi-site failover
- H.265 direct WebRTC production
- Deep AI analytics
- evidence watermark
- advanced RBAC
```

---

# 14) Recommended Final Stack

```text
Language:
- Rust

Media:
- GStreamer
- Janus for WebRTC gateway
- LiveKit optional for cloud SFU scale

Database:
- PostgreSQL
- TimescaleDB optional later

Queue:
- NATS or Redis Streams

Storage:
- local NVMe first
- MinIO/Ceph later

Frontend:
- React / Next.js
- WebRTC player
- timeline playback UI

Cloud:
- edge-agent outbound mTLS
- TURN server
- cloud relay on demand

AI-ready:
- appsink frame sampler
- segment.completed event
- AI job scheduler
```

---

# 15) Reference Links

- Janus Streaming Plugin documentation: https://janus.conf.meetecho.com/docs/streaming
- Janus WebRTC Server overview: https://janus.conf.meetecho.com/
- Janus AV1/H.265 discussion by Meetecho: https://www.meetecho.com/blog/av1-h265-janus/
- LiveKit codec documentation: https://docs.livekit.io/transport/media/advanced/
- LiveKit Ingress self-hosting: https://docs.livekit.io/transport/self-hosting/ingress/
- GStreamer rtph265depay: https://gstreamer.freedesktop.org/documentation/rtp/rtph265depay.html
- GStreamer rtph265pay: https://gstreamer.freedesktop.org/documentation/rtp/rtph265pay.html
- GStreamer splitmuxsink: https://gstreamer.freedesktop.org/documentation/multifile/splitmuxsink.html
- GStreamer Rust appsink/appsrc: https://gstreamer.freedesktop.org/documentation/rust/stable/latest/docs/gstreamer_app/

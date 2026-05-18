# OpenNVR

OpenNVR เป็น prototype ของระบบ VMS/NVR ที่เขียน core ด้วย Rust ใช้ GStreamer สำหรับดึง RTSP และบันทึกวิดีโอ, PostgreSQL สำหรับเก็บ metadata, Janus สำหรับ live WebRTC และ Next.js สำหรับหน้าเว็บดู live/recording

สถานะตอนนี้ยังเป็น MVP/prototype สำหรับพิสูจน์ pipeline หลัก ไม่ใช่ production-ready release

## ทำอะไรไปแล้วบ้าง

### Backend / Rust workspace

- สร้าง Rust workspace หลักแล้ว มี service แยกตามหน้าที่:
  - `vms-api` API หลักสำหรับจัดการกล้อง
  - `recorder-agent` ดึง RTSP ด้วย GStreamer และบันทึกเป็น segment
  - `playback-service` query timeline และ serve ไฟล์ recording
  - `stream-orchestrator` สร้าง/ตรวจ Janus RTSP mountpoint สำหรับ live view
  - `edge-agent` เชื่อมต่อ outbound WebSocket ไปยัง cloud/control plane แบบเบื้องต้น
  - `common` เก็บ shared model สำหรับ DB
- มี PostgreSQL schema เริ่มต้นใน `db/migrations/20260516000000_initial_schema.sql`
- มี Docker Compose สำหรับรัน service หลักพร้อมกัน

### Database

สร้าง schema สำหรับแกน VMS แล้ว ได้แก่:

- `tenants`
- `sites`
- `cameras`
- `camera_assignments`
- `recording_segments`
- `recording_gaps`
- `live_sessions`
- `ai_jobs`
- `video_events`

ตารางที่ถูกใช้จริงตอนนี้คือ `cameras` และ `recording_segments` เป็นหลัก

### VMS API

`vms-api` เปิดที่ port `3000`

ทำแล้ว:

- `GET /api/v1/cameras` list กล้อง
- `POST /api/v1/cameras` เพิ่มกล้อง
- `GET /api/v1/cameras/{camera_id}` ดูกล้องรายตัว
- `PATCH /api/v1/cameras/{camera_id}` แก้ชื่อ, RTSP URL, enabled
- `DELETE /api/v1/cameras/{camera_id}` ลบกล้อง
- `GET /api/v1/edge/connect` WebSocket endpoint ให้ edge-agent ต่อเข้ามา

### Recorder Agent

`recorder-agent` ทำแล้ว:

- init GStreamer
- seed default tenant/site/camera จาก `RTSP_URL` ถ้ายังไม่มีใน DB
- โหลดกล้องที่ `enabled = true` และ `recording_enabled = true`
- สร้าง GStreamer pipeline สำหรับ RTSP H.265:
  - `rtspsrc`
  - `rtph265depay`
  - `h265parse`
  - `splitmuxsink`
- บันทึก segment ลง `./recordings/{camera_id}/...mp4`
- segment duration ตั้งไว้ที่ 60 วินาที
- insert metadata ลง `recording_segments`
- มี reconnect loop พร้อม backoff เมื่อ pipeline หลุด
- แยก credential จาก RTSP URL แล้วส่งให้ `rtspsrc` ผ่าน `user-id` / `user-pw`

### Playback Service

`playback-service` เปิดที่ port `3001`

ทำแล้ว:

- `GET /api/v1/timeline/{camera_id}?start=&end=` query segment ตามกล้องและช่วงเวลา
- serve ไฟล์ใต้ `./recordings` ผ่าน `/recordings`
- default query range คือย้อนหลัง 24 ชั่วโมง ถ้าไม่ส่ง `start` / `end`

### Live / Stream Orchestrator

`stream-orchestrator` เปิดที่ port `3003`

ทำแล้ว:

- `GET /api/v1/live/{camera_id}`
- ดึงข้อมูลกล้องจาก DB
- สร้าง deterministic Janus stream id จาก `camera_id`
- เรียก Janus HTTP API เพื่อ create session, attach streaming plugin, ตรวจ `info`, และสร้าง RTSP mountpoint ถ้ายังไม่มี
- response กลับเป็น:
  - `camera_id`
  - `stream_id`
  - `janus_url`

### Edge Agent

`edge-agent` ทำแล้ว:

- ต่อ outbound ไปยัง `CLOUD_WSS_URL`
- ส่ง registration payload เบื้องต้น
- รับ command จาก WebSocket และ log ไว้

ตอนนี้ยังเป็น skeleton สำหรับ cloud viewing/control channel ยังไม่มี auth จริง, reconnect ถาวร, mTLS หรือ command execution

### Web UI

`web-ui` เป็น Next.js app เปิดผ่าน Docker Compose ที่ port `3002`

ทำแล้ว:

- Dashboard แสดงรายการกล้องจาก `vms-api`
- Live camera card ต่อ WebRTC ผ่าน Janus:
  - ขอ mountpoint จาก `stream-orchestrator`
  - create Janus session
  - attach streaming plugin
  - watch stream
  - negotiate WebRTC กับ browser
  - แสดง debug state ไว้ที่ `window.__opennvrLiveDebug`
- หน้า Recordings:
  - เลือกกล้อง
  - เลือกวันที่
  - โหลด timeline จาก `playback-service`
  - แสดง 24h timeline bar
  - เลือก segment เพื่อ playback
- หน้า AI Events และ Settings ยังเป็น placeholder

### Docker

มี Docker setup แล้ว:

- `docker-compose.yml`
- `docker/monolithic.Dockerfile`
- `docker/web-ui.Dockerfile`
- Docker target สำหรับ Rust services หลัก
- PostgreSQL init migration จาก `db/migrations`
- Janus container พร้อม expose:
  - `8088` HTTP API
  - `8188` WebSocket
  - `8089` HTTPS
  - `10000-10050/udp` RTP ports

## โครงสร้างโปรเจกต์

```text
.
├── common/                Shared Rust models
├── db/migrations/         PostgreSQL schema
├── docker/                Dockerfiles
├── edge-agent/            Edge outbound WebSocket agent
├── playback-service/      Timeline API + recording file serving
├── recorder-agent/        RTSP recorder using GStreamer
├── recordings/            Local recording output
├── stream-orchestrator/   Janus mountpoint orchestration
├── vms-api/               Main camera API
├── web-ui/                Next.js dashboard
├── docker-compose.yml
└── production_ready_vms_core_rust_gstreamer_plan.md
```

## วิธีรันแบบ Docker Compose

ต้องมี Docker และ Docker Compose

```bash
docker compose up --build
```

Services/ports:

| Service | URL / Port |
|---|---|
| Web UI | http://localhost:3002 |
| VMS API | http://localhost:3000 |
| Playback Service | http://localhost:3001 |
| Stream Orchestrator | http://localhost:3003 |
| Janus HTTP API | http://localhost:8088/janus |
| PostgreSQL | localhost:5432 |

หมายเหตุ: `recorder-agent` ใช้ `RTSP_URL` จาก `docker-compose.yml` เป็นกล้องเริ่มต้น ควรเปลี่ยนเป็น RTSP ของเครื่องจริงก่อนรันใน environment อื่น

## วิธีรันแยกตอน dev

### Database

```bash
docker compose up postgres
```

ตั้งค่า env:

```bash
set DATABASE_URL=postgres://postgres:password@localhost:5432/opennvr
```

บน PowerShell:

```powershell
$env:DATABASE_URL="postgres://postgres:password@localhost:5432/opennvr"
```

### Rust services

```bash
cargo run -p vms-api
cargo run -p playback-service
cargo run -p stream-orchestrator
cargo run -p recorder-agent
cargo run -p edge-agent
```

`recorder-agent` ต้องมี GStreamer runtime/plugin ที่รองรับ RTSP และ H.265 ในเครื่อง dev

### Web UI

```bash
cd web-ui
npm install
npm run dev
```

Next.js dev server ปกติเปิดที่ http://localhost:3000 แต่จะชนกับ `vms-api` ถ้ารันพร้อมกัน ให้กำหนด port อื่น เช่น:

```bash
npm run dev -- -p 3002
```

## API ตัวอย่าง

List cameras:

```bash
curl http://localhost:3000/api/v1/cameras
```

Create camera:

```bash
curl -X POST http://localhost:3000/api/v1/cameras \
  -H "Content-Type: application/json" \
  -d "{\"tenant_id\":\"00000000-0000-0000-0000-000000000001\",\"site_id\":\"00000000-0000-0000-0000-000000000002\",\"name\":\"Camera 1\",\"rtsp_main_url\":\"rtsp://user:pass@camera-ip:554/stream\"}"
```

Get timeline:

```bash
curl "http://localhost:3001/api/v1/timeline/{camera_id}"
```

Get live mountpoint:

```bash
curl "http://localhost:3003/api/v1/live/{camera_id}"
```

## ไฟล์ภาพประกอบ

มี screenshot/ภาพทดสอบใน root:

- `opennvr-screenshot.png`
- `opennvr-live.png`
- `opennvr-recordings.png`
- `opennvr-timeline.png`
- `hls-frame.jpg`
- `mp4-frame.jpg`

## สิ่งที่ยังไม่ได้ทำ / ข้อจำกัดตอนนี้

- ยังไม่มี authentication / authorization / RBAC
- ยังไม่มีการเก็บ camera credential แบบปลอดภัย ควรแยก secret ออกจาก RTSP URL ก่อน production
- recorder pipeline ตอนนี้ hardcode สำหรับ H.265 ยังไม่ได้ auto-detect H.264/H.265
- browser playback ของ MP4/H.265 ขึ้นกับ browser/OS อาจเล่นไม่ได้ทุกเครื่อง
- live WebRTC ผ่าน Janus ยังต้องทดสอบ codec compatibility จริงกับกล้องและ browser
- ยังไม่มี retention policy, disk watermark, segment cleanup
- ยังไม่มี recording gap detector ที่ใช้งานจริง
- ยังไม่มี health API/metrics
- `edge-agent` ยังเป็น skeleton
- AI pipeline ยังมี schema เตรียมไว้ แต่ยังไม่มี worker/scheduler
- หน้า Add Camera ใน UI ยังไม่ wired
- หน้า AI Events และ Settings ยังไม่ wired

## งานต่อที่ควรทำ

1. เพิ่ม codec detection ใน recorder-agent แล้วเลือก pipeline H.264/H.265 อัตโนมัติ
2. เพิ่ม Add/Edit Camera ใน Web UI
3. เพิ่ม health endpoint สำหรับทุก service
4. เพิ่ม recording gap detection และ startup reconciliation
5. เพิ่ม retention cleanup สำหรับไฟล์ใน `recordings`
6. แยก secret/credential ออกจาก `rtsp_main_url`
7. เพิ่ม auth ขั้นต่ำให้ API และ live/playback endpoints
8. ปรับ playback ให้รองรับ browser ได้แน่นขึ้น เช่น H.264 export/transcode หรือ MSE/fMP4 path

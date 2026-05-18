# Requirement Change: Edge Machine
## VMS Core แบบ P2P-first, Local Recording, VPS ไม่แบก Video Bandwidth

> เอกสารนี้ระบุ requirement change สำหรับ **เครื่อง Edge ที่อยู่หน้างาน/local site**  
> เป้าหมายคือให้ Edge เป็นตัว ingest กล้อง, record local, ทำ WebRTC P2P กับ Browser และเชื่อม VPS แบบ outbound เท่านั้น

---

## 1. Summary of Change

### เปลี่ยนจากเดิม

```text
Browser / VPS
  -> connect เข้า Edge โดยตรง
  -> ต้องมี public IP หรือ port forward
```

### เป็นแบบใหม่

```text
Edge
  -> เปิด outbound connection ไป VPS
  -> รับคำสั่งผ่าน signaling
  -> ส่ง video ไป Browser แบบ WebRTC P2P
  -> VPS ไม่ relay video
```

---

## 2. Main Responsibility ของ Edge

Edge ต้องทำหน้าที่หลักดังนี้:

```text
1. Pull RTSP จาก IP camera ใน local LAN
2. Record main stream ลง local storage
3. ทำ WebRTC P2P live view กับ Browser
4. ส่ง signaling ผ่าน VPS เท่านั้น
5. รายงาน health/status ไป VPS
6. เตรียม AI tap สำหรับอนาคต
7. ทำ playback/export แบบ on-demand จาก local recording
```

---

## 3. Edge System Architecture

```text
[IP Camera Local LAN]
        |
        | RTSP main/sub stream
        v
[Edge VMS Machine]
        |
        +-- recorder-agent
        |     - Rust + GStreamer
        |     - record H.265/H.264 main stream
        |     - segment video
        |     - local retention
        |
        +-- p2p-webrtc-agent
        |     - Rust/GStreamer webrtcbin หรือ webrtc-rs
        |     - H.264 substream for browser
        |     - WebRTC PeerConnection
        |
        +-- edge-agent
        |     - outbound WSS/mTLS to VPS
        |     - signaling relay
        |     - live session command
        |
        +-- playback-agent
        |     - read local segments
        |     - stream playback via P2P WebRTC
        |
        +-- ai-tap-agent
              - frame sampling
              - segment.completed event
              - future AI processing
```

---

## 4. Functional Requirement Changes

### 4.1 Camera Ingest

Edge ต้องรองรับ:

```text
- RTSP over TCP
- RTSP over UDP optional
- H.264
- H.265
- main stream
- sub stream
- reconnect on failure
- camera health check
```

Default policy:

```text
main stream = H.265 preferred for recording
sub stream  = H.264 preferred for WebRTC live view
```

ถ้ากล้องไม่มี H.264 substream:

```text
Edge ต้องมี transcoding fallback:
H.265 -> decode -> encode H.264 -> WebRTC
```

แต่ transcoding ต้องถือเป็น optional เพราะกิน CPU/GPU มากกว่า remux

---

### 4.2 Local Recording

Edge ต้อง record ที่ local เป็นหลัก

```text
Camera main stream
  -> GStreamer
  -> depay / parse
  -> splitmuxsink
  -> local segment files
  -> local metadata DB
  -> sync metadata to VPS
```

Requirement:

```text
- รองรับ H.265 recording
- รองรับ H.264 recording
- default segment duration: 60 seconds
- write temp file first
- atomic rename after segment complete
- insert recording_segments metadata
- detect recording gap
- retention cleanup by policy
```

Recording file path example:

```text
/data/vms/recordings/
  tenant-001/
    site-001/
      camera-001/
        2026/05/17/14/
          20260517T140000Z_60s.mp4
          20260517T140100Z_60s.mp4
```

---

### 4.3 WebRTC P2P Live View

Edge ต้องสร้าง WebRTC PeerConnection กับ Browser โดยตรง

```text
Browser
  <---- WebRTC P2P video ---->
Edge
```

VPS ใช้แค่ signaling:

```text
Browser -> VPS -> Edge: SDP / ICE
Edge -> VPS -> Browser: SDP / ICE
```

Requirement:

```text
- support ICE
- support STUN
- support trickle ICE
- support connection timeout
- support reconnect
- report selected ICE candidate type
- reject relay candidate if system is configured as p2p_only
```

Allowed candidate type:

```text
host   = LAN direct
srflx  = P2P through NAT using STUN
prflx  = peer reflexive
```

Not allowed in strict P2P mode:

```text
relay = TURN relay
```

เพราะ relay จะทำให้ VPS หรือ TURN server แบก video bandwidth

---

### 4.4 Edge Outbound Tunnel

Edge ต้องไม่ต้องเปิด inbound port จาก Internet

Edge ต้องเปิด connection ออกไป VPS เท่านั้น:

```text
Edge -> VPS: 443/TCP WSS or HTTPS
```

ใช้สำหรับ:

```text
- edge registration
- heartbeat
- live session command
- playback command
- SDP exchange
- ICE candidate exchange
- health report
- recording gap report
```

---

### 4.5 Playback แบบไม่ให้ VPS แบก Bandwidth

Playback ต้องทำแบบ P2P เช่นกัน

```text
Browser requests playback
  -> VPS sends command to Edge
  -> Edge reads local segment
  -> Edge sends playback stream via WebRTC P2P
  -> VPS does not relay media
```

Requirement:

```text
- playback by camera/time range
- local segment lookup
- remux if needed
- optional H.264 transcode for browser
- timeout when P2P fails
```

---

### 4.6 AI-ready Requirement

Edge ต้องเตรียม AI tap ตั้งแต่แรก

AI input modes:

```text
1. live low-res H.264 substream
2. recorded H.265/H.264 segment
3. sampled frames from appsink
```

Event ที่ต้อง emit:

```text
- camera.online
- camera.offline
- segment.started
- segment.completed
- recording.gap_detected
- live.session_started
- live.session_failed
- ai.job_requested
```

---

## 5. Non-functional Requirements

### 5.1 Reliability

```text
- Edge ต้อง record ต่อได้แม้ VPS down
- Edge ต้อง reconnect VPS อัตโนมัติ
- Camera disconnect แล้วต้อง retry ด้วย backoff
- Segment ต้องไม่ corrupt เมื่อ process restart
- ต้องมี DB/file reconciliation ตอน startup
```

### 5.2 Performance

Baseline target ต่อ 1 Edge machine:

```text
Small Edge:
- 4-8 cameras
- 1080p main stream
- no heavy transcoding

Medium Edge:
- 16-32 cameras
- H.265 recording
- H.264 substream live
- limited concurrent viewers

Large Edge:
- 32-64+ cameras
- NVMe required
- optional NVIDIA GPU for transcoding/AI
```

### 5.3 Latency

Target live latency:

```text
LAN P2P: < 1 second to 2 seconds
Internet P2P: 1-5 seconds
Playback: best effort
```

### 5.4 Bandwidth

Edge upload bandwidth depends on viewers:

```text
1 viewer x 1 camera x 2 Mbps = 2 Mbps upload
10 viewers x same camera x 2 Mbps = 20 Mbps upload
```

ดังนั้นต้องมี policy:

```text
- remote live uses substream
- bitrate cap
- max viewers per camera
- auto stop idle session
- multi-camera grid uses low resolution
```

---

## 6. Hardware Requirement

### 6.1 Minimum Edge

เหมาะกับ 4-8 กล้อง

```text
CPU: 4 cores
RAM: 8 GB
Storage: 1 TB SSD/NVMe
Network: 1 Gbps LAN
GPU: optional
OS: Ubuntu Server 22.04/24.04 LTS
```

### 6.2 Recommended Edge

เหมาะกับ 16-32 กล้อง

```text
CPU: 8-16 cores
RAM: 16-32 GB
Storage: NVMe 2-8 TB
Network: 1-2.5 Gbps LAN
GPU: NVIDIA optional for AI/transcode
OS: Ubuntu Server 22.04/24.04 LTS
```

### 6.3 AI-ready Edge

เหมาะกับ AI detection / LPR / VLM pipeline

```text
CPU: 16+ cores
RAM: 32-64 GB
Storage: NVMe 4-16 TB
Network: 2.5-10 Gbps LAN
GPU: NVIDIA RTX / L4 / L40S / Jetson Orin depending on site
```

---

## 7. Software Requirement

### Core

```text
- Rust runtime services
- GStreamer
- GStreamer plugins good/bad/ugly/libav
- PostgreSQL or SQLite local metadata
- systemd or Kubernetes/K3s
- OpenSSL
- NTP/chrony
```

### Optional

```text
- NVIDIA driver
- NVIDIA Container Toolkit
- NVIDIA GPU Operator if using Kubernetes
- Prometheus node exporter
- DCGM exporter if GPU
```

---

## 8. Network Requirement

### Edge outbound requirements

Edge ต้องออก Internet ได้:

```text
443/TCP  -> VPS API / WebSocket signaling
123/UDP  -> NTP
53/UDP   -> DNS
3478/UDP -> STUN server optional
```

### Edge inbound requirements

จาก Internet:

```text
ไม่จำเป็นต้องเปิด inbound port
```

จาก local LAN:

```text
Edge -> Camera RTSP:
554/TCP or custom RTSP port
80/443 optional for camera API/ONVIF
```

### P2P requirement

เพื่อให้ P2P สำเร็จ network ควรอนุญาต:

```text
- UDP outbound
- NAT mapping
- STUN traffic
```

ถ้า network เป็น symmetric NAT หรือ block UDP:

```text
P2P อาจ fail
ถ้า strict p2p_only = ดูไม่ได้
ถ้าเปิด relay fallback = ดูได้แต่ relay server จะกิน bandwidth
```

---

## 9. Security Requirement

```text
- Edge authenticates to VPS using mTLS or signed token
- No plaintext camera password in DB
- Camera credentials stored in encrypted secret
- Signaling messages must be session-scoped
- Live session token must expire
- Audit all live/playback/export commands
- Edge must reject unauthorized session command
```

---

## 10. Observability Requirement

Edge ต้องส่ง metrics:

```text
camera_online
camera_fps
camera_bitrate
camera_packet_loss
recording_segment_completed_total
recording_gap_total
recording_bytes_total
disk_free_bytes
edge_vps_connection_status
webrtc_session_active
webrtc_ice_failed_total
webrtc_selected_candidate_type
```

Logs ต้องมี:

```text
- camera_id
- site_id
- session_id
- recorder_id
- trace_id
```

---

## 11. Failure Handling

### VPS down

Expected behavior:

```text
- local recording continues
- live remote unavailable
- local health buffered
- sync when VPS returns
```

### Camera down

Expected behavior:

```text
- mark camera offline
- retry with backoff
- create recording gap
- send alert to VPS when connected
```

### P2P failed

Expected behavior:

```text
- show connection failed
- report ICE failure reason
- do not use TURN if p2p_only
- suggest relay mode if policy allows
```

### Disk full

Expected behavior:

```text
- apply retention
- stop low-priority recording if needed
- alert critical
- never silently drop recording
```

---

## 12. Edge Acceptance Criteria

Edge implementation is accepted when:

```text
1. Add RTSP camera from VPS UI and Edge starts ingesting
2. Edge records H.265 main stream locally
3. Edge records H.264 main stream locally
4. Edge can provide H.264 WebRTC P2P live view
5. VPS bandwidth stays near signaling-only during live view
6. If VPS disconnects, Edge recording continues
7. Recording segment index can be queried
8. P2P failure is detected and reported
9. Recording gap is detected after camera outage
10. AI segment.completed event is emitted
```

---

## 13. Implementation Priority

```text
P0:
- edge-agent outbound WSS
- camera ingest
- local recording
- basic P2P live

P1:
- playback P2P
- recording gap detection
- local retention
- metrics

P2:
- AI tap
- H.265 -> H.264 transcoding fallback
- edge failover
- local web admin fallback
```

---

## 14. Key Risks

```text
1. P2P may fail in strict NAT/corporate firewall
2. H.265 direct browser live is not reliable enough
3. Local upload bandwidth may be insufficient for many viewers
4. Transcoding can overload CPU/GPU
5. Disk retention policy mistakes can delete evidence
```

---

## 15. Final Edge Requirement Statement

Edge machine must be designed as an autonomous local VMS node that can ingest and record camera streams without cloud dependency, while using the VPS only for control/signaling. Live view and playback should use WebRTC P2P whenever possible so that video bandwidth does not pass through the VPS.

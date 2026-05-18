# OpenNVR Future Plan

เอกสารนี้เป็นแผนงานต่อจากสถานะปัจจุบันของ OpenNVR prototype โดยจัดลำดับตามสิ่งที่ทำแล้วจะทำให้ระบบใช้งานจริงขึ้นทีละขั้น

## เป้าหมายระยะสั้น

ทำให้ MVP ใช้งานกับกล้องจริงได้ครบ flow:

```text
Add camera -> record RTSP -> index segment -> live view -> timeline playback
```

## Phase 1: Camera Management

เป้าหมาย: เพิ่ม/แก้/ลบกล้องจากหน้าเว็บได้จริง

งานที่ต้องทำ:

- เพิ่ม Add Camera modal/form ใน `web-ui`
- เรียก `POST /api/v1/cameras`
- เพิ่ม Edit Camera UI
- เรียก `PATCH /api/v1/cameras/{camera_id}`
- เพิ่ม Delete Camera action
- validate RTSP URL ขั้นต้น
- refresh camera list หลังเพิ่ม/แก้/ลบ

Acceptance criteria:

- ผู้ใช้เพิ่มกล้องจากหน้าเว็บได้
- กล้องใหม่ปรากฏใน Dashboard โดยไม่ต้องแก้ DB เอง
- recorder-agent เห็นกล้องใหม่ในการ poll รอบถัดไป

## Phase 2: Recorder Codec Support

เป้าหมาย: recorder ใช้ได้กับทั้ง H.264 และ H.265

งานที่ต้องทำ:

- เพิ่ม codec field/config ให้ camera หรือ auto-detect จาก RTSP
- เลือก GStreamer pipeline ตาม codec:
  - H.264: `rtph264depay ! h264parse ! splitmuxsink`
  - H.265: `rtph265depay ! h265parse ! splitmuxsink`
- บันทึก codec จริงลง `recording_segments.codec`
- เพิ่ม error message ที่ชัดเจนเมื่อ codec ไม่รองรับ

Acceptance criteria:

- กล้อง H.264 บันทึกได้
- กล้อง H.265 บันทึกได้
- timeline แสดง codec ถูกต้อง

## Phase 3: Health And Status

เป้าหมาย: debug ระบบได้ง่ายขึ้น

งานที่ต้องทำ:

- เพิ่ม `GET /health` ทุก service
- เพิ่ม recorder status:
  - camera id
  - rtsp url หรือ camera name
  - running/stopped/error
  - last segment time
  - last error
- เพิ่ม camera status ใน API/UI
- เพิ่ม basic logs ที่มี camera id และ service name ชัดเจน

Acceptance criteria:

- เปิดหน้า UI แล้วเห็นว่ากล้อง online/offline/recording
- รู้ได้ว่า recorder หยุดเพราะ RTSP, DB หรือ GStreamer

## Phase 4: Recording Reliability

เป้าหมาย: ลดโอกาส timeline เพี้ยนและรู้เมื่อมี recording gap

งานที่ต้องทำ:

- เพิ่ม recording gap detection
- เพิ่ม startup reconciliation:
  - scan files ใน `recordings/`
  - เทียบกับ `recording_segments`
  - insert missing segment หรือ mark orphan file
- เขียน temp file ก่อน แล้วค่อย finalize segment
- เพิ่ม handling เมื่อ DB unavailable ตอน segment ปิด

Acceptance criteria:

- ถ้า recorder restart ระบบไม่สร้างข้อมูล timeline ผิด
- ถ้ามีช่วงกล้องหลุด มี row ใน `recording_gaps`
- segment file กับ DB index ตรวจสอบย้อนหลังได้

## Phase 5: Playback Improvements

เป้าหมาย: playback บน browser เสถียรขึ้น

งานที่ต้องทำ:

- ตรวจ compatibility ของ MP4/H.265 ใน browser target
- เพิ่ม H.264 playback/export fallback
- เพิ่ม signed playback URL ในอนาคต
- รองรับ HTTP range request ให้ชัดเจน
- เพิ่ม clip export จากหลาย segment

Acceptance criteria:

- ผู้ใช้เลือกเวลาบน timeline แล้วเล่นวิดีโอได้สม่ำเสมอ
- ถ้า browser เล่น codec ตรงไม่ได้ ต้องมี fallback ที่ใช้งานได้

## Phase 6: Live View Hardening

เป้าหมาย: live WebRTC ใช้งานจริงกับกล้องหลายรุ่นได้มากขึ้น

งานที่ต้องทำ:

- ทดสอบ Janus กับ H.264 RTSP เป็น baseline
- เพิ่ม fallback จาก main stream ไป sub stream
- เพิ่ม TURN/STUN config
- เพิ่ม live session lifecycle:
  - create
  - keepalive
  - expire
  - revoke
- แสดง error ใน UI ให้รู้ว่า fail ที่ Janus, RTSP หรือ WebRTC

Acceptance criteria:

- live view ใช้งานได้กับ H.264 camera/substream
- เมื่อ Janus หรือ RTSP fail UI แสดงสาเหตุที่ debug ได้

## Phase 7: Security Baseline

เป้าหมาย: หยุดเก็บ credential แบบ plaintext ใน flow หลัก

งานที่ต้องทำ:

- แยก camera credential ออกจาก `rtsp_main_url`
- เพิ่ม `secret_ref` หรือ encrypted credential storage
- เพิ่ม auth ขั้นต่ำให้ API
- เพิ่ม permission scope เบื้องต้น:
  - view live
  - view playback
  - manage camera
- เพิ่ม audit log สำหรับ action สำคัญ

Acceptance criteria:

- API ไม่เปิดให้ใครก็ได้เพิ่ม/ลบกล้อง
- RTSP password ไม่ถูกโชว์ตรง ๆ ใน UI/API response

## Phase 8: Storage Retention

เป้าหมาย: ป้องกัน disk เต็ม

งานที่ต้องทำ:

- เพิ่ม retention worker
- ลบ segment เก่าตามจำนวนวัน
- ลบ DB row ให้สัมพันธ์กับไฟล์
- เพิ่ม disk watermark
- เพิ่ม per-camera quota ในอนาคต

Acceptance criteria:

- ระบบลบ recording เก่าตาม policy ได้
- recorder หยุดหรือแจ้งเตือนก่อน disk เต็ม

## Phase 9: Edge And Cloud Path

เป้าหมาย: เตรียม cloud viewing/control channel ให้ใช้งานจริง

งานที่ต้องทำ:

- เพิ่ม reconnect loop ใน `edge-agent`
- เพิ่ม authentication/token สำหรับ edge registration
- เพิ่ม command schema
- เพิ่ม command execution เบื้องต้น เช่น start live relay
- เพิ่ม mTLS หรือ secure transport design

Acceptance criteria:

- edge-agent ต่อ cloud/control API แล้ว reconnect เองได้
- command จาก control plane ถูก validate ก่อนทำงาน

## Phase 9.5: Edge WebRTC P2P Data Plane (Pending Implementation)

เป้าหมาย: ทำให้ Edge สามารถสตรีมวิดีโอ Live และ Playback ทะลุแบบ P2P ไปยัง Browser ได้โดยตรง (VPS ไม่แบก Bandwidth) ตาม Requirement ใหม่

งานที่ต้องทำ:

- ผูก Signal `on-negotiation-needed` และ `on-ice-candidate` ของ `webrtcbin` ใน `p2p-webrtc-agent` ให้ทำงานร่วมกับ Rust
- นำ SDP Offer และ ICE Candidate ส่งกลับไปที่ Cloud ผ่าน WebSocket (`edge-agent`)
- เพิ่มลอจิก Transcode วิดีโอย้อนหลัง (Playback) จาก H.265 ให้กลายเป็น H.264 ก่อนส่งเข้า `webrtcbin` สำหรับ Browser ที่ไม่รองรับ H.265
- รวบรวมและส่ง Metrics ประจำเครื่อง (เช่น `camera_fps`, `disk_free_bytes`, `recording_gap_total`) กลับไปยัง VPS อย่างสม่ำเสมอ

Acceptance criteria:

- ผู้ใช้สามารถเปิดดู Live และ Playback ผ่าน Cloud โดยใช้การเชื่อมต่อ P2P สำเร็จ
- Browser ที่ไม่รองรับ H.265 สามารถดู Playback ที่ถูกบันทึกเป็น H.265 ได้ผ่านการ Transcode
- VPS ได้รับข้อมูล Health/Metrics จาก Edge เครื่องนั้นๆ

## Phase 10: AI Ready Pipeline

เป้าหมาย: เตรียมข้อมูลให้ AI worker ในอนาคต

งานที่ต้องทำ:

- emit segment completed event
- เพิ่ม AI job scheduler เบื้องต้น
- เพิ่ม frame sampling path จาก segment หรือ live stream
- เขียนผลลัพธ์ลง `video_events`
- เตรียม metadata format สำหรับ detection/LPR/VLM summary

Acceptance criteria:

- เมื่อ segment ใหม่ถูกบันทึก ระบบสร้าง event/job ได้
- AI worker ภายนอกอ่าน segment แล้วเขียน event กลับเข้า DB ได้

## ลำดับที่แนะนำให้ทำก่อน

1. Add Camera UI
2. Recorder H.264/H.265 support
3. Health/status endpoint
4. Recording gap detection
5. Playback fallback
6. Retention cleanup
7. Security baseline

เหตุผล: 3 งานแรกทำให้ MVP ใช้งานและ debug ได้จริงก่อน ส่วน reliability/security/storage ค่อยเสริมหลัง pipeline หลักนิ่งแล้ว

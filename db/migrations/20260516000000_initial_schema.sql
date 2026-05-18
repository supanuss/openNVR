-- 3.1 Tenants
CREATE TABLE tenants (
  id UUID PRIMARY KEY,
  name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active',
  created_at TIMESTAMPTZ DEFAULT now()
);

-- 3.2 Sites
CREATE TABLE sites (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  timezone TEXT NOT NULL DEFAULT 'Asia/Bangkok',
  status TEXT NOT NULL DEFAULT 'active',
  created_at TIMESTAMPTZ DEFAULT now()
);

-- 3.3 Cameras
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

-- 3.4 Recorder assignments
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

-- 3.5 Recording segments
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

-- 3.6 Recording gaps
CREATE TABLE recording_gaps (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  site_id UUID NOT NULL REFERENCES sites(id),
  camera_id UUID NOT NULL REFERENCES cameras(id),

  gap_start TIMESTAMPTZ NOT NULL,
  gap_end TIMESTAMPTZ,
  reason TEXT,
  severity TEXT NOT NULL DEFAULT 'warning',

  created_at TIMESTAMPTZ DEFAULT now()
);

-- 3.7 Live sessions
CREATE TABLE live_sessions (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  site_id UUID NOT NULL REFERENCES sites(id),
  camera_id UUID NOT NULL REFERENCES cameras(id),

  user_id UUID NOT NULL,
  gateway_type TEXT NOT NULL, -- janus | livekit
  gateway_session_id TEXT,
  token_hash TEXT NOT NULL,

  status TEXT NOT NULL DEFAULT 'active',
  expires_at TIMESTAMPTZ NOT NULL,
  created_at TIMESTAMPTZ DEFAULT now()
);

-- 3.8 AI jobs
CREATE TABLE ai_jobs (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  site_id UUID NOT NULL REFERENCES sites(id),
  camera_id UUID NOT NULL REFERENCES cameras(id),

  job_type TEXT NOT NULL, -- live_detect | batch_detect | lpr | embedding | vlm_summary
  source_type TEXT NOT NULL, -- live | segment | clip
  source_ref TEXT NOT NULL,

  status TEXT NOT NULL DEFAULT 'pending',
  priority INTEGER NOT NULL DEFAULT 100,

  created_at TIMESTAMPTZ DEFAULT now(),
  started_at TIMESTAMPTZ,
  finished_at TIMESTAMPTZ
);

-- 3.9 Events
CREATE TABLE video_events (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  site_id UUID NOT NULL REFERENCES sites(id),
  camera_id UUID NOT NULL REFERENCES cameras(id),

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

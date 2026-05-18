"use client";
import type React from "react";
import { useEffect, useRef, useState } from "react";

type Camera = {
  id: string;
  tenant_id?: string;
  site_id?: string;
  name: string;
  rtsp_main_url: string;
  enabled: boolean;
  recording_enabled: boolean;
};

type Recording = {
  id: string;
  start_time: string;
  end_time: string;
  duration_ms: number;
  path: string;
  codec: string;
  container: string;
  status: string;
};

type View = "dashboard" | "recordings" | "ai" | "settings";

type LiveMountpoint = {
  camera_id: string;
  stream_id: number;
  janus_url: string;
};

type JanusJsep = {
  type: RTCSdpType;
  sdp: string;
};

type JanusEvent = {
  janus?: string;
  session_id?: number;
  sender?: number;
  jsep?: JanusJsep;
  plugindata?: {
    data?: {
      streaming?: string;
      result?: {
        status?: string;
      };
      error?: string;
    };
  };
};

type LiveDebugState = {
  status?: string;
  error?: string | null;
  connectionState?: RTCPeerConnectionState;
  iceConnectionState?: RTCIceConnectionState;
  iceGatheringState?: RTCIceGatheringState;
  signalingState?: RTCSignalingState;
  bytesReceived?: number;
  packetsReceived?: number;
  framesDecoded?: number;
  frameWidth?: number;
  frameHeight?: number;
  localCandidates?: number;
  trickleCompleted?: boolean;
};

declare global {
  interface Window {
    __opennvrLiveDebug?: Record<string, LiveDebugState>;
  }
}

function uniqueCameras(cameras: Camera[]) {
  const seen = new Set<string>();
  return cameras.filter((camera) => {
    const key = camera.rtsp_main_url || camera.id;
    if (seen.has(key)) {
      return false;
    }
    seen.add(key);
    return true;
  });
}

function recordingUrl(recording: Recording) {
  const path = recording.path.replace(/^\.\//, "");
  return `http://localhost:3001/${path}`;
}

function formatDuration(ms: number) {
  return `${Math.max(1, Math.round(ms / 1000))}s`;
}

function dateInputValue(date = new Date()) {
  const year = date.getFullYear();
  const month = `${date.getMonth() + 1}`.padStart(2, "0");
  const day = `${date.getDate()}`.padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function dayRange(dateValue: string) {
  const start = new Date(`${dateValue}T00:00:00`);
  const end = new Date(start);
  end.setDate(start.getDate() + 1);
  return { start, end };
}

function recordingStart(recording: Recording) {
  const start = new Date(recording.start_time);
  const end = new Date(recording.end_time);
  if (end.getTime() > start.getTime()) {
    return start;
  }

  return new Date(start.getTime() - recording.duration_ms);
}

function recordingEnd(recording: Recording) {
  const start = recordingStart(recording);
  const end = new Date(recording.end_time);
  if (end.getTime() > start.getTime()) {
    return end;
  }

  return new Date(start.getTime() + recording.duration_ms);
}

function formatTime(value: Date) {
  return new Intl.DateTimeFormat("th-TH", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).format(value);
}

function initialView(): View {
  if (typeof window === "undefined") {
    return "dashboard";
  }

  const hash = window.location.hash.replace("#", "");
  return hash === "recordings" || hash === "ai" || hash === "settings" ? hash : "dashboard";
}

function TimelineBar({
  recordings,
  selectedDate,
  selectedRecording,
  selectedTime,
  onSelectTime,
}: {
  recordings: Recording[];
  selectedDate: string;
  selectedRecording: Recording | null;
  selectedTime: Date | null;
  onSelectTime: (time: Date) => void;
}) {
  const { start, end } = dayRange(selectedDate);
  const startMs = start.getTime();
  const durationMs = end.getTime() - startMs;
  const hours = Array.from({ length: 25 }, (_, hour) => hour);

  const handleClick = (event: React.MouseEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    onSelectTime(new Date(startMs + ratio * durationMs));
  };

  return (
    <section className="rounded-2xl border border-gray-800 bg-gray-900 p-4">
      <div className="mb-3 flex items-center justify-between text-sm">
        <span className="font-semibold text-gray-200">24h Timeline</span>
        <span className="font-mono text-xs text-gray-500">
          {selectedTime ? formatTime(selectedTime) : "Select recorded time"}
        </span>
      </div>

      <div className="relative h-24 rounded-lg border border-gray-700 bg-gray-950" onClick={handleClick}>
        <div className="absolute inset-x-0 top-0 flex h-full">
          {hours.slice(0, -1).map((hour) => (
            <div key={hour} className="h-full flex-1 border-r border-gray-800 last:border-r-0" />
          ))}
        </div>

        <div className="absolute inset-x-0 top-8 h-8 bg-gray-800/80">
          {recordings.map((recording) => {
            const segmentStart = recordingStart(recording).getTime();
            const segmentEnd = recordingEnd(recording).getTime();
            const left = ((Math.max(segmentStart, startMs) - startMs) / durationMs) * 100;
            const width = ((Math.min(segmentEnd, end.getTime()) - Math.max(segmentStart, startMs)) / durationMs) * 100;
            if (width <= 0) {
              return null;
            }

            const active = selectedRecording?.id === recording.id;
            return (
              <button
                key={recording.id}
                className={`absolute top-1 h-6 min-w-1 rounded-sm ${active ? "bg-amber-300" : "bg-emerald-400 hover:bg-emerald-300"}`}
                style={{ left: `${left}%`, width: `${Math.max(width, 0.15)}%` }}
                title={`${formatTime(recordingStart(recording))} - ${formatTime(recordingEnd(recording))}`}
                onClick={(event) => {
                  event.stopPropagation();
                  onSelectTime(recordingStart(recording));
                }}
              />
            );
          })}
        </div>

        {selectedTime ? (
          <div
            className="absolute bottom-0 top-0 w-px bg-red-400"
            style={{ left: `${((selectedTime.getTime() - startMs) / durationMs) * 100}%` }}
          >
            <div className="-ml-1.5 h-3 w-3 rounded-full bg-red-400" />
          </div>
        ) : null}

        <div className="absolute inset-x-0 bottom-1 flex justify-between px-2 text-[10px] text-gray-500">
          {hours.filter((hour) => hour % 2 === 0).map((hour) => (
            <span key={hour}>{`${hour}`.padStart(2, "0")}</span>
          ))}
        </div>
      </div>

      <div className="mt-3 flex items-center gap-5 text-xs text-gray-500">
        <span className="flex items-center gap-2"><span className="h-2 w-5 rounded-sm bg-emerald-400" />Regular</span>
        <span className="flex items-center gap-2"><span className="h-2 w-5 rounded-sm bg-amber-300" />Selected</span>
      </div>
    </section>
  );
}

function LiveVideo({ camera }: { camera: Camera }) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [status, setStatus] = useState("Connecting");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!camera.enabled) {
      setStatus("Disabled");
      return;
    }

    let cancelled = false;
    let sessionId: number | null = null;
    let handleId: number | null = null;
    let peer: RTCPeerConnection | null = null;
    let pollAbort: AbortController | null = null;
    let keepAliveTimer: ReturnType<typeof setInterval> | null = null;
    let statsTimer: ReturnType<typeof setInterval> | null = null;

    const transaction = () => crypto.randomUUID().replaceAll("-", "");
    const updateDebug = (patch: LiveDebugState) => {
      window.__opennvrLiveDebug = {
        ...(window.__opennvrLiveDebug ?? {}),
        [camera.id]: {
          ...(window.__opennvrLiveDebug?.[camera.id] ?? {}),
          ...patch,
        },
      };
    };

    const janusPost = async (janusUrl: string, path: string, payload: unknown) => {
      const response = await fetch(`${janusUrl}${path}`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      if (!response.ok) {
        throw new Error(`Janus HTTP ${response.status}`);
      }
      return response.json();
    };

    const startWebRtc = async (janusUrl: string, event: JanusEvent) => {
      if (!event.jsep || !sessionId || !handleId) {
        return;
      }

      setStatus("Negotiating");
      updateDebug({ status: "Negotiating", error: null });
      peer = new RTCPeerConnection();
      peer.ontrack = (trackEvent) => {
        const [stream] = trackEvent.streams;
        if (videoRef.current) {
          videoRef.current.srcObject = stream ?? new MediaStream([trackEvent.track]);
          videoRef.current.play().catch(() => {});
        }
        setStatus("Receiving");
        updateDebug({ status: "Receiving" });
      };
      peer.onconnectionstatechange = () => {
        if (!peer || cancelled) {
          return;
        }
        updateDebug({
          connectionState: peer.connectionState,
          iceConnectionState: peer.iceConnectionState,
          iceGatheringState: peer.iceGatheringState,
          signalingState: peer.signalingState,
        });
        if (peer.connectionState === "failed" || peer.connectionState === "disconnected") {
          setStatus("Disconnected");
          updateDebug({ status: "Disconnected" });
        }
      };
      peer.oniceconnectionstatechange = () => {
        if (peer) {
          updateDebug({ iceConnectionState: peer.iceConnectionState });
        }
      };
      peer.onicegatheringstatechange = () => {
        if (peer) {
          updateDebug({ iceGatheringState: peer.iceGatheringState });
        }
      };
      let localCandidates = 0;
      peer.onicecandidate = (candidateEvent) => {
        if (!sessionId || !handleId) {
          return;
        }
        if (candidateEvent.candidate) {
          localCandidates += 1;
          updateDebug({ localCandidates });
          janusPost(janusUrl, `/${sessionId}/${handleId}`, {
            janus: "trickle",
            transaction: transaction(),
            candidate: candidateEvent.candidate.toJSON(),
          }).catch(() => {});
        } else {
          updateDebug({ trickleCompleted: true });
          janusPost(janusUrl, `/${sessionId}/${handleId}`, {
            janus: "trickle",
            transaction: transaction(),
            candidate: { completed: true },
          }).catch(() => {});
        }
      };

      statsTimer = setInterval(() => {
        if (!peer) {
          return;
        }
        peer.getStats().then((stats) => {
          stats.forEach((report) => {
            if (report.type === "inbound-rtp" && (report.kind === "video" || report.mediaType === "video")) {
              updateDebug({
                bytesReceived: report.bytesReceived,
                packetsReceived: report.packetsReceived,
                framesDecoded: report.framesDecoded,
                frameWidth: report.frameWidth,
                frameHeight: report.frameHeight,
              });
            }
          });
        }).catch(() => {});
      }, 1000);

      await peer.setRemoteDescription(event.jsep);
      const answer = await peer.createAnswer();
      await peer.setLocalDescription(answer);
      updateDebug({
        connectionState: peer.connectionState,
        iceConnectionState: peer.iceConnectionState,
        iceGatheringState: peer.iceGatheringState,
        signalingState: peer.signalingState,
      });

      await janusPost(janusUrl, `/${sessionId}/${handleId}`, {
        janus: "message",
        transaction: transaction(),
        body: { request: "start" },
        jsep: peer.localDescription,
      });
    };

    const pollEvents = async (janusUrl: string) => {
      while (!cancelled && sessionId) {
        pollAbort = new AbortController();
        const response = await fetch(`${janusUrl}/${sessionId}?rid=${Date.now()}&maxev=1`, {
          signal: pollAbort.signal,
        });
        if (!response.ok) {
          throw new Error(`Janus event HTTP ${response.status}`);
        }

        const event = (await response.json()) as JanusEvent;
        const pluginData = event.plugindata?.data;
        if (pluginData?.error) {
          throw new Error(pluginData.error);
        }
        if (event.jsep) {
          await startWebRtc(janusUrl, event);
        }
        if (pluginData?.result?.status === "started") {
          setStatus("Receiving");
          updateDebug({ status: "Receiving" });
        }
      }
    };

    const connect = async () => {
      try {
        setError(null);
        setStatus("Connecting");
        updateDebug({ status: "Connecting", error: null });
        const mountpointResponse = await fetch(`http://localhost:3003/api/v1/live/${camera.id}`);
        if (!mountpointResponse.ok) {
          throw new Error(`Live API HTTP ${mountpointResponse.status}`);
        }
        const mountpoint = (await mountpointResponse.json()) as LiveMountpoint;
        const janusUrl = mountpoint.janus_url;

        const session = await janusPost(janusUrl, "", {
          janus: "create",
          transaction: transaction(),
        });
        sessionId = session.data.id;

        const attach = await janusPost(janusUrl, `/${sessionId}`, {
          janus: "attach",
          plugin: "janus.plugin.streaming",
          transaction: transaction(),
        });
        handleId = attach.data.id;

        keepAliveTimer = setInterval(() => {
          if (!sessionId) {
            return;
          }
          janusPost(janusUrl, `/${sessionId}`, {
            janus: "keepalive",
            transaction: transaction(),
          }).catch(() => {});
        }, 25000);

        pollEvents(janusUrl).catch((pollError) => {
          if (!cancelled) {
            setError(pollError instanceof Error ? pollError.message : "Janus event error");
            setStatus("Error");
          }
        });

        setStatus("Preparing");
        updateDebug({ status: "Preparing" });
        await janusPost(janusUrl, `/${sessionId}/${handleId}`, {
          janus: "message",
          transaction: transaction(),
          body: {
            request: "watch",
            id: mountpoint.stream_id,
            offer_audio: false,
            offer_video: true,
          },
        });
      } catch (connectError) {
        if (!cancelled) {
          setError(connectError instanceof Error ? connectError.message : "WebRTC connect failed");
          setStatus("Error");
          updateDebug({
            status: "Error",
            error: connectError instanceof Error ? connectError.message : "WebRTC connect failed",
          });
        }
      }
    };

    connect();

    return () => {
      cancelled = true;
      pollAbort?.abort();
      if (keepAliveTimer) {
        clearInterval(keepAliveTimer);
      }
      if (statsTimer) {
        clearInterval(statsTimer);
      }
      peer?.close();
      if (videoRef.current) {
        videoRef.current.srcObject = null;
      }
    };
  }, [camera.enabled, camera.id]);

  return (
    <div className="aspect-video bg-black relative flex items-center justify-center overflow-hidden">
      <video
        ref={videoRef}
        className="h-full w-full object-contain"
        muted
        playsInline
        autoPlay
        onLoadedMetadata={(event) => {
          const video = event.currentTarget;
          if (video.videoWidth > 0 && video.videoHeight > 0) {
            setStatus("Live");
            window.__opennvrLiveDebug = {
              ...(window.__opennvrLiveDebug ?? {}),
              [camera.id]: {
                ...(window.__opennvrLiveDebug?.[camera.id] ?? {}),
                status: "Live",
                frameWidth: video.videoWidth,
                frameHeight: video.videoHeight,
              },
            };
          }
        }}
      />
      {status !== "Live" ? (
        <div className="absolute inset-0 flex flex-col items-center justify-center bg-black/80 px-6 text-center">
          <div className="text-sm font-semibold text-gray-300">{camera.name}</div>
          <div className="mt-2 text-xs text-gray-500">{error ?? status}</div>
        </div>
      ) : null}
      <div className="absolute top-3 left-3 rounded-full bg-black/70 px-2.5 py-1 text-xs font-semibold text-gray-200">
        WebRTC Live
      </div>
    </div>
  );
}

export default function Dashboard() {
  const playbackVideoRef = useRef<HTMLVideoElement>(null);
  const [cameras, setCameras] = useState<Camera[]>([]);
  const [loading, setLoading] = useState(true);
  const [view, setView] = useState<View>(initialView);
  const [selectedCameraId, setSelectedCameraId] = useState<string | null>(null);
  const [selectedDate, setSelectedDate] = useState(dateInputValue);
  const [recordings, setRecordings] = useState<Recording[]>([]);
  const [selectedRecording, setSelectedRecording] = useState<Recording | null>(null);
  const [selectedTime, setSelectedTime] = useState<Date | null>(null);
  const [playbackOffset, setPlaybackOffset] = useState(0);
  const [recordingsLoading, setRecordingsLoading] = useState(false);

  // Modal & Dropdown states
  const [isAddModalOpen, setIsAddModalOpen] = useState(false);
  const [editingCamera, setEditingCamera] = useState<Camera | null>(null);
  const [deletingCamera, setDeletingCamera] = useState<Camera | null>(null);
  const [activeMenuCameraId, setActiveMenuCameraId] = useState<string | null>(null);

  // Form states
  const [formName, setFormName] = useState("");
  const [formRtspUrl, setFormRtspUrl] = useState("");
  const [formEnabled, setFormEnabled] = useState(true);
  const [formError, setFormError] = useState<string | null>(null);
  const [formSubmitting, setFormSubmitting] = useState(false);

  const fetchCameras = () => {
    return fetch("http://localhost:3000/api/v1/cameras")
      .then((res) => res.json())
      .then((data: Camera[]) => {
        const unique = uniqueCameras(data);
        setCameras(unique);
        setSelectedCameraId((current) => {
          if (current && unique.some((c) => c.id === current)) {
            return current;
          }
          return unique[0]?.id ?? null;
        });
        setLoading(false);
      })
      .catch((err) => {
        console.error("Failed to fetch cameras", err);
        setLoading(false);
      });
  };

  useEffect(() => {
    fetchCameras();
  }, []);

  useEffect(() => {
    const handleOutsideClick = () => {
      setActiveMenuCameraId(null);
    };
    window.addEventListener("click", handleOutsideClick);
    return () => window.removeEventListener("click", handleOutsideClick);
  }, []);

  const validateRtspUrl = (url: string): boolean => {
    const trimmed = url.trim();
    if (!trimmed) {
      setFormError("RTSP URL is required");
      return false;
    }
    const lower = trimmed.toLowerCase();
    if (!lower.startsWith("rtsp://") && !lower.startsWith("rtsps://")) {
      setFormError("RTSP URL must start with 'rtsp://' or 'rtsps://'");
      return false;
    }
    setFormError(null);
    return true;
  };

  const handleOpenAddModal = () => {
    setFormName("");
    setFormRtspUrl("");
    setFormEnabled(true);
    setFormError(null);
    setIsAddModalOpen(true);
  };

  const handleOpenEditModal = (cam: Camera) => {
    setFormName(cam.name);
    setFormRtspUrl(cam.rtsp_main_url);
    setFormEnabled(cam.enabled);
    setFormError(null);
    setEditingCamera(cam);
  };

  const handleAddCamera = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!validateRtspUrl(formRtspUrl)) {
      return;
    }
    if (!formName.trim()) {
      setFormError("Camera name is required");
      return;
    }

    setFormSubmitting(true);
    setFormError(null);

    const firstCamera = cameras[0];
    const tenant_id = firstCamera?.tenant_id || "00000000-0000-0000-0000-000000000001";
    const site_id = firstCamera?.site_id || "00000000-0000-0000-0000-000000000002";

    try {
      const response = await fetch("http://localhost:3000/api/v1/cameras", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          tenant_id,
          site_id,
          name: formName.trim(),
          rtsp_main_url: formRtspUrl.trim(),
        }),
      });

      if (!response.ok) {
        const errorText = await response.text();
        throw new Error(errorText || `Failed to add camera (HTTP ${response.status})`);
      }

      await fetchCameras();
      setIsAddModalOpen(false);
    } catch (err) {
      console.error(err);
      setFormError(err instanceof Error ? err.message : "An unexpected error occurred");
    } finally {
      setFormSubmitting(false);
    }
  };

  const handleEditCamera = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!editingCamera) {
      return;
    }
    if (!validateRtspUrl(formRtspUrl)) {
      return;
    }
    if (!formName.trim()) {
      setFormError("Camera name is required");
      return;
    }

    setFormSubmitting(true);
    setFormError(null);

    try {
      const response = await fetch(`http://localhost:3000/api/v1/cameras/${editingCamera.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          name: formName.trim(),
          rtsp_main_url: formRtspUrl.trim(),
          enabled: formEnabled,
        }),
      });

      if (!response.ok) {
        const errorText = await response.text();
        throw new Error(errorText || `Failed to update camera (HTTP ${response.status})`);
      }

      await fetchCameras();
      setEditingCamera(null);
    } catch (err) {
      console.error(err);
      setFormError(err instanceof Error ? err.message : "An unexpected error occurred");
    } finally {
      setFormSubmitting(false);
    }
  };

  const handleDeleteCamera = async () => {
    if (!deletingCamera) {
      return;
    }

    setFormSubmitting(true);
    setFormError(null);

    try {
      const response = await fetch(`http://localhost:3000/api/v1/cameras/${deletingCamera.id}`, {
        method: "DELETE",
      });

      if (!response.ok) {
        const errorText = await response.text();
        throw new Error(errorText || `Failed to delete camera (HTTP ${response.status})`);
      }

      await fetchCameras();
      setDeletingCamera(null);
    } catch (err) {
      console.error(err);
      alert(err instanceof Error ? err.message : "Failed to delete camera");
    } finally {
      setFormSubmitting(false);
    }
  };

  useEffect(() => {
    if (view !== "recordings" || !selectedCameraId) {
      return;
    }

    setRecordingsLoading(true);
    const { start, end } = dayRange(selectedDate);
    const params = new URLSearchParams({
      start: start.toISOString(),
      end: end.toISOString(),
    });

    fetch(`http://localhost:3001/api/v1/timeline/${selectedCameraId}?${params}`)
      .then((res) => res.json())
      .then((data: Recording[]) => {
        const playable = data
          .filter((recording) => recording.codec === "h264" || recording.codec === "h265")
          .sort((a, b) => recordingStart(a).getTime() - recordingStart(b).getTime());
        setRecordings(playable);
        const latest = playable.at(-1) ?? null;
        setSelectedRecording(latest);
        setSelectedTime(latest ? recordingStart(latest) : null);
        setPlaybackOffset(0);
      })
      .catch((err) => {
        console.error("Failed to fetch recordings", err);
        setRecordings([]);
        setSelectedRecording(null);
      })
      .finally(() => setRecordingsLoading(false));
  }, [selectedCameraId, selectedDate, view]);

  const navItems: Array<{ id: View; label: string }> = [
    { id: "dashboard", label: "Dashboard" },
    { id: "recordings", label: "Recordings" },
    { id: "ai", label: "AI Events" },
    { id: "settings", label: "Settings" },
  ];

  const changeView = (nextView: View) => {
    setView(nextView);
    window.location.hash = nextView === "dashboard" ? "" : nextView;
  };

  const selectRecordingAtTime = (time: Date) => {
    const recording = recordings.find((item) => {
      const start = recordingStart(item).getTime();
      const end = recordingEnd(item).getTime();
      return time.getTime() >= start && time.getTime() <= end;
    });

    setSelectedTime(time);
    if (!recording) {
      return;
    }

    const offset = Math.max(0, (time.getTime() - recordingStart(recording).getTime()) / 1000);
    setSelectedRecording(recording);
    setPlaybackOffset(offset);
    if (selectedRecording?.id === recording.id && playbackVideoRef.current) {
      playbackVideoRef.current.currentTime = offset;
      playbackVideoRef.current.play().catch(() => {});
    }
  };

  const loadRecording = (recording: Recording) => {
    setSelectedRecording(recording);
    setSelectedTime(recordingStart(recording));
    setPlaybackOffset(0);
  };

  return (
    <div className="min-h-screen bg-gray-950 text-white font-sans selection:bg-blue-500/30">
      {/* Header */}
      <header className="sticky top-0 z-50 backdrop-blur-md bg-gray-900/70 border-b border-gray-800">
        <div className="max-w-7xl mx-auto px-6 h-16 flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="w-8 h-8 rounded-lg bg-gradient-to-tr from-blue-600 to-cyan-400 flex items-center justify-center shadow-lg shadow-blue-500/20">
              <svg className="w-5 h-5 text-white" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M15 10l4.553-2.276A1 1 0 0121 8.618v6.764a1 1 0 01-1.447.894L15 14M5 18h8a2 2 0 002-2V8a2 2 0 00-2-2H5a2 2 0 00-2 2v8a2 2 0 002 2z" />
              </svg>
            </div>
            <h1 className="text-xl font-bold tracking-tight text-transparent bg-clip-text bg-gradient-to-r from-gray-100 to-gray-400">OpenNVR</h1>
          </div>
          <nav className="flex gap-6 text-sm font-medium text-gray-400">
            {navItems.map((item) => (
              <button
                key={item.id}
                className={view === item.id ? "text-white drop-shadow-sm" : "hover:text-gray-200 transition-colors"}
                onClick={() => changeView(item.id)}
              >
                {item.label}
              </button>
            ))}
          </nav>
        </div>
      </header>

      {/* Main Content */}
      <main className="max-w-7xl mx-auto px-6 py-8">
        {view === "dashboard" ? (
          <>
            <div className="flex items-center justify-between mb-8">
              <div>
                <h2 className="text-3xl font-semibold tracking-tight">Live Cameras</h2>
                <p className="text-gray-400 mt-1">Monitor all streams in real time.</p>
              </div>
              <button
                onClick={handleOpenAddModal}
                className="px-4 py-2 rounded-full bg-blue-600 hover:bg-blue-500 text-sm font-medium transition-all shadow-lg shadow-blue-500/25 active:scale-95"
              >
                + Add Camera
              </button>
            </div>

            {/* Grid */}
            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
              {loading ? (
                <div className="col-span-full h-64 flex items-center justify-center">
                  <div className="w-8 h-8 rounded-full border-2 border-blue-500 border-t-transparent animate-spin"></div>
                </div>
              ) : cameras.length === 0 ? (
                <div className="col-span-full h-64 flex flex-col items-center justify-center rounded-2xl border border-gray-800 border-dashed bg-gray-900/30">
                  <p className="text-gray-400 text-lg">No cameras connected.</p>
                  <p className="text-gray-500 text-sm mt-1">Click Add Camera to set up your first stream.</p>
                </div>
              ) : (
                cameras.map((cam) => {
                  const statusLabel = cam.enabled
                    ? cam.recording_enabled
                      ? "Recording"
                      : "Online"
                    : "Disabled";
                  const statusColor = cam.enabled ? "bg-amber-400" : "bg-gray-500";

                  return (
                  <div key={cam.id} className="group relative rounded-2xl overflow-hidden bg-gray-900 border border-gray-800 shadow-xl transition-all hover:border-gray-700 hover:shadow-2xl hover:-translate-y-1">
                    <div className="relative">
                      <LiveVideo camera={cam} />
                      {/* Status Indicator */}
                      <div className="absolute top-3 right-3 flex items-center gap-2 px-2.5 py-1 rounded-full bg-black/60 backdrop-blur-md border border-white/10 z-20">
                        <div className={`w-2 h-2 rounded-full ${statusColor}`}></div>
                        <span className="text-xs font-semibold text-gray-200 uppercase tracking-wider">{statusLabel}</span>
                      </div>
                    </div>

                    {/* Card Body */}
                    <div className="p-5 flex items-start justify-between">
                      <div>
                        <h3 className="font-semibold text-gray-100 text-lg">{cam.name}</h3>
                        <p className="text-sm text-gray-500 font-mono mt-1 max-w-[200px] truncate" title={cam.rtsp_main_url}>{cam.rtsp_main_url}</p>
                      </div>
                      <div className="relative">
                        <button
                          onClick={(e) => {
                            e.stopPropagation();
                            setActiveMenuCameraId((current) => current === cam.id ? null : cam.id);
                          }}
                          className="w-8 h-8 rounded-full bg-gray-800 hover:bg-gray-700 flex items-center justify-center transition-colors text-gray-400 hover:text-white"
                        >
                          <svg className="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                            <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M12 5v.01M12 12v.01M12 19v.01M12 6a1 1 0 110-2 1 1 0 010 2zm0 7a1 1 0 110-2 1 1 0 010 2zm0 7a1 1 0 110-2 1 1 0 010 2z" />
                          </svg>
                        </button>
                        
                        {activeMenuCameraId === cam.id && (
                          <div className="absolute right-0 mt-2 w-32 rounded-lg bg-gray-800 border border-gray-750 shadow-xl z-30 overflow-hidden" onClick={(e) => e.stopPropagation()}>
                            <button
                              type="button"
                              onClick={() => {
                                handleOpenEditModal(cam);
                                setActiveMenuCameraId(null);
                              }}
                              className="w-full px-4 py-2 text-left text-sm text-gray-200 hover:bg-gray-700 transition-colors"
                            >
                              Edit Camera
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                setDeletingCamera(cam);
                                setActiveMenuCameraId(null);
                              }}
                              className="w-full px-4 py-2 text-left text-sm text-red-400 hover:bg-red-950/30 transition-colors border-t border-gray-700"
                            >
                              Delete
                            </button>
                          </div>
                        )}
                      </div>
                    </div>
                    
                    {/* Overlay gradient on hover */}
                    <div className="absolute inset-0 pointer-events-none border-2 border-transparent group-hover:border-blue-500/30 rounded-2xl transition-colors duration-300"></div>
                  </div>
                  );
                })
              )}
            </div>
          </>
        ) : view === "recordings" ? (
          <>
            <div className="flex items-center justify-between mb-8">
              <div>
                <h2 className="text-3xl font-semibold tracking-tight">Recordings</h2>
                <p className="text-gray-400 mt-1">Review recorded video by camera and time.</p>
              </div>
              <div className="flex items-center gap-3">
                <input
                  className="rounded-lg border border-gray-700 bg-gray-900 px-3 py-2 text-sm text-gray-100 outline-none"
                  type="date"
                  value={selectedDate}
                  onChange={(event) => setSelectedDate(event.target.value)}
                />
                <select
                  className="rounded-lg border border-gray-700 bg-gray-900 px-3 py-2 text-sm text-gray-100 outline-none"
                  value={selectedCameraId ?? ""}
                  onChange={(event) => setSelectedCameraId(event.target.value)}
                >
                  {cameras.map((camera) => (
                    <option key={camera.id} value={camera.id}>{camera.name}</option>
                  ))}
                </select>
              </div>
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-[minmax(0,1fr)_360px] gap-6">
              <div className="space-y-4">
                <section className="overflow-hidden rounded-2xl border border-gray-800 bg-black">
                  {selectedRecording ? (
                    <video
                      ref={playbackVideoRef}
                      key={selectedRecording.id}
                      className="aspect-video w-full bg-black object-contain"
                      src={recordingUrl(selectedRecording)}
                      controls
                      autoPlay
                      muted
                      playsInline
                      onLoadedMetadata={() => {
                        if (playbackVideoRef.current) {
                          playbackVideoRef.current.currentTime = playbackOffset;
                        }
                      }}
                    />
                  ) : (
                    <div className="aspect-video flex items-center justify-center text-gray-500">
                      {recordingsLoading ? "Loading recordings..." : "No recordings found for this time range."}
                    </div>
                  )}
                </section>

                <TimelineBar
                  recordings={recordings}
                  selectedDate={selectedDate}
                  selectedRecording={selectedRecording}
                  selectedTime={selectedTime}
                  onSelectTime={selectRecordingAtTime}
                />
              </div>

              <aside className="max-h-[520px] overflow-auto rounded-2xl border border-gray-800 bg-gray-900">
                <div className="sticky top-0 border-b border-gray-800 bg-gray-900 px-4 py-3 text-sm font-semibold text-gray-200">
                  Segments {recordingsLoading ? "" : `(${recordings.length})`}
                </div>
                {[...recordings].reverse().map((recording) => (
                  <button
                    key={recording.id}
                    className={`block w-full border-b border-gray-800 px-4 py-3 text-left hover:bg-gray-800 ${selectedRecording?.id === recording.id ? "bg-gray-800" : ""}`}
                    onClick={() => loadRecording(recording)}
                  >
                    <div className="text-sm font-medium text-gray-100">
                      {formatTime(recordingStart(recording))} - {formatTime(recordingEnd(recording))}
                    </div>
                    <div className="mt-1 flex gap-2 text-xs text-gray-500">
                      <span>{recording.codec.toUpperCase()}</span>
                      <span>{recording.container.toUpperCase()}</span>
                      <span>{formatDuration(recording.duration_ms)}</span>
                    </div>
                  </button>
                ))}
                {!recordingsLoading && recordings.length === 0 ? (
                  <div className="px-4 py-8 text-sm text-gray-500">
                    No recordings found for this day.
                  </div>
                ) : null}
              </aside>
            </div>
          </>
        ) : (
          <div className="flex h-64 items-center justify-center rounded-2xl border border-gray-800 border-dashed bg-gray-900/30 text-gray-500">
            This section is not wired yet.
          </div>
        )}
      </main>

      {/* Add Camera Modal */}
      {isAddModalOpen && (
        <div className="fixed inset-0 bg-black/60 backdrop-blur-sm z-50 flex items-center justify-center p-4" onClick={() => setIsAddModalOpen(false)}>
          <div className="bg-gray-900 border border-gray-800 rounded-2xl p-6 w-full max-w-md shadow-2xl relative animate-in fade-in zoom-in-95 duration-200" onClick={(e) => e.stopPropagation()}>
            <h3 className="text-xl font-bold tracking-tight text-white mb-4">Add New Camera</h3>
            <form onSubmit={handleAddCamera}>
              <div className="space-y-4">
                <div>
                  <label className="block text-xs font-semibold text-gray-400 uppercase tracking-wider mb-2">Camera Name</label>
                  <input
                    type="text"
                    required
                    value={formName}
                    onChange={(e) => setFormName(e.target.value)}
                    placeholder="e.g. Office Entrance"
                    className="w-full px-3 py-2 bg-gray-950 border border-gray-800 rounded-lg text-sm text-gray-200 focus:border-blue-500 focus:outline-none transition-colors"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-gray-400 uppercase tracking-wider mb-2">RTSP URL</label>
                  <input
                    type="text"
                    required
                    value={formRtspUrl}
                    onChange={(e) => {
                      setFormRtspUrl(e.target.value);
                      if (formError) {
                        setFormError(null);
                      }
                    }}
                    placeholder="rtsp://username:password@ip_address:port/path"
                    className="w-full px-3 py-2 bg-gray-950 border border-gray-800 rounded-lg text-sm text-gray-200 focus:border-blue-500 focus:outline-none transition-colors"
                  />
                </div>
                {formError && (
                  <p className="text-xs text-red-400 mt-1">{formError}</p>
                )}
              </div>
              <div className="mt-6 flex justify-end gap-3">
                <button
                  type="button"
                  disabled={formSubmitting}
                  onClick={() => setIsAddModalOpen(false)}
                  className="px-4 py-2 text-sm text-gray-400 hover:text-gray-200 font-medium transition-colors"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={formSubmitting}
                  className="px-5 py-2 text-sm bg-blue-600 hover:bg-blue-500 text-white font-medium rounded-full transition-all shadow-lg shadow-blue-500/20 active:scale-95 disabled:opacity-50"
                >
                  {formSubmitting ? "Adding..." : "Add Camera"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Edit Camera Modal */}
      {editingCamera && (
        <div className="fixed inset-0 bg-black/60 backdrop-blur-sm z-50 flex items-center justify-center p-4" onClick={() => setEditingCamera(null)}>
          <div className="bg-gray-900 border border-gray-800 rounded-2xl p-6 w-full max-w-md shadow-2xl relative animate-in fade-in zoom-in-95 duration-200" onClick={(e) => e.stopPropagation()}>
            <h3 className="text-xl font-bold tracking-tight text-white mb-4">Edit Camera</h3>
            <form onSubmit={handleEditCamera}>
              <div className="space-y-4">
                <div>
                  <label className="block text-xs font-semibold text-gray-400 uppercase tracking-wider mb-2">Camera Name</label>
                  <input
                    type="text"
                    required
                    value={formName}
                    onChange={(e) => setFormName(e.target.value)}
                    placeholder="e.g. Office Entrance"
                    className="w-full px-3 py-2 bg-gray-950 border border-gray-800 rounded-lg text-sm text-gray-200 focus:border-blue-500 focus:outline-none transition-colors"
                  />
                </div>
                <div>
                  <label className="block text-xs font-semibold text-gray-400 uppercase tracking-wider mb-2">RTSP URL</label>
                  <input
                    type="text"
                    required
                    value={formRtspUrl}
                    onChange={(e) => {
                      setFormRtspUrl(e.target.value);
                      if (formError) {
                        setFormError(null);
                      }
                    }}
                    placeholder="rtsp://username:password@ip_address:port/path"
                    className="w-full px-3 py-2 bg-gray-950 border border-gray-800 rounded-lg text-sm text-gray-200 focus:border-blue-500 focus:outline-none transition-colors"
                  />
                </div>
                <div className="flex items-center justify-between py-2">
                  <span className="text-sm font-medium text-gray-300">Camera Enabled</span>
                  <button
                    type="button"
                    onClick={() => setFormEnabled(!formEnabled)}
                    className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none ${formEnabled ? "bg-blue-600" : "bg-gray-700"}`}
                  >
                    <span className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${formEnabled ? "translate-x-6" : "translate-x-1"}`} />
                  </button>
                </div>
                {formError && (
                  <p className="text-xs text-red-400 mt-1">{formError}</p>
                )}
              </div>
              <div className="mt-6 flex justify-end gap-3">
                <button
                  type="button"
                  disabled={formSubmitting}
                  onClick={() => setEditingCamera(null)}
                  className="px-4 py-2 text-sm text-gray-400 hover:text-gray-200 font-medium transition-colors"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={formSubmitting}
                  className="px-5 py-2 text-sm bg-blue-600 hover:bg-blue-500 text-white font-medium rounded-full transition-all shadow-lg shadow-blue-500/20 active:scale-95 disabled:opacity-50"
                >
                  {formSubmitting ? "Saving..." : "Save Changes"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Delete Camera Confirmation Modal */}
      {deletingCamera && (
        <div className="fixed inset-0 bg-black/60 backdrop-blur-sm z-50 flex items-center justify-center p-4" onClick={() => setDeletingCamera(null)}>
          <div className="bg-gray-900 border border-gray-800 rounded-2xl p-6 w-full max-w-md shadow-2xl relative animate-in fade-in zoom-in-95 duration-200" onClick={(e) => e.stopPropagation()}>
            <h3 className="text-xl font-bold tracking-tight text-white mb-2">Delete Camera</h3>
            <p className="text-sm text-gray-400 mb-6">
              Are you sure you want to delete <span className="font-semibold text-gray-200">"{deletingCamera.name}"</span>? This action cannot be undone.
            </p>
            <div className="flex justify-end gap-3">
              <button
                type="button"
                disabled={formSubmitting}
                onClick={() => setDeletingCamera(null)}
                className="px-4 py-2 text-sm text-gray-400 hover:text-gray-200 font-medium transition-colors"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={formSubmitting}
                onClick={handleDeleteCamera}
                className="px-5 py-2 text-sm bg-red-600 hover:bg-red-500 text-white font-medium rounded-full transition-all shadow-lg shadow-red-500/20 active:scale-95 disabled:opacity-50"
              >
                {formSubmitting ? "Deleting..." : "Delete"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

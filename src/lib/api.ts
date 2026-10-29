import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type CaptureState = "recording" | "paused_by_user" | "paused_by_exclusion" | "stopped";

export interface StatusEvent {
  run_id: number;
  state: CaptureState;
  app: string;
  title: string;
  frames: number;
  events: number;
  excluded_by: string | null;
  elapsed_active_ms: number;
  started_at: number;
  window_tracking: boolean;
}

export interface RecordingInfo {
  run_id: number;
  task_id: number;
  task_name: string;
  status: StatusEvent;
}

export interface RunSummary {
  run_id: number;
  task_id: number;
  task_name: string;
  active_ms: number;
  paused_ms: number;
  frames: number;
  events: number;
}

export interface Task {
  id: number;
  name: string;
  created_at: number;
  notes: string;
}

export interface DurationStats {
  count: number;
  median_ms: number;
  min_ms: number;
  max_ms: number;
  p25_ms: number | null;
  p75_ms: number | null;
}

export interface TaskSummary {
  task: Task;
  runs: number;
  last_run_at: number | null;
  stats: DurationStats | null;
  summary: string;
}

export interface Run {
  id: number;
  task_id: number;
  started_at: number;
  ended_at: number | null;
  paused_ms: number;
  status: "recording" | "review" | "final";
  notes: string;
}

export interface Exclusion {
  id: number;
  scope: string;
  kind: "app" | "title_regex";
  pattern: string;
  mode: "pause" | "blur";
}

export interface Frame {
  id: number;
  run_id: number;
  ts: number;
  path: string;
  phash: string;
  app: string;
  window_title: string;
  w: number;
  h: number;
  trigger: "click" | "window" | "heartbeat";
  ocr_text: string | null;
  redacted: boolean;
  deleted: boolean;
}

export interface FrameView extends Frame {
  abs_path: string;
}

export interface Pause {
  id: number;
  run_id: number;
  started_at: number;
  ended_at: number | null;
  reason: string;
}

export interface Gap {
  start: number;
  end: number;
}

export interface RunDetail {
  run: Run;
  task: Task;
  frames: FrameView[];
  apps: { app: string; frames: number }[];
  pauses: Pause[];
  idle_gaps: Gap[];
  events: number;
  active_ms: number;
}

export interface Step {
  id: number;
  run_id: number;
  idx: number;
  started_at: number;
  ended_at: number;
  app: string;
  title: string;
  description: string;
  frame_id: number | null;
  confidence: number | null;
  user_edited: boolean;
}

export interface OllamaStatus {
  reachable: boolean;
  models: string[];
  selected: string | null;
  error: string | null;
}

export interface OcrStatus {
  ready: boolean;
  dir: string;
}

export interface Progress {
  run_id: number;
  phase: "ocr" | "describe" | "summary" | "done";
  done: number;
  total: number;
  message: string;
}

export interface ExportResult {
  dir: string;
  guide_path: string;
  playbook_path: string;
  images: number;
}

export interface PermissionsStatus {
  platform: string;
  screen_recording: boolean;
  accessibility: boolean;
  input_monitoring: boolean;
  events_seen: number;
}

export interface StorageUsage {
  bytes: number;
  runs: number;
  dir: string;
}

export interface Settings {
  capture_typed_text: boolean;
  data_dir: string;
  platform: string;
  input: { started: boolean; events_seen: number; error: string | null };
}

export const api = {
  startRecording: (taskName: string) => invoke<RecordingInfo>("start_recording", { taskName }),
  pauseRecording: () => invoke<void>("pause_recording"),
  resumeRecording: () => invoke<void>("resume_recording"),
  stopRecording: () => invoke<RunSummary>("stop_recording"),
  recordingStatus: () => invoke<RecordingInfo | null>("recording_status"),
  listTasks: () => invoke<TaskSummary[]>("list_tasks"),
  listRuns: (taskId: number) => invoke<Run[]>("list_runs", { taskId }),
  finalizeRun: (runId: number) => invoke<void>("finalize_run", { runId }),
  deleteRun: (runId: number) => invoke<void>("delete_run", { runId }),
  runDetail: (runId: number) => invoke<RunDetail>("run_detail", { runId }),
  purgeApp: (runId: number, app: string) => invoke<RunDetail>("purge_app", { runId, app }),
  deleteFrame: (runId: number, frameId: number) =>
    invoke<RunDetail>("delete_frame", { runId, frameId }),
  markPause: (runId: number, start: number, end: number) =>
    invoke<RunDetail>("mark_pause", { runId, start, end }),
  removePause: (runId: number, pauseId: number) =>
    invoke<RunDetail>("remove_pause", { runId, pauseId }),
  ollamaStatus: () => invoke<OllamaStatus>("ollama_status"),
  ocrStatus: () => invoke<OcrStatus>("ocr_status"),
  downloadOcrModels: () => invoke<OcrStatus>("download_ocr_models"),
  analyzeRun: (runId: number) => invoke<Step[]>("analyze_run", { runId }),
  listSteps: (runId: number) => invoke<Step[]>("list_steps", { runId }),
  updateStep: (runId: number, stepId: number, title: string, description: string) =>
    invoke<Step[]>("update_step", { runId, stepId, title, description }),
  exportRun: (runId: number, dest: string, includeTyped: boolean) =>
    invoke<ExportResult>("export_run", { runId, dest, includeTyped }),
  blurFrameRegion: (runId: number, frameId: number, x: number, y: number, w: number, h: number) =>
    invoke<RunDetail>("blur_frame_region", { runId, frameId, x, y, w, h }),
  permissionsStatus: () => invoke<PermissionsStatus>("permissions_status"),
  requestPermission: (kind: "screen_recording" | "accessibility" | "input_monitoring") =>
    invoke<void>("request_permission", { kind }),
  storageUsage: () => invoke<StorageUsage>("storage_usage"),
  listExclusions: () => invoke<Exclusion[]>("list_exclusions"),
  addExclusion: (kind: Exclusion["kind"], pattern: string) =>
    invoke<Exclusion>("add_exclusion", { kind, pattern }),
  removeExclusion: (id: number) => invoke<void>("remove_exclusion", { id }),
  getSettings: () => invoke<Settings>("get_settings"),
  setSetting: (key: string, value: string) => invoke<void>("set_setting", { key, value }),
};

export function onStatus(cb: (s: StatusEvent) => void): Promise<UnlistenFn> {
  return listen<StatusEvent>("capture-status", (e) => cb(e.payload));
}

export function onProgress(cb: (p: Progress) => void): Promise<UnlistenFn> {
  return listen<Progress>("analyze-progress", (e) => cb(e.payload));
}

/** Fired when a recording was stopped from outside the window (shortcut or tray). */
export function onRecordingFinished(cb: (s: RunSummary) => void): Promise<UnlistenFn> {
  return listen<RunSummary>("recording-finished", (e) => cb(e.payload));
}

export function bytes(n: number): string {
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(0)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(1)} GB`;
}

/** mm:ss or h:mm:ss for a live clock. */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = h > 0 ? String(m).padStart(2, "0") : String(m);
  return (h > 0 ? `${h}:` : "") + `${mm}:${String(sec).padStart(2, "0")}`;
}

/** Wording for durations in summaries: "14 min", "1 h 05 min", "40 s". */
export function humanize(ms: number): string {
  const s = Math.round(Math.max(0, ms) / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 0) return `${h} h ${String(m).padStart(2, "0")} min`;
  if (m > 0) return `${m} min`;
  return `${s % 60} s`;
}

export function when(ts: number): string {
  return new Date(ts).toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

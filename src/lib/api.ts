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

export interface AppSuggestions {
  running: string[];
  recent: string[];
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
  trigger: "click" | "window" | "heartbeat" | "clip";
  ocr_text: string | null;
  redacted: boolean;
  deleted: boolean;
}

export interface FrameMask {
  id: number;
  frame_id: number;
  x: number;
  y: number;
  w: number;
  h: number;
  /** What was found there: "email address". */
  what: string;
  active: boolean;
}

export interface FrameView extends Frame {
  abs_path: string;
  masks: FrameMask[];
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
  apps: { app: string; frames: number; events: number }[];
  /** Window titles that will appear in the guide. */
  titles: { title: string; app: string; count: number }[];
  pauses: Pause[];
  idle_gaps: Gap[];
  events: number;
  active_ms: number;
  /** "usually takes 14 min (9 to 22), 5 runs" over counted runs, when there are any. */
  usually: string | null;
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
  /** Looks unrelated to the task; left out of the guide unless kept. */
  detour: boolean;
  /** The person's choice: true in the guide, false left out, null follows `detour`. */
  keep: boolean | null;
  /** A crop and boxes or arrows drawn on the step's screenshot, in its pixels. */
  markup: Markup | null;
}

export interface Shape {
  kind: "box" | "arrow";
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface Markup {
  crop: { x: number; y: number; w: number; h: number } | null;
  shapes: Shape[];
}

/** Whether a step goes into the guide. */
export function included(s: Step): boolean {
  return s.keep ?? !s.detour;
}

export interface Note {
  id: number;
  run_id: number;
  created_at: number;
  start_ts: number;
  end_ts: number;
  text: string;
  source: "typed" | "voice";
}

/** Notes about a step's time span. */
export function notesFor(notes: Note[], s: Step): Note[] {
  return notes.filter((n) => n.start_ts <= s.ended_at && n.end_ts >= s.started_at);
}

export interface VoiceStatus {
  engine: "apple" | "whisper";
  engines: ("apple" | "whisper")[];
  whisper_ready: boolean;
  recording: boolean;
}

export interface CatalogEntry {
  name: string;
  size_bytes: number;
  note: string;
  installed: boolean;
}

export interface OllamaStatus {
  reachable: boolean;
  models: string[];
  /** The model guides are written with: an Ollama model's name, or APPLE_MODEL. */
  selected: string | null;
  error: string | null;
  catalog: CatalogEntry[];
  /** Apple's on-device model on this Mac. */
  apple: "available" | "not_eligible" | "not_enabled" | "not_ready" | "unsupported";
  apple_note: string | null;
  memory_gb: number | null;
  /** The model suggested for this computer, and why. */
  recommended: { model: string; reason: string };
}

/** The setting value for Apple's on-device model. */
export const APPLE_MODEL = "apple-on-device";

/** A model as people read it: Apple's by name, Ollama's by its tag. */
export const modelLabel = (name: string) => (name === APPLE_MODEL ? "Apple's on-device model" : name);

export interface PullStatus {
  model: string;
  status: string;
  completed: number | null;
  total: number | null;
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
  html_path: string;
  pdf_path: string;
  docx_path: string;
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

export interface Volume {
  name: string;
  path: string;
  free_bytes: number;
  total_bytes: number;
}

export interface StorageLocation {
  dir: string;
  default_dir: string;
  is_default: boolean;
  free_bytes: number | null;
  total_bytes: number | null;
  unavailable: string | null;
  env_override: boolean;
  volumes: Volume[];
}

export interface ReportInfo {
  support_email: string;
  /** System details exactly as they will be sent, one per line. */
  details: string;
  log_tail: string;
  log_path: string;
  crashed_last_time: boolean;
}

export interface SentReport {
  report_path: string;
  email: string;
}

export interface StorageUsage {
  bytes: number;
  runs: number;
  dir: string;
}

export interface Settings {
  capture_typed_text: boolean;
  screenshot_area: "window" | "screen";
  offline: boolean;
  desktop: { wayland: boolean; window_tracking: boolean; name: string; password_fields: boolean };
  data_dir: string;
  platform: string;
  input: { started: boolean; method: string; events_seen: number; error: string | null };
  /** A folder the team shares; its exported guides show in the Library. */
  shared_library: string | null;
  /** Make the video overview with every export. */
  video_overview: boolean;
  /** Its length. */
  video_length: VideoLength;
}

/** Short: the steps always done, about 45 s at most. Standard: about a minute, at most 90 s. Full: every step. */
export type VideoLength = "short" | "standard" | "full";

export interface VideoEstimate {
  secs: number;
  shown: number;
  steps: number;
  left_out: number;
}

/** A brand: colours, fonts, logo and words for exports. Unset parts stay as Handoff's. */
export interface Brand {
  name: string;
  accent: string | null;
  text: string | null;
  muted: string | null;
  marker: string | null;
  /** A bundled font's id, or the path of an imported font file. */
  heading_font: string | null;
  body_font: string | null;
  logo: string | null;
  organisation: string | null;
  footer: string | null;
}

export interface BrandPreset {
  id: number;
  name: string;
  brand: Brand;
  warnings: string[];
  heading_family: string | null;
  body_family: string | null;
}

export interface Brands {
  presets: BrandPreset[];
  /** Brand files in the shared library folder. */
  shared: { path: string; name: string; imported: boolean }[];
  default_id: number | null;
  fonts: { id: string; family: string }[];
}

/** One step's caption in the video overview. */
export interface CaptionRow {
  title: string;
  caption: string;
}

export interface Overview {
  path: string;
  captions: CaptionRow[];
  /** The model that wrote the captions; null when they are step titles or were edited. */
  model: string | null;
  /** How many captions the model wrote; the others are step titles. */
  from_model: number;
  length: VideoLength;
  secs: number;
}

export interface VideoProgress {
  dir: string;
  phase: "captions" | "video";
  step: number;
  steps: number;
}

export interface SharedGuide {
  title: string;
  kind: "guide" | "procedure" | "pack";
  dir: string;
  modified: number;
  count: number;
}

export type ProcKind = "core" | "conditional" | "alternative";

export interface ProcStep {
  kind: ProcKind;
  group: number | null;
  app: string;
  title: string;
  description: string;
  condition: string | null;
  runs: number[];
  members: number[];
  median_ms: number;
  frame: [number, number] | null;
  notes: string[];
}

export interface ProcedureView {
  procedure: {
    task_id: number;
    built_at: number;
    runs: number[];
    excluded: number[];
    steps: ProcStep[];
    written: boolean;
  } | null;
  runs_ready: number;
  runs_unwritten: number;
  run_dates: Record<string, string>;
  thumbs: Record<string, string>;
  stale: boolean;
  usually: string | null;
  /** Each run step in the procedure, by id. */
  members: Record<string, { run_id: number; title: string }>;
  fixes: { id: number; label: string; fix: ProcFix }[];
  /** Earlier versions, newest first: "30 Sep, 3 recordings". */
  versions: { id: number; label: string }[];
}

export interface ProcChange {
  kind: "added" | "removed" | "now_sometimes" | "now_always" | "now_one_of_several";
  title: string;
  how_often: string | null;
}

/** A correction of the procedure, by run step ids. */
export type ProcFix =
  | { kind: "merge"; a: number; b: number }
  | { kind: "move"; step: number; to: number | null }
  | { kind: "exclude_run"; run: number };

export interface SearchResult {
  task_id: number;
  task_name: string;
  run_id: number | null;
  date: string | null;
  kind: "task" | "step" | "note" | "screen" | "shared";
  step: number | null;
  snippet: string;
  /** For a guide in the shared library: its folder. */
  path: string | null;
}

export interface FollowStep {
  title: string;
  detail: string;
  app: string;
  window_title: string;
  image: string | null;
  notes: string[];
  scrolls: string[];
  targets: string[];
}

export interface FollowPage {
  kind: "core" | "conditional" | "alternatives";
  condition: string | null;
  how_often: string | null;
  choices: FollowStep[];
}

export interface Guide {
  title: string;
  dir: string;
  prerequisites: string[];
  pages: FollowPage[];
  /** For a handover pack: its guides, to pick one. */
  pack: { name: string; dir: string }[];
  /** The brand it was exported in: the Follow window shows its logo and accent. */
  brand: { accent: string | null; logo: string | null; organisation: string | null };
}

export interface GuideCheck {
  guide_title: string;
  guide_dir: string;
  findings: { kind: "not_found" | "added" | "slow"; step: number | null; title: string; detail: string }[];
  guide_missing: boolean;
}

export interface FollowView {
  guide: Guide;
  page: number;
  watching: boolean;
}

export interface PackResult {
  dir: string;
  index_path: string;
  pdf_path: string;
  tasks: number;
}

export interface ProcQuestion {
  key: string;
  text: string;
  run_id: number;
  step_id: number;
}

export const api = {
  getProcedure: (taskId: number) => invoke<ProcedureView>("get_procedure", { taskId }),
  buildProcedure: (taskId: number) => invoke<ProcedureView>("build_procedure", { taskId }),
  correctProcedure: (taskId: number, fix: ProcFix) => invoke<ProcedureView>("correct_procedure", { taskId, fix }),
  undoCorrection: (taskId: number, id: number) => invoke<ProcedureView>("undo_correction", { taskId, id }),
  procedureChanges: (taskId: number, versionId: number) =>
    invoke<ProcChange[]>("procedure_changes", { taskId, versionId }),
  procedureQuestions: (taskId: number) => invoke<ProcQuestion[]>("procedure_questions", { taskId }),
  answerQuestion: (runId: number, stepId: number, text: string, source: "typed" | "voice") =>
    invoke<unknown>("answer_question", { runId, stepId, text, source }),
  skipQuestion: (taskId: number, key: string) => invoke<void>("skip_question", { taskId, key }),
  exportProcedure: (taskId: number, dest: string, brand: number | null = null) =>
    invoke<ExportResult>("export_procedure", { taskId, dest, brand }),
  search: (query: string) => invoke<SearchResult[]>("search", { query }),
  sharedGuides: () => invoke<SharedGuide[]>("shared_guides"),
  followGuide: (path: string) => invoke<void>("follow_guide", { path }),
  following: () => invoke<FollowView | null>("following"),
  followPage: (page: number, handBack: boolean) => invoke<void>("follow_page", { page, handBack }),
  followWatch: (on: boolean) => invoke<void>("follow_watch", { on }),
  followClose: () => invoke<void>("follow_close"),
  followRecord: () => invoke<void>("follow_record"),
  followStop: () => invoke<void>("follow_stop"),
  guideCheck: (runId: number) => invoke<GuideCheck | null>("guide_check", { runId }),
  saveGuideCheck: (runId: number, dest: string) => invoke<string>("save_guide_check", { runId, dest }),
  exportPack: (taskIds: number[], dest: string, title: string, brand: number | null = null) =>
    invoke<PackResult>("export_pack", { taskIds, dest, title, brand }),
  /** Read the mouse and keyboard for 20 s without recording, so the hook can be checked. */
  checkInput: () => invoke<void>("check_input"),
  testScreenshot: () =>
    invoke<{ ok: boolean; ms: number; width: number; height: number; error: string | null }>("test_screenshot"),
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
  clearTitle: (runId: number, title: string) => invoke<RunDetail>("clear_title", { runId, title }),
  deleteFrame: (runId: number, frameId: number) =>
    invoke<RunDetail>("delete_frame", { runId, frameId }),
  markPause: (runId: number, start: number, end: number) =>
    invoke<RunDetail>("mark_pause", { runId, start, end }),
  removePause: (runId: number, pauseId: number) =>
    invoke<RunDetail>("remove_pause", { runId, pauseId }),
  ollamaStatus: () => invoke<OllamaStatus>("ollama_status"),
  pullModel: (model: string) => invoke<OllamaStatus>("pull_model", { model }),
  ocrStatus: () => invoke<OcrStatus>("ocr_status"),
  downloadOcrModels: () => invoke<OcrStatus>("download_ocr_models"),
  analyzeRun: (runId: number) => invoke<Step[]>("analyze_run", { runId }),
  listSteps: (runId: number) => invoke<Step[]>("list_steps", { runId }),
  updateStep: (runId: number, stepId: number, title: string, description: string) =>
    invoke<Step[]>("update_step", { runId, stepId, title, description }),
  setStepKeep: (runId: number, stepId: number, keep: boolean | null) =>
    invoke<Step[]>("set_step_keep", { runId, stepId, keep }),
  swapSteps: (runId: number, a: number, b: number) => invoke<Step[]>("swap_steps", { runId, a, b }),
  mergeSteps: (runId: number, keep: number, gone: number) => invoke<Step[]>("merge_steps", { runId, keep, gone }),
  splitStep: (runId: number, stepId: number, frameId: number) =>
    invoke<Step[]>("split_step", { runId, stepId, frameId }),
  setStepFrame: (runId: number, stepId: number, frameId: number) =>
    invoke<Step[]>("set_step_frame", { runId, stepId, frameId }),
  setStepMarkup: (runId: number, stepId: number, markup: Markup | null) =>
    invoke<Step[]>("set_step_markup", { runId, stepId, markup }),
  addNoteNow: (text: string, source: "typed" | "voice") => invoke<Note>("add_note_now", { text, source }),
  addNote: (runId: number, startTs: number, endTs: number, text: string, source: "typed" | "voice") =>
    invoke<Note[]>("add_note", { runId, startTs, endTs, text, source }),
  listNotes: (runId: number) => invoke<Note[]>("list_notes", { runId }),
  updateNote: (runId: number, noteId: number, text: string) => invoke<Note[]>("update_note", { runId, noteId, text }),
  deleteNote: (runId: number, noteId: number) => invoke<Note[]>("delete_note", { runId, noteId }),
  voiceStatus: () => invoke<VoiceStatus>("voice_status"),
  startVoice: () => invoke<void>("start_voice"),
  stopVoice: () => invoke<string>("stop_voice"),
  cancelVoice: () => invoke<void>("cancel_voice"),
  downloadWhisperModel: () => invoke<VoiceStatus>("download_whisper_model"),
  exportRun: (runId: number, dest: string, includeTyped: boolean, brand: number | null = null) =>
    invoke<ExportResult>("export_run", { runId, dest, includeTyped, brand }),
  brands: () => invoke<Brands>("brands"),
  saveBrand: (id: number | null, brand: Brand) => invoke<BrandPreset>("save_brand", { id, brand }),
  deleteBrand: (id: number) => invoke<void>("delete_brand", { id }),
  setDefaultBrand: (id: number | null) => invoke<void>("set_default_brand", { id }),
  checkBrandFont: (path: string) => invoke<string>("check_brand_font", { path }),
  brandLogoPreview: (path: string) => invoke<string>("brand_logo_preview", { path }),
  brandSamplePdf: (brand: Brand) => invoke<string>("brand_sample_pdf", { request: { brand } }),
  exportBrandFile: (id: number, dest: string) => invoke<string>("export_brand_file", { id, dest }),
  importBrandFile: (path: string) => invoke<BrandPreset>("import_brand_file", { path }),
  setMaskActive: (runId: number, maskId: number, active: boolean) =>
    invoke<RunDetail>("set_mask_active", { runId, maskId, active }),
  blurFrameRegion: (runId: number, frameId: number, x: number, y: number, w: number, h: number) =>
    invoke<RunDetail>("blur_frame_region", { runId, frameId, x, y, w, h }),
  appSuggestions: () => invoke<AppSuggestions>("app_suggestions"),
  storageLocation: () => invoke<StorageLocation>("storage_location"),
  moveStorage: (dest: string) => invoke<string>("move_storage", { dest }),
  restartApp: () => invoke<void>("restart_app"),
  permissionsStatus: () => invoke<PermissionsStatus>("permissions_status"),
  primeScreenCapture: () => invoke<void>("prime_screen_capture"),
  systemAccent: () => invoke<string | null>("system_accent"),
  problemReportInfo: () => invoke<ReportInfo>("problem_report_info"),
  sendProblemReport: (description: string, details: string, includeLog: boolean) =>
    invoke<SentReport>("send_problem_report", { description, details, includeLog }),
  logUiError: (message: string) => invoke<void>("log_ui_error", { message }),
  dismissCrashNotice: () => invoke<void>("dismiss_crash_notice"),
  requestPermission: (kind: "screen_recording" | "accessibility" | "input_monitoring") =>
    invoke<void>("request_permission", { kind }),
  storageUsage: () => invoke<StorageUsage>("storage_usage"),
  listExclusions: () => invoke<Exclusion[]>("list_exclusions"),
  addExclusion: (kind: Exclusion["kind"], pattern: string) =>
    invoke<Exclusion>("add_exclusion", { kind, pattern }),
  removeExclusion: (id: number) => invoke<void>("remove_exclusion", { id }),
  getSettings: () => invoke<Settings>("get_settings"),
  setSetting: (key: string, value: string) => invoke<void>("set_setting", { key, value }),
  makeOverview: (dir: string, length: VideoLength | null = null) => invoke<Overview>("make_overview", { dir, length }),
  overviewCaptions: (dir: string) => invoke<CaptionRow[]>("overview_captions", { dir }),
  remakeOverview: (dir: string, edited: string[]) => invoke<Overview>("remake_overview", { dir, edited, length: null }),
  overviewEstimate: (dir: string, length: VideoLength) => invoke<VideoEstimate>("overview_estimate", { dir, length }),
  overviewOf: (dir: string) => invoke<string | null>("overview_of", { dir }),
  playOverview: (dir: string) => invoke<void>("play_overview", { dir }),
};

export function onVideoProgress(cb: (p: VideoProgress) => void): Promise<UnlistenFn> {
  return listen<VideoProgress>("video-progress", (e) => cb(e.payload));
}

export function onStatus(cb: (s: StatusEvent) => void): Promise<UnlistenFn> {
  return listen<StatusEvent>("capture-status", (e) => cb(e.payload));
}

export function onProgress(cb: (p: Progress) => void): Promise<UnlistenFn> {
  return listen<Progress>("analyze-progress", (e) => cb(e.payload));
}

export function onWhisperProgress(cb: (p: { done: number; total: number | null }) => void): Promise<UnlistenFn> {
  return listen<{ done: number; total: number | null }>("whisper-download-progress", (e) => cb(e.payload));
}

export function onPullProgress(cb: (p: PullStatus) => void): Promise<UnlistenFn> {
  return listen<PullStatus>("model-pull-progress", (e) => cb(e.payload));
}

/** Fired when the menu bar started a recording. */
export function onRecordingStarted(cb: (r: RecordingInfo) => void): Promise<UnlistenFn> {
  return listen<RecordingInfo>("recording-started", (e) => cb(e.payload));
}

/** A note was saved during the recording, here or in the menu bar's note window. */
export function onNoteAdded(cb: () => void): Promise<UnlistenFn> {
  return listen("note-added", () => cb());
}

/** The menu bar asks the window to show a tab, a run's review, or why it could not start. */
export function onOpenTab(cb: (tab: "record" | "settings") => void): Promise<UnlistenFn> {
  return listen<"record" | "settings">("open-tab", (e) => cb(e.payload));
}

export function onOpenReview(cb: (runId: number) => void): Promise<UnlistenFn> {
  return listen<number>("open-review", (e) => cb(e.payload));
}

export function onTrayError(cb: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>("tray-error", (e) => cb(e.payload));
}

/** Fired when a recording was stopped from outside the window (shortcut or tray). */
export function onRecordingFinished(cb: (s: RunSummary) => void): Promise<UnlistenFn> {
  return listen<RunSummary>("recording-finished", (e) => cb(e.payload));
}

/** Drive sizes the way Finder shows them (decimal GB). */
export function diskSize(n: number): string {
  return n >= 1e12 ? `${(n / 1e12).toFixed(1)} TB` : `${Math.round(n / 1e9)} GB`;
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

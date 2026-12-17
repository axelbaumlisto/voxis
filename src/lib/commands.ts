import { invoke } from "@tauri-apps/api/core";

// =============================================================================
// Types
// =============================================================================

/**
 * Hand-maintained TypeScript view of the Rust `AppConfig` struct.
 *
 * Kept in sync with `src-tauri/src/config/mod.rs::AppConfig`. The
 * auto-generated `src/bindings.ts` has the canonical shape but uses
 * `?: T | undefined` for every field (specta default), which is
 * inconvenient for the settings UI — hand-curated required-fields
 * version stays here.
 *
 * When adding a field in Rust, ALSO add it here. The two are
 * regression-checked indirectly via the e2e settings save test
 * (which round-trips every key).
 */
export interface AppConfig {
  api_key: string;
  model: string;
  language: string;
  hotkey: string;
  hotkey_hold_ms: number;
  min_recording_ms: number;
  silence_timeout_ms: number;
  max_recording_ms: number;
  hotkey_mode: string;
  auto_type: boolean;
  auto_enter: boolean;
  append_trailing_space: boolean;
  translate_to_english: boolean;
  auto_submit_key: "off" | "enter" | "cmd_enter" | "shift_enter";
  audio_feedback: { enabled: boolean; volume: number };
  always_on_microphone: boolean;
  typing_delay: number;
  notifications: boolean;
  backend: string;
  debug: boolean;
  audio_device: string;
  history_enabled: boolean;
  history_days: number;
  retention_period: string;
  retention_limit: number;
  active_provider: string;
  cloud_provider: string;
  api_url_override: string | null;
  local_backend: string;
  text_processing: boolean;
  paste_shortcuts: string;
  first_run_completed: boolean;
  vad: VadConfig;
  overlay: OverlayConfig;
  llm: LlmConfig;
  dictionary: DictionaryConfig;
}

export interface VadConfig {
  enabled: boolean;
  backend: string;
  threshold: number;
  onset_frames: number;
  hangover_frames: number;
  prefill_frames: number;
}

export interface OverlayConfig {
  enabled: boolean;
  position: string;
  size: string;
  margin: number;
  audio_boost: number;
  theme: string;
  backend: string;
}

export interface LlmConfig {
  enabled: boolean;
  provider: string;
  api_url: string;
  api_key: string;
  model: string;
  prompt: string;
}

export interface DictionaryConfig {
  path: string;
  learning_mode: string;
  learning_threshold: number;
}

export interface HistoryEntry {
  id: number;
  timestamp: string;
  text: string;
  language: string | null;
  duration: number | null;
}

export interface DictionaryEntry {
  id: number;
  source: string;
  replacement: string;
}

export interface PendingSuggestion {
  id: number;
  source: string;
  replacement: string;
  count: number;
  first_seen: string;
  last_seen: string;
}

export interface AudioDevice {
  id: string;
  name: string;
  is_default: boolean;
}

export interface LlmModel {
  id: string;
  name: string;
}

export interface LlmProvider {
  id: string;
  name: string;
  api_url: string;
  models: LlmModel[];
  default_model: string;
  builtin: boolean;
}

export interface TranscriptionResult {
  text: string;
  language: string | null;
  duration: number | null;
}

export type CrashDiagnosticsSeverity = "ok" | "warn";
export type CrashEventKind = "panic" | "fatal_signal" | "windows_exception";

export interface CrashReportSummary {
  kind: CrashEventKind;
  summary: string;
  when_label: string;
  wall_ts: number | null;
  monotonic_ms: number | null;
}

export interface CrashDiagnosticsReport {
  severity: CrashDiagnosticsSeverity;
  headline: string;
  details: string[];
  hints: string[];
  settings_notice: string | null;
  last_crash_report: CrashReportSummary | null;
  previous_run_ended_uncleanly: boolean;
  previous_run_last_state: string | null;
  heartbeat_freshness: string | null;
  fatal_handler_install_error: string | null;
}

export interface LocalModelCapabilities {
  translate: boolean;
}

export type LocalModelStatus =
  | { status: "not_installed" }
  | { status: "installed"; path: string; size: number; verified: boolean }
  | { status: "broken"; reason_code: string; reason: string }
  | { status: "downloading"; bytes: number; total: number };

export interface LocalModelInfo {
  id: string;
  name: string;
  size_bytes: number;
  license: string;
  languages: string[];
  capabilities: LocalModelCapabilities;
  status: LocalModelStatus;
  is_active: boolean;
  is_builtin: boolean;
  /** True when the id exists in the merged catalog (builtin or remote). */
  in_catalog?: boolean;
  update_available: boolean;
}

/** Result of `local_catalog_refresh`. */
export interface CatalogRefreshResult {
  models: LocalModelInfo[];
  updates_available: number;
}

/** Payload of the `local-model-progress` Tauri event. */
export interface LocalModelProgress {
  id: string;
  bytes: number;
  total: number;
}

/** Structured error returned by `local_model_*` Tauri commands. */
export interface LocalModelError {
  code: string;
  message: string;
}

/** Result of `local_model_install`: installed model or neutral cancellation. */
export type LocalModelInstallOutcome =
  | { outcome: "installed"; model: LocalModelInfo }
  | { outcome: "cancelled"; id: string };

// =============================================================================
// Config Commands
// =============================================================================

export async function getConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("get_config");
}

export async function saveConfig(config: AppConfig): Promise<void> {
  return invoke("save_config", { config });
}

// =============================================================================
// History Commands
// =============================================================================

export async function getHistory(limit?: number): Promise<HistoryEntry[]> {
  return invoke<HistoryEntry[]>("get_history", { limit });
}

export async function addHistoryEntry(
  text: string,
  language?: string,
  duration?: number
): Promise<void> {
  return invoke("add_history_entry", { text, language, duration });
}

export async function clearHistory(): Promise<void> {
  return invoke("clear_history");
}

export async function deleteHistoryEntry(id: number): Promise<void> {
  return invoke("delete_history_entry", { id });
}

// =============================================================================
// Dictionary Commands
// =============================================================================

export async function getDictionary(): Promise<DictionaryEntry[]> {
  return invoke<DictionaryEntry[]>("get_dictionary");
}

export async function addDictionaryEntry(
  source: string,
  replacement: string
): Promise<void> {
  return invoke("add_dictionary_entry", { source, replacement });
}

export async function deleteDictionaryEntry(id: number): Promise<void> {
  return invoke("delete_dictionary_entry", { id });
}

export async function updateDictionaryEntry(
  id: number,
  source: string,
  replacement: string
): Promise<void> {
  return invoke("update_dictionary_entry", { id, source, replacement });
}

// =============================================================================
// Pending Suggestions Commands
// =============================================================================

export async function getPendingSuggestions(): Promise<PendingSuggestion[]> {
  return invoke<PendingSuggestion[]>("get_pending_suggestions");
}

export async function getPendingCount(): Promise<number> {
  return invoke<number>("get_pending_count");
}

export async function approveSuggestion(id: number): Promise<void> {
  return invoke("approve_suggestion", { id });
}

export async function approveSuggestionBySource(
  source: string,
  replacement: string
): Promise<void> {
  return invoke("approve_suggestion_by_source", { source, replacement });
}

export async function rejectSuggestion(id: number): Promise<void> {
  return invoke("reject_suggestion", { id });
}

export async function rejectSuggestionBySource(
  source: string,
  replacement: string
): Promise<void> {
  return invoke("reject_suggestion_by_source", { source, replacement });
}

export interface ReprocessResult {
  processed: number;
  suggestions_found: number;
  recorded: number;
  promoted: number;
  skipped: number;
}

export async function reprocessHistoryForSuggestions(
  limit?: number
): Promise<ReprocessResult> {
  return invoke<ReprocessResult>("reprocess_history_for_suggestions", { limit });
}

// =============================================================================
// Recording Commands
// =============================================================================

export async function listAudioDevices(): Promise<AudioDevice[]> {
  return invoke<AudioDevice[]>("list_audio_devices");
}

export async function startRecording(deviceId?: string): Promise<void> {
  return invoke("start_recording", { deviceId });
}

export async function stopRecording(): Promise<void> {
  return invoke("stop_recording");
}

export async function getRecordingStatus(): Promise<boolean> {
  return invoke<boolean>("get_recording_status");
}

export async function getAudioLevel(): Promise<number> {
  return invoke<number>("get_audio_level");
}

export async function getSpectrumBins(): Promise<number[]> {
  return invoke<number[]>("get_spectrum_bins");
}

// =============================================================================
// Transcription Commands
// =============================================================================

export async function transcribeAudio(
  apiKey: string,
  model?: string,
  language?: string
): Promise<TranscriptionResult> {
  return invoke<TranscriptionResult>("transcribe_audio", {
    apiKey,
    model,
    language,
  });
}

// =============================================================================
// Output Commands
// =============================================================================

export async function copyToClipboard(text: string): Promise<void> {
  return invoke("copy_to_clipboard", { text });
}

export async function typeText(text: string): Promise<void> {
  return invoke("type_text", { text });
}

// =============================================================================
// Overlay Commands
// =============================================================================

export type OverlayState =
  | "hidden"
  | "idle"
  | "recording"
  | "transcribing"
  | { error: string };

export type OverlayPosition =
  | "bottom_left"
  | "bottom_right"
  | "top_left"
  | "top_right"
  | "center"
  | "top_center"
  | "bottom_center";

export async function showOverlay(state: OverlayState): Promise<void> {
  return invoke("show_overlay", { state });
}

export async function hideOverlay(): Promise<void> {
  return invoke("hide_overlay");
}

export async function updateOverlayPosition(
  position: OverlayPosition,
  margin: number
): Promise<void> {
  return invoke("update_overlay_position", { position, margin });
}

// =============================================================================
// Visualization Theme Commands
// =============================================================================

export interface ThemeInfo {
  id: string;
  name: string;
  description: string;
}

export interface ThemeTestResult {
  valid: boolean;
  warnings: string[];
  errors: string[];
}

export async function getVisualizationThemes(): Promise<ThemeInfo[]> {
  return invoke<ThemeInfo[]>("get_visualization_themes");
}

export async function validateVisualizationTheme(
  themeId: string
): Promise<ThemeTestResult> {
  return invoke<ThemeTestResult>("validate_visualization_theme", { themeId });
}

export async function getThemesDir(): Promise<string> {
  return invoke<string>("get_themes_dir");
}

export async function exportBuiltinTheme(themeId: string): Promise<string> {
  return invoke<string>("export_builtin_theme", { themeId });
}

export async function reloadVisualizationThemes(): Promise<void> {
  return invoke("reload_visualization_themes");
}

export async function previewVisualizationTheme(
  themeId: string,
  reloadFromDisk = false
): Promise<void> {
  return invoke("preview_visualization_theme", { themeId, reloadFromDisk });
}

// =============================================================================
// Debug Commands
// =============================================================================

export interface TranscriptionLog {
  provider: string;
  model: string;
  language: string | null;
  duration_ms: number;
  text: string;
}

export interface LlmLog {
  provider: string;
  model: string;
  prompt: string;
  input_text: string;
  output_text: string;
  duration_ms: number;
}

export interface DebugEntry {
  timestamp: string;
  audio_file: string | null;
  audio_size_bytes: number;
  transcription: TranscriptionLog | null;
  llm: LlmLog | null;
}

export async function getDebugEntries(limit?: number): Promise<DebugEntry[]> {
  return invoke<DebugEntry[]>("get_debug_entries", { limit });
}

export async function clearDebug(): Promise<void> {
  return invoke("clear_debug");
}

export async function getDebugDir(): Promise<string> {
  return invoke<string>("get_debug_dir");
}

/**
 * Export local diagnostics (logs + debug JSONL + a redacted config summary)
 * into a fresh timestamped folder under the config directory. 100% local,
 * on-demand, no network call. Returns the created folder's path.
 */
export async function exportDiagnostics(): Promise<string> {
  return invoke<string>("export_diagnostics");
}

/**
 * Query local crash-diagnostics evidence for a Settings status line. 100% local;
 * returns summarized/redacted crash log and heartbeat evidence only.
 */
export async function getCrashDiagnostics(): Promise<CrashDiagnosticsReport> {
  return invoke<CrashDiagnosticsReport>("get_crash_diagnostics");
}

// =============================================================================
// Update Check Command
// =============================================================================

/**
 * Result of a manual update check against the public GitHub releases API.
 */
export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
}

/**
 * Manual-trigger update check: compares the running app version against the
 * latest published GitHub release. Opt-in only — no automatic polling.
 */
export async function checkForUpdate(): Promise<UpdateCheckResult> {
  return invoke<UpdateCheckResult>("check_for_update");
}

// =============================================================================
// Tray availability
// =============================================================================

/**
 * Whether a tray icon is actually hosted in this run. False on Linux sessions
 * without a StatusNotifier/AppIndicator host, where close/Esc quits instead of
 * hiding. Used to label the footer Escape shortcut truthfully.
 */
export async function isTrayAvailable(): Promise<boolean> {
  return invoke<boolean>("is_tray_available");
}

// =============================================================================
// LLM Provider Commands
// =============================================================================

export async function getLlmProviders(): Promise<LlmProvider[]> {
  return invoke<LlmProvider[]>("get_llm_providers");
}

export async function addLlmProvider(
  provider: Omit<LlmProvider, "builtin">
): Promise<void> {
  return invoke("add_llm_provider", { provider: { ...provider, builtin: false } });
}

export async function removeLlmProvider(id: string): Promise<void> {
  return invoke("remove_llm_provider", { id });
}

export async function updateLlmProvider(provider: LlmProvider): Promise<void> {
  return invoke("update_llm_provider", { provider });
}

// =============================================================================
// Permission Commands
// =============================================================================

export interface PermissionInfo {
  name: string;
  status: "granted" | "denied" | "unknown";
  description: string;
}

export async function checkPermissions(): Promise<PermissionInfo[]> {
  return invoke<PermissionInfo[]>("check_permissions");
}

/** D3: macOS Secure Event Input — while on, the global hotkey cannot reach Voxis. */
export interface SecureInputStatus {
  enabled: boolean;
  holder_pid: number | null;
  holder_name: string | null;
}

export async function checkSecureInput(): Promise<SecureInputStatus> {
  return invoke<SecureInputStatus>("check_secure_input");
}

export async function openPermissionSettings(permission: string): Promise<void> {
  return invoke("open_permission_settings", { permission });
}

export async function requestMicrophonePermission(): Promise<boolean> {
  return invoke<boolean>("request_microphone_permission");
}

export async function requestAccessibilityPermission(): Promise<boolean> {
  return invoke<boolean>("request_accessibility_permission");
}

export async function restartApp(): Promise<void> {
  return invoke("restart_app");
}

export async function bringToFront(): Promise<void> {
  return invoke("bring_to_front");
}

// =============================================================================
// Failed Transcriptions Commands
// =============================================================================

export interface FailedTranscription {
  id: string;
  error: string;
  whisper_text: string | null;
  timestamp: string;
  provider: string;
  /** Explicit configured language; absent/null when "auto" or legacy entry. */
  language?: string | null;
  /** Audio duration in seconds from WAV bytes; absent/null when unknown. */
  duration?: number | null;
}

export async function getFailedTranscriptions(): Promise<FailedTranscription[]> {
  return invoke<FailedTranscription[]>("get_failed_transcriptions");
}

export async function retryTranscription(id: string): Promise<string> {
  return invoke<string>("retry_transcription", { id });
}

export async function dismissFailedTranscription(id: string): Promise<void> {
  return invoke<void>("dismiss_failed_transcription", { id });
}

// =============================================================================
// Profile Share Commands (QR/LAN + file export — tauri-plugin-voxis plan Task 7)
// =============================================================================

export interface ShareInterface {
  name: string;
  ip: string;
}

/** An active (or just-started) QR/LAN "share profile" session. */
export interface ShareSession {
  /** Self-contained SVG markup for the QR code (no external image service). */
  qr_svg: string;
  /** 6-digit second factor, shown next to (never inside) the QR. */
  code: string;
  host: string;
  port: number;
  /** Unix milliseconds; derive the UI countdown from this. */
  expires_at_ms: number;
}

export interface ExportResult {
  /** Only set when the caller passed no passphrase — show it once, then discard. */
  passphrase: string | null;
}

/**
 * Start a new QR/LAN "share profile" session, replacing any previously
 * active one. `interface` names one of `listShareInterfaces()`'s entries;
 * omit it (or pass `null`) for the default (first non-loopback).
 */
export async function startProfileShare(
  interfaceName?: string | null
): Promise<ShareSession> {
  return invoke<ShareSession>("start_profile_share", {
    interfaceName: interfaceName ?? null,
  });
}

/** Stop the currently active QR/LAN session, if any. Idempotent. */
export async function stopProfileShare(): Promise<void> {
  return invoke<void>("stop_profile_share");
}

/** List non-loopback LAN interfaces the QR/LAN server could bind to. */
export async function listShareInterfaces(): Promise<ShareInterface[]> {
  return invoke<ShareInterface[]>("list_share_interfaces");
}

/**
 * Seal the desktop's own profile under a passphrase (generating one from
 * the embedded wordlist when `passphrase` is omitted/`null`) and write it
 * to `path`.
 */
export async function exportProfileFile(
  path: string,
  passphrase?: string | null
): Promise<ExportResult> {
  return invoke<ExportResult>("export_profile_file", {
    path,
    passphrase: passphrase ?? null,
  });
}

// =============================================================================
// Local ASR Models Commands (PLAN §4.9, §4.10)
// =============================================================================

export async function listLocalModels(): Promise<LocalModelInfo[]> {
  return invoke<LocalModelInfo[]>("local_models_list");
}

export async function refreshRemoteCatalog(): Promise<CatalogRefreshResult> {
  return invoke<CatalogRefreshResult>("local_catalog_refresh");
}

export async function installLocalModel(
  id: string
): Promise<LocalModelInstallOutcome> {
  return invoke<LocalModelInstallOutcome>("local_model_install", { id });
}

export async function cancelLocalModelInstall(id: string): Promise<void> {
  return invoke<void>("local_model_install_cancel", { id });
}

export async function importLocalModel(source: string): Promise<LocalModelInfo> {
  return invoke<LocalModelInfo>("local_model_import", { source });
}

export async function removeLocalModel(id: string): Promise<void> {
  return invoke<void>("local_model_remove", { id });
}

export async function verifyLocalModel(id: string): Promise<void> {
  return invoke<void>("local_model_verify", { id });
}

/**
 * Best-effort desktop notification via the Tauri notification plugin.
 *
 * The JS plugin package isn't bundled; the built-in Rust plugin is registered
 * in `lib.rs`, so we call its `notify` command directly. Failures (permission
 * denied, non-Tauri test environments) are swallowed: notifications are a
 * nice-to-have, never a reason to fail a completed download.
 */
export async function notifyDesktop(title: string, body: string): Promise<void> {
  try {
    await invoke("plugin:notification|notify", { options: { title, body } });
  } catch {
    // Informational only.
  }
}

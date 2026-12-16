/**
 * Mock IPC/config harness for the Settings layout snapshot spec.
 *
 * Mirrors the shape used by e2e/local-models.spec.ts (mutable config + event
 * callbacks) but covers every widget mounted by Settings (LLM prompts,
 * diagnostics, provider list, themes, local models). No external Tauri binary
 * is required: the real React app runs against `window.__TAURI_INTERNALS__`.
 */
import type { Page } from "@playwright/test";
import { addTauriMockEssentials } from "../helpers/tauriMock";

export type SnapshotLocale = "en" | "ru";

export interface SettingsMockOptions {
  locale: SnapshotLocale;
  config: Record<string, unknown>;
  models?: Record<string, unknown>[];
}

/** Full AppConfig used as the deterministic baseline for snapshots. */
export function makeSettingsConfig(
  overrides: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    api_key: "sk-test-key",
    model: "whisper-large-v3",
    language: "auto",
    hotkey: "ctrl_r",
    hotkey_hold_ms: 300,
    min_recording_ms: 300,
    silence_timeout_ms: 60000,
    max_recording_ms: 600000,
    hotkey_mode: "hold",
    auto_type: true,
    auto_enter: false,
    append_trailing_space: true,
    translate_to_english: false,
    auto_submit_key: "off",
    audio_feedback: { enabled: true, volume: 0.6 },
    always_on_microphone: false,
    typing_delay: 10,
    notifications: true,
    backend: "auto",
    debug: false,
    audio_device: "default",
    history_enabled: true,
    history_days: 30,
    retention_period: "never",
    retention_limit: 100,
    active_provider: "groq",
    cloud_provider: "groq",
    api_url_override: "",
    local_backend: "whisper-large-v3-turbo",
    text_processing: false,
    paste_shortcuts: "ctrl_shift_v",
    first_run_completed: true,
    vad: {
      enabled: false,
      backend: "none",
      threshold: 0.5,
      onset_frames: 3,
      hangover_frames: 5,
      prefill_frames: 6,
    },
    overlay: {
      enabled: true,
      position: "bottom_center",
      size: "medium",
      margin: 30,
      audio_boost: 1.0,
      theme: "default",
      backend: "webview",
    },
    llm: {
      enabled: false,
      provider: "groq",
      api_url: "",
      api_key: "",
      model: "llama-3.1-8b-instant",
      prompt: "",
    },
    dictionary: {
      path: "",
      learning_mode: "disabled",
      learning_threshold: 3,
    },
    ...overrides,
  };
}

/** Installed local models used for the Local-provider snapshot state. */
export const SNAPSHOT_LOCAL_MODELS = [
  {
    id: "whisper-large-v3-turbo",
    name: "Whisper Large v3 Turbo",
    size_bytes: 1_040_000_000,
    license: "MIT",
    languages: ["en", "ru", "de", "fr", "es"],
    capabilities: { translate: true },
    status: {
      status: "installed",
      path: "/models/whisper-large-v3-turbo",
      size: 1_040_000_000,
      verified: true,
    },
    is_active: true,
    is_builtin: true,
    update_available: false,
  },
  {
    id: "gigaam-v4-rnnt-int8",
    name: "GigaAM v4 RNNT int8",
    size_bytes: 247_000_000,
    license: "MIT",
    languages: ["ru", "en"],
    capabilities: { translate: false },
    status: {
      status: "installed",
      path: "/models/gigaam-v4-rnnt-int8",
      size: 247_000_000,
      verified: true,
    },
    is_active: false,
    is_builtin: true,
    update_available: false,
  },
];

const LLM_PROVIDERS = [
  {
    id: "groq",
    name: "Groq",
    api_url: "https://api.groq.com/openai/v1",
    models: [
      { id: "llama-3.1-8b-instant", name: "Llama 3.1 8B Instant" },
      { id: "llama-3.3-70b-versatile", name: "Llama 3.3 70B Versatile" },
    ],
    default_model: "llama-3.1-8b-instant",
    builtin: true,
  },
  {
    id: "openai",
    name: "OpenAI",
    api_url: "https://api.openai.com/v1",
    models: [{ id: "gpt-4o-mini", name: "GPT-4o mini" }],
    default_model: "gpt-4o-mini",
    builtin: true,
  },
];

const VISUALIZATION_THEMES = [
  { id: "default", name: "Default", description: "Default theme" },
  { id: "metaballs3d", name: "Metaballs 3D", description: "3D metaballs" },
  { id: "winamp_classic", name: "Winamp Classic", description: "Fire spectrum" },
];

/**
 * Install the Settings mock before the page loads. Locale is seeded in
 * localStorage so i18next resolves the requested language deterministically
 * before first paint.
 */
export async function installSettingsMock(
  page: Page,
  options: SettingsMockOptions
): Promise<void> {
  await page.addInitScript(
    ([opts]: [SettingsMockOptions]) => {
      window.localStorage.setItem("i18nextLng", opts.locale);
      (window as any).__TAURI_OS_PLUGIN_INTERNALS__ = {
        platform: "macos",
        eol: "\n",
        version: "15.0.0",
      };

      const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value));
      let currentConfig = clone(opts.config);
      const models = clone(opts.models ?? []);
      const callbacks = new Map<number, (data: any) => void>();
      const eventListeners = new Map<string, Map<number, number>>();
      let callbackId = 0;
      let eventIdCounter = 0;

      (window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
        unregisterListener: () => {},
      };

      (window as any).__TAURI_INTERNALS__ = {
        invoke: async (cmd: string, args?: any) => {
          switch (cmd) {
            case "get_config":
              return clone(currentConfig);

            case "save_config":
              if (args?.config) {
                currentConfig = { ...currentConfig, ...clone(args.config) };
              }
              return undefined;

            case "list_audio_devices":
              return [
                { id: "default", name: "Default Device", is_default: true },
              ];

            case "get_llm_providers":
              return clone(LLM_PROVIDERS);

            case "local_models_list":
              return clone(models);

            case "list_llm_prompts":
              return [
                {
                  id: "default",
                  name: "Fix grammar",
                  prompt: "Fix grammar and punctuation in transcribed speech.",
                },
              ];

            case "get_active_llm_prompt_id":
              return "default";

            case "get_visualization_themes":
              return clone(VISUALIZATION_THEMES);

            case "get_crash_diagnostics":
              return {
                severity: "ok",
                headline: "",
                details: [],
                hints: [],
                settings_notice: null,
                last_crash_report: null,
                previous_run_ended_uncleanly: false,
                previous_run_last_state: null,
                heartbeat_freshness: null,
                fatal_handler_install_error: null,
              };

            case "check_permissions":
              return [];

            case "check_secure_input":
              return { enabled: false, holder_pid: null, holder_name: null };

            case "is_first_run":
              return false;

            case "plugin:app|version":
              return "0.2.2";

            case "get_audio_level":
              return 0;

            case "plugin:event|listen": {
              const eventId = eventIdCounter++;
              const event = String(args?.event ?? "");
              const handler = Number(args?.handler ?? -1);
              let handlers = eventListeners.get(event);
              if (!handlers) {
                handlers = new Map();
                eventListeners.set(event, handlers);
              }
              handlers.set(eventId, handler);
              return eventId;
            }

            case "plugin:event|unlisten": {
              const event = String(args?.event ?? "");
              const eventId = Number(args?.eventId ?? -1);
              eventListeners.get(event)?.delete(eventId);
              return null;
            }

            default:
              return undefined;
          }
        },

        transformCallback: (callback: (data: any) => void) => {
          const id = callbackId++;
          callbacks.set(id, callback);
          return id;
        },
      };
    },
    [options]
  );

  await addTauriMockEssentials(page);
}

/**
 * Shared Tauri IPC mock harness for the E2E specs.
 *
 * `installTauriMock(page, options)` installs one complete `__TAURI_INTERNALS__`
 * mock before page load: mutable config + local-model catalog state, the
 * common commands every Settings/Layout mount calls, and Tauri event-callback
 * plumbing. Specs layer specialized commands on top via `invokeOverrides`
 * (static values) or `window.__TAURI_MOCK__.setHandler` (stateful handlers).
 */
import type { Page } from "@playwright/test";

export interface TauriMockOptions {
  /** Initial AppConfig; defaults to `makeSettingsConfig()`. */
  config?: Record<string, unknown>;
  /** Initial `local_models_list` payload (default `[]`). */
  models?: unknown[];
  /** Seed `localStorage.i18nextLng` before first paint when set. */
  locale?: string;
  /** Static return values layered over the base command handlers. */
  invokeOverrides?: Record<string, unknown>;
  /** Record invokes and expose `window.__testHelpers` (spy/state/emitEvent). */
  recordCalls?: boolean;
}

/** Full AppConfig used as the deterministic baseline for mocks/snapshots. */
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

/** Self-contained init script: must not reference module-scope values. */
function browserInstallTauriMock(opts: {
  config: Record<string, unknown>;
  models: unknown[];
  locale: string | null;
  invokeOverrides: Record<string, unknown>;
  recordCalls: boolean;
}) {
  if (opts.locale) {
    window.localStorage.setItem("i18nextLng", opts.locale);
  }
  (window as any).__TAURI_OS_PLUGIN_INTERNALS__ = {
    platform: "macos",
    eol: "\n",
    version: "15.0.0",
  };

  const clone = <T,>(value: T): T =>
    value === undefined ? value : JSON.parse(JSON.stringify(value));
  let currentConfig = clone(opts.config);
  let currentModels = clone(opts.models);
  const invokeCalls: { cmd: string; args: any }[] = [];
  const customHandlers = new Map<string, (args: any) => any>();
  const callbacks = new Map<number, (data: any) => void>();
  const eventListeners = new Map<string, Map<number, number>>();
  let callbackId = 0;
  let eventIdCounter = 0;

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
    {
      id: "winamp_classic",
      name: "Winamp Classic",
      description: "Fire spectrum",
    },
  ];

  (window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: () => {},
  };

  const invoke = async (cmd: string, args?: any) => {
    if (opts.recordCalls) {
      invokeCalls.push({ cmd, args: args ? clone(args) : {} });
    }
    const custom = customHandlers.get(cmd);
    if (custom) return custom(args);
    if (Object.prototype.hasOwnProperty.call(opts.invokeOverrides, cmd)) {
      return clone(opts.invokeOverrides[cmd]);
    }

    switch (cmd) {
      case "get_config":
        return clone(currentConfig);

      case "save_config":
        if (args?.config) {
          currentConfig = { ...currentConfig, ...clone(args.config) };
        }
        return undefined;

      case "list_audio_devices":
        return [{ id: "default", name: "Default Device", is_default: true }];

      case "get_llm_providers":
        return clone(LLM_PROVIDERS);

      case "local_models_list":
        return clone(currentModels);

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

      case "get_theme_colors":
        return {
          use_gradient: true,
          gradient_bottom: "#299400",
          gradient_middle: "#d6b521",
          gradient_top: "#ef3110",
          recording: "#ef3110",
          transcribing: "#69f0ae",
          idle: "#299400",
        };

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

      case "request_microphone_permission":
      case "request_accessibility_permission":
        return true;

      case "is_first_run":
        return false;

      case "is_tray_available":
        return true;

      case "plugin:app|version":
        return "0.3.0";

      case "get_audio_level":
        return 0;

      case "get_history":
      case "get_dictionary":
      case "get_pending_suggestions":
      case "get_failed_transcriptions":
        return [];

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
  };

  (window as any).__TAURI_INTERNALS__ = {
    invoke,
    transformCallback: (callback: (data: any) => void) => {
      const id = callbackId++;
      callbacks.set(id, callback);
      return id;
    },
  };

  const getConfig = () => clone(currentConfig);
  const getModels = () => clone(currentModels);

  // Extension surface for specs that need stateful specialized commands.
  (window as any).__TAURI_MOCK__ = {
    clone,
    getConfig,
    setConfig: (next: Record<string, unknown>) => {
      currentConfig = clone(next);
    },
    updateConfig: (patch: Record<string, unknown>) => {
      currentConfig = { ...currentConfig, ...clone(patch) };
      return clone(currentConfig);
    },
    getModels,
    setModels: (next: unknown[]) => {
      currentModels = clone(next);
    },
    setHandler: (cmd: string, handler: (args: any) => any) => {
      customHandlers.set(cmd, handler);
    },
  };

  if (opts.recordCalls) {
    (window as any).__testHelpers = {
      getInvokeCalls: () => invokeCalls,
      getCall: (cmd: string) =>
        invokeCalls.filter((call) => call.cmd === cmd),
      getConfig,
      getModels,
      emitEvent: (event: string, payload: unknown) => {
        for (const handlerId of eventListeners.get(event)?.values() ?? []) {
          callbacks.get(handlerId)?.({ event, payload });
        }
      },
    };
  }
}

/**
 * Install the shared Tauri IPC mock before the page loads. Specialized specs
 * can add a second init script that calls `window.__TAURI_MOCK__.setHandler`.
 */
export async function installTauriMock(
  page: Page,
  options: TauriMockOptions = {}
): Promise<void> {
  await page.addInitScript(browserInstallTauriMock, {
    config: options.config ?? makeSettingsConfig(),
    models: options.models ?? [],
    locale: options.locale ?? null,
    invokeOverrides: options.invokeOverrides ?? {},
    recordCalls: options.recordCalls ?? false,
  });
}


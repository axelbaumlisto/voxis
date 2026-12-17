import { describe, it, expect } from "vitest";
import fs from "node:fs";
import path from "node:path";
import {
  SETTINGS_REGISTRY,
  SECTION_KEY_MAP,
  isTranscriptionConfigured,
  resolveOverlayEnabled,
  syncOverlayEnabled,
  resolveVadEnabled,
  applyVadToggle,
  getSections,
  getSettingsBySection,
  SettingDefinition,
  SettingsGatingContext,
  WidgetType,
} from "../settingsRegistry";
import type { AppConfig, LocalModelInfo } from "../commands";
import en from "../../i18n/locales/en.json";
import ru from "../../i18n/locales/ru.json";

// Resolve a dotted i18n key against a translation object; returns undefined if
// the key path does not lead to a string (i.e. the key is missing/raw).
function resolveI18nKey(
  key: string,
  translations: Record<string, unknown>
): string | undefined {
  let current: unknown = translations;
  for (const part of key.split(".")) {
    if (current && typeof current === "object" && part in current) {
      current = (current as Record<string, unknown>)[part];
    } else {
      return undefined;
    }
  }
  return typeof current === "string" ? current : undefined;
}

describe("settingsRegistry.ts", () => {
  const gatingCtx = {
    config: {} as AppConfig,
    activeLocalModel: null,
  } as SettingsGatingContext;

  describe("isTranscriptionConfigured", () => {
    const cfg = (over: Partial<AppConfig>): AppConfig =>
      ({ ...mockConfigBase, ...over }) as AppConfig;
    const mockConfigBase = {
      active_provider: "groq",
      api_key: "test-key",
      local_backend: "gigaam-v4-rnnt-int8",
    };

    it("cloud is configured only with a non-blank API key", () => {
      expect(
        isTranscriptionConfigured({ config: cfg({ api_key: "gsk" }), activeLocalModel: null })
      ).toBe(true);
      expect(
        isTranscriptionConfigured({ config: cfg({ api_key: "" }), activeLocalModel: null })
      ).toBe(false);
      expect(
        isTranscriptionConfigured({ config: cfg({ api_key: "   " }), activeLocalModel: null })
      ).toBe(false);
    });

    it("local is configured only when the active model is installed", () => {
      const local = cfg({ active_provider: "local" });
      expect(
        isTranscriptionConfigured({ config: local, activeLocalModel: null })
      ).toBe(false);
      expect(
        isTranscriptionConfigured({
          config: local,
          activeLocalModel: { id: "gigaam-v4-rnnt-int8" } as LocalModelInfo,
        })
      ).toBe(true);
    });
  });

  // ===========================================================================
  // Registry Structure Tests
  // ===========================================================================
  describe("SETTINGS_REGISTRY structure", () => {
    it("is a non-empty array", () => {
      expect(Array.isArray(SETTINGS_REGISTRY)).toBe(true);
      expect(SETTINGS_REGISTRY.length).toBeGreaterThan(0);
    });

    it("contains exactly the six redesigned sections in order", () => {
      expect(getSections()).toEqual([
        "Transcription",
        "Recording",
        "Output",
        "Overlay",
        "History",
        "Advanced",
      ]);
    });

    it("Advanced section has VAD backend selector and tuning controls", () => {
      const vad = getSettingsBySection("Advanced");
      const keys = vad.map((s) => s.key);
      expect(keys).toContain("vad.backend");
      expect(keys).toContain("vad.onset_frames");
      expect(keys).toContain("vad.hangover_frames");
      expect(keys).toContain("vad.prefill_frames");
    });

    it("each setting has required fields", () => {
      for (const setting of SETTINGS_REGISTRY) {
        expect(setting).toHaveProperty("key");
        expect(setting).toHaveProperty("label");
        expect(setting).toHaveProperty("widgetType");
        expect(setting).toHaveProperty("section");

        expect(typeof setting.key).toBe("string");
        expect(setting.key.length).toBeGreaterThan(0);
        expect(typeof setting.label).toBe("string");
        expect(setting.label.length).toBeGreaterThan(0);
        expect(typeof setting.section).toBe("string");
        expect(setting.section.length).toBeGreaterThan(0);
      }
    });

    it("all keys are unique", () => {
      const keys = SETTINGS_REGISTRY.map((s) => s.key);
      const uniqueKeys = new Set(keys);
      expect(uniqueKeys.size).toBe(keys.length);
    });

    it("widgetType is valid type", () => {
      const validTypes: WidgetType[] = ["select", "switch", "input", "password", "hotkey", "custom"];
      for (const setting of SETTINGS_REGISTRY) {
        expect(validTypes).toContain(setting.widgetType);
      }
    });
  });

  // ===========================================================================
  // Select Widget Tests
  // ===========================================================================
  describe("select widgets", () => {
    const selectSettings = SETTINGS_REGISTRY.filter((s) => s.widgetType === "select");

    // Helper to get options from a setting (supports both static and dynamic options)
    const getSettingOptions = (setting: typeof selectSettings[0]) => {
      return setting.getOptions?.() ?? setting.options ?? [];
    };

    it("all select widgets have options array or getOptions function", () => {
      for (const setting of selectSettings) {
        const hasOptions = setting.options !== undefined || setting.getOptions !== undefined;
        expect(hasOptions).toBe(true);
        const options = getSettingOptions(setting);
        expect(Array.isArray(options)).toBe(true);
        expect(options.length).toBeGreaterThan(0);
      }
    });

    it("all options have label and value", () => {
      for (const setting of selectSettings) {
        for (const option of getSettingOptions(setting)) {
          expect(option).toHaveProperty("label");
          expect(option).toHaveProperty("value");
          expect(typeof option.label).toBe("string");
          expect(typeof option.value).toBe("string");
        }
      }
    });

    it("option labels are not empty", () => {
      for (const setting of selectSettings) {
        for (const option of getSettingOptions(setting)) {
          expect(option.label.length).toBeGreaterThan(0);
        }
      }
    });
  });

  // ===========================================================================
  // Switch Widget Tests
  // ===========================================================================
  describe("switch widgets", () => {
    const switchSettings = SETTINGS_REGISTRY.filter((s) => s.widgetType === "switch");

    it("has switch settings", () => {
      expect(switchSettings.length).toBeGreaterThan(0);
    });

    it("switch settings do not have options", () => {
      for (const setting of switchSettings) {
        expect(setting.options).toBeUndefined();
      }
    });

    it("switch settings may have description", () => {
      const withDescription = switchSettings.filter((s) => s.description);
      expect(withDescription.length).toBeGreaterThan(0);
    });
  });

  // ===========================================================================
  // Input Widget Tests
  // ===========================================================================
  describe("input widgets", () => {
    const inputSettings = SETTINGS_REGISTRY.filter((s) => s.widgetType === "input");

    it("has input settings", () => {
      expect(inputSettings.length).toBeGreaterThan(0);
    });

    it("input settings may have placeholder", () => {
      const withPlaceholder = inputSettings.filter((s) => s.placeholder);
      expect(withPlaceholder.length).toBeGreaterThan(0);
    });

    it("every non-numeric input/password placeholder is localized via placeholderKey", () => {
      const freeText = SETTINGS_REGISTRY.filter(
        (s) =>
          (s.widgetType === "input" || s.widgetType === "password") &&
          !s.numeric &&
          s.placeholder
      );
      expect(freeText.length).toBeGreaterThan(0);
      for (const setting of freeText) {
        expect(setting.placeholderKey, `${setting.key} needs placeholderKey`).toBeTruthy();
        expect(resolveI18nKey(setting.placeholderKey!, en), `${setting.key} en`).toBeTruthy();
        expect(resolveI18nKey(setting.placeholderKey!, ru), `${setting.key} ru`).toBeTruthy();
      }
    });
  });

  // ===========================================================================
  // Password Widget Tests
  // ===========================================================================
  describe("password widgets", () => {
    const passwordSettings = SETTINGS_REGISTRY.filter((s) => s.widgetType === "password");

    it("has password settings", () => {
      expect(passwordSettings.length).toBeGreaterThan(0);
    });

    it("api_key uses password widget", () => {
      const apiKeySetting = SETTINGS_REGISTRY.find((s) => s.key === "api_key");
      expect(apiKeySetting?.widgetType).toBe("password");
    });

    it("llm.api_key uses password widget", () => {
      const llmApiKeySetting = SETTINGS_REGISTRY.find((s) => s.key === "llm.api_key");
      expect(llmApiKeySetting?.widgetType).toBe("password");
    });
  });

  // ===========================================================================
  // Nested Key Tests
  // ===========================================================================
  describe("nested keys (dot notation)", () => {
    const nestedKeys = SETTINGS_REGISTRY.filter((s) => s.key.includes("."));

    it("has nested keys", () => {
      expect(nestedKeys.length).toBeGreaterThan(0);
    });

    it("overlay settings use nested keys", () => {
      const overlayKeys = nestedKeys.filter((s) => s.key.startsWith("overlay."));
      expect(overlayKeys.length).toBeGreaterThan(0);
      expect(overlayKeys.some((s) => s.key === "overlay.enabled")).toBe(true);
      expect(overlayKeys.some((s) => s.key === "overlay.position")).toBe(true);
      expect(overlayKeys.some((s) => s.key === "overlay.margin")).toBe(true);
      expect(overlayKeys.some((s) => s.key === "overlay.size")).toBe(false);
    });

    it("llm settings use nested keys", () => {
      const llmKeys = nestedKeys.filter((s) => s.key.startsWith("llm."));
      expect(llmKeys.length).toBeGreaterThan(0);
      expect(llmKeys.some((s) => s.key === "llm.enabled")).toBe(true);
      expect(llmKeys.some((s) => s.key === "llm.api_key")).toBe(true);
    });

    it("nested keys have exactly two parts", () => {
      for (const setting of nestedKeys) {
        const parts = setting.key.split(".");
        expect(parts.length).toBe(2);
        expect(parts[0].length).toBeGreaterThan(0);
        expect(parts[1].length).toBeGreaterThan(0);
      }
    });
  });

  // ===========================================================================
  // getSections Tests
  // ===========================================================================
  describe("getSections", () => {
    it("returns array of strings", () => {
      const sections = getSections();
      expect(Array.isArray(sections)).toBe(true);
      sections.forEach((s) => expect(typeof s).toBe("string"));
    });

    it("returns unique sections", () => {
      const sections = getSections();
      const unique = new Set(sections);
      expect(unique.size).toBe(sections.length);
    });

    it("preserves order of appearance", () => {
      const sections = getSections();
      // First setting's section should be first in list
      expect(sections[0]).toBe(SETTINGS_REGISTRY[0].section);
    });

    it("contains expected number of sections", () => {
      expect(getSections().length).toBe(6);
    });
  });

  // ===========================================================================
  // getSettingsBySection Tests
  // ===========================================================================
  describe("getSettingsBySection", () => {
    it("returns array of settings", () => {
      const settings = getSettingsBySection("Transcription");
      expect(Array.isArray(settings)).toBe(true);
    });

    it("all returned settings belong to requested section", () => {
      const sections = getSections();
      for (const section of sections) {
        const settings = getSettingsBySection(section);
        for (const setting of settings) {
          expect(setting.section).toBe(section);
        }
      }
    });

    it("returns non-empty array for known sections", () => {
      const sections = getSections();
      for (const section of sections) {
        const settings = getSettingsBySection(section);
        expect(settings.length).toBeGreaterThan(0);
      }
    });

    it("returns empty array for unknown section", () => {
      const settings = getSettingsBySection("NonExistentSection");
      expect(settings).toEqual([]);
    });

    it("Transcription section has Cloud/Local, api_key, model, language, translate and custom endpoint", () => {
      const settings = getSettingsBySection("Transcription");
      const keys = settings.map((s) => s.key);
      expect(keys).toContain("active_provider");
      expect(keys).toContain("api_key");
      expect(keys).toContain("model");
      expect(keys).toContain("language");
      expect(keys).toContain("translate_to_english");
      expect(keys).toContain("api_url_override");
    });

    it("Recording section has hotkey, activation mode, mic, hold threshold and VAD toggle", () => {
      const settings = getSettingsBySection("Recording");
      const keys = settings.map((s) => s.key);
      expect(keys).toContain("hotkey");
      expect(keys).toContain("hotkey_mode");
      expect(keys).toContain("audio_device");
      expect(keys).toContain("hotkey_hold_ms");
      expect(keys).toContain("vad.enabled");
      expect(keys).not.toContain("silence_timeout_ms");
      expect(keys).not.toContain("max_recording_ms");
    });

    it("Output section has auto_type and hides dead controls", () => {
      const settings = getSettingsBySection("Output");
      const keys = settings.map((s) => s.key);
      expect(keys).toContain("auto_type");
      expect(keys).not.toContain("auto_enter");
      expect(keys).not.toContain("typing_delay");
      expect(keys).not.toContain("notifications");
    });

    it("Overlay section has overlay.enabled", () => {
      const settings = getSettingsBySection("Overlay");
      const keys = settings.map((s) => s.key);
      expect(keys).toContain("overlay.enabled");
      expect(keys).toContain("overlay.position");
    });

    it("overlay.theme uses the async custom theme selector", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "overlay.theme");
      expect(setting).toBeDefined();
      expect(setting?.widgetType).toBe("custom");
      expect(setting?.customComponent).toBe("theme-select");
      expect(setting?.options).toBeUndefined();
    });

    it("merges overlay on/off into canonical overlay.enabled (no duplicate backend toggle)", () => {
      const overlay = getSettingsBySection("Overlay");
      const keys = overlay.map((s) => s.key);
      expect(keys).toContain("overlay.enabled");
      expect(keys).not.toContain("overlay.backend");
      expect(keys).not.toContain("overlay.size");
      expect(keys).not.toContain("overlay.audio_boost");
      const enabled = SETTINGS_REGISTRY.find((s) => s.key === "overlay.enabled");
      expect(enabled?.widgetType).toBe("switch");
      expect(SETTINGS_REGISTRY.find((s) => s.key === "overlay.backend")).toBeUndefined();
    });

    it("LLM post-processing lives under Output, collapsed while disabled", () => {
      const keys = getSettingsBySection("Output").map((s) => s.key);
      expect(keys).toContain("llm.enabled");
      expect(keys).toContain("llm.provider");
      expect(keys).toContain("llm.api_key");
      expect(keys).toContain("llm.prompts");
      expect(getSettingsBySection("LLM")).toEqual([]);
      const offCtx = {
        config: { llm: { enabled: false } } as AppConfig,
        activeLocalModel: null,
      } as SettingsGatingContext;
      const onCtx = {
        config: { llm: { enabled: true } } as AppConfig,
        activeLocalModel: null,
      } as SettingsGatingContext;
      for (const key of ["llm.provider", "llm.api_key", "llm.prompts"]) {
        const setting = SETTINGS_REGISTRY.find((s) => s.key === key)!;
        expect(setting.visibleWhen?.(offCtx), `${key} hidden while disabled`).toBe(false);
        expect(setting.visibleWhen?.(onCtx), `${key} shown while enabled`).toBe(true);
      }
    });

    it("History section has history_enabled, retention period and limit", () => {
      const keys = getSettingsBySection("History").map((s) => s.key);
      expect(keys).toContain("history_enabled");
      expect(keys).toContain("retention_period");
      expect(keys).toContain("retention_limit");
      expect(keys).not.toContain("check_for_update");
    });

    it("Advanced section has timings, diagnostics, update/about and VAD frames", () => {
      const settings = getSettingsBySection("Advanced");
      const keys = settings.map((s) => s.key);
      expect(keys).toContain("debug");
      expect(keys).toContain("backend");
      expect(keys).toContain("silence_timeout_ms");
      expect(keys).toContain("max_recording_ms");
      expect(keys).toContain("min_recording_ms");
      expect(keys).toContain("paste_shortcuts");
      expect(keys).toContain("always_on_microphone");
      expect(keys).toContain("profile_share");
      expect(keys).toContain("check_for_update");
      expect(keys).toContain("run_onboarding_again");
      expect(keys).toContain("quit_app");
      expect(keys).not.toContain("shortcut_bindings");
      const crashStatus = settings.find((s) => s.key === "crash_diagnostics_status");
      expect(crashStatus?.widgetType).toBe("custom");
      expect(crashStatus?.customComponent).toBe("crash-diagnostics-status");
      const prefill = settings.find((s) => s.key === "vad.prefill_frames");
      expect(prefill?.placeholder).toBe("6");
    });
  });

  // ===========================================================================
  // Specific Settings Tests
  // ===========================================================================
  describe("specific settings validation", () => {
    it("model has whisper model options", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "model");
      expect(setting).toBeDefined();
      expect(setting?.widgetType).toBe("select");
      const values = setting?.options?.map((o) => o.value);
      expect(values).toContain("whisper-large-v3");
    });

    it("language has auto and common languages", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "language");
      expect(setting).toBeDefined();
      const values = setting?.options?.map((o) => o.value);
      expect(values).toContain("auto");
      expect(values).toContain("en");
      expect(values).toContain("ru");
    });

    it("hotkey has function key and ctrl options", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "hotkey");
      expect(setting).toBeDefined();
      // hotkey uses getOptions for dynamic platform-specific options
      const options = setting?.getOptions?.() ?? setting?.options ?? [];
      const values = options.map((o) => o.value);
      expect(values).toContain("ctrl_r");
      expect(values).toContain("f12");
    });

    it("overlay.position has all corner and center options", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "overlay.position");
      expect(setting).toBeDefined();
      const values = setting?.options?.map((o) => o.value);
      expect(values).toContain("bottom_left");
      expect(values).toContain("bottom_right");
      expect(values).toContain("top_left");
      expect(values).toContain("top_right");
      expect(values).toContain("center");
    });

    it("backend has platform options", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "backend");
      expect(setting).toBeDefined();
      const values = setting?.options?.map((o) => o.value);
      expect(values).toContain("auto");
      expect(values).toContain("x11");
      expect(values).toContain("wayland");
    });

    it("silence_timeout_ms is an input in Advanced timings (guard: 0 = off, 5000-300000)", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "silence_timeout_ms");
      expect(setting).toBeDefined();
      expect(setting?.widgetType).toBe("input");
      expect(setting?.section).toBe("Advanced");
      expect(setting?.placeholder).toBe("60000");
      expect(setting?.labelKey).toBe("settings.silenceTimeoutMs");
      expect(setting?.descriptionKey).toBe("settings.silenceTimeoutMsDesc");
    });

    it("max_recording_ms is an input in Advanced timings (guard: 0 = off, 10000-780000)", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "max_recording_ms");
      expect(setting).toBeDefined();
      expect(setting?.widgetType).toBe("input");
      expect(setting?.section).toBe("Advanced");
      expect(setting?.placeholder).toBe("600000");
      expect(setting?.labelKey).toBe("settings.maxRecordingMs");
      expect(setting?.descriptionKey).toBe("settings.maxRecordingMsDesc");
    });

    it("min_recording_ms is an input in Advanced timings", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "min_recording_ms");
      expect(setting).toBeDefined();
      expect(setting?.widgetType).toBe("input");
      expect(setting?.section).toBe("Advanced");
      expect(setting?.placeholder).toBe("300");
      expect(setting?.labelKey).toBe("settings.minRecordingMs");
    });

    it("hotkey_hold_ms stays in Recording next to Hold to talk", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "hotkey_hold_ms");
      expect(setting?.section).toBe("Recording");
      const mode = SETTINGS_REGISTRY.find((s) => s.key === "hotkey_mode");
      expect(mode?.options?.find((o) => o.value === "hold")?.labelKey).toBe(
        "settings.options.hotkeyModeHold"
      );
    });
  });

  // ===========================================================================
  // Type Tests
  // ===========================================================================
  describe("type definitions", () => {
    it("SettingDefinition has correct shape", () => {
      const setting: SettingDefinition = {
        key: "test",
        label: "Test",
        widgetType: "input",
        section: "Test",
      };
      expect(setting.key).toBe("test");
      expect(setting.widgetType).toBe("input");
    });

    it("SettingDefinition accepts optional fields", () => {
      const setting: SettingDefinition = {
        key: "test",
        label: "Test",
        widgetType: "select",
        section: "Test",
        options: [{ label: "A", value: "a" }],
        placeholder: "Enter value",
        description: "Description here",
      };
      expect(setting.options).toBeDefined();
      expect(setting.placeholder).toBeDefined();
      expect(setting.description).toBeDefined();
    });

    it("WidgetType accepts all valid values", () => {
      const types: WidgetType[] = ["select", "switch", "input", "password", "hotkey", "custom"];
      expect(types.length).toBe(6);
    });
  });

  // ===========================================================================
  // i18n key <-> locale parity (S7). Every labelKey/descriptionKey/optionKey and
  // every section key MUST resolve to a string in BOTH en.json and ru.json.
  // ===========================================================================
  describe("i18n key / locale parity", () => {
    const locales: Array<[string, Record<string, unknown>]> = [
      ["en", en as Record<string, unknown>],
      ["ru", ru as Record<string, unknown>],
    ];

    it("every labelKey resolves in both locales", () => {
      for (const setting of SETTINGS_REGISTRY) {
        if (!setting.labelKey) continue;
        for (const [name, table] of locales) {
          expect(
            resolveI18nKey(setting.labelKey, table),
            `${name}: missing ${setting.labelKey}`
          ).toBeTruthy();
        }
      }
    });

    it("every descriptionKey resolves in both locales", () => {
      for (const setting of SETTINGS_REGISTRY) {
        if (!setting.descriptionKey) continue;
        for (const [name, table] of locales) {
          expect(
            resolveI18nKey(setting.descriptionKey, table),
            `${name}: missing ${setting.descriptionKey}`
          ).toBeTruthy();
        }
      }
    });

    it("every option labelKey resolves in both locales", () => {
      for (const setting of SETTINGS_REGISTRY) {
        for (const option of setting.options ?? []) {
          if (!option.labelKey) continue;
          for (const [name, table] of locales) {
            expect(
              resolveI18nKey(option.labelKey, table),
              `${name}: missing ${option.labelKey}`
            ).toBeTruthy();
          }
        }
      }
    });

    it("every section key resolves in both locales", () => {
      for (const section of getSections()) {
        const key = SECTION_KEY_MAP[section];
        expect(key, `no key mapping for section ${section}`).toBeTruthy();
        for (const [name, table] of locales) {
          expect(
            resolveI18nKey(key, table),
            `${name}: missing ${key}`
          ).toBeTruthy();
        }
      }
    });
  });
  // ===========================================================================
  // Hidden dead controls + overlay toggle merge + always-on platform gating
  // ===========================================================================
  // ===========================================================================
  // Numeric validation parity with Rust `validate_config`
  // ===========================================================================
  describe("numeric range parity with Rust validation.rs", () => {
    const repoRoot = path.resolve(__dirname, "../../..");
    const constsSrc = fs.readFileSync(
      path.join(repoRoot, "crates/voxis-core/src/config/consts.rs"),
      "utf8"
    );
    const fullValidationSrc = fs.readFileSync(
      path.join(repoRoot, "crates/voxis-core/src/config/validation.rs"),
      "utf8"
    );
    const validationSrc = fullValidationSrc.split("#[cfg(test)]")[0];

    const parseNum = (raw: string) => Number(raw.replace(/_/g, ""));
    const consts: Record<string, number> = {};
    for (const m of constsSrc.matchAll(/pub const (\w+): u32 = ([\d_]+);/g)) {
      consts[m[1]] = parseNum(m[2]);
    }
    const parseArg = (raw: string): number => {
      const token = raw.trim();
      if (/^-?\d[\d_]*$/.test(token)) return parseNum(token);
      const name = token.replace(/^super::/, "");
      if (name in consts) return consts[name];
      throw new Error(`Unresolved Rust const in validation: ${raw}`);
    };

    type RustRule = { min: number; max: number; allowZero?: boolean };
    const rustRules = new Map<string, RustRule>();
    for (const m of validationSrc.matchAll(
      /validate_range\(\s*"([^"]+)"\s*,\s*[^,]+,\s*(-?\d[\d_]*)\s*,\s*(-?\d[\d_]*)\s*,?\s*\)/g
    )) {
      rustRules.set(m[1], { min: parseNum(m[2]), max: parseNum(m[3]) });
    }
    for (const m of validationSrc.matchAll(
      /validate_max\(\s*"([^"]+)"\s*,\s*[^,]+,\s*([^,\s)]+)\s*,?\s*\)/g
    )) {
      rustRules.set(m[1], { min: 0, max: parseArg(m[2]) });
    }
    for (const m of validationSrc.matchAll(
      /validate_zero_or_range\(\s*"([^"]+)"\s*,\s*[^,]+,\s*([^,\s)]+)\s*,\s*([^,\s)]+)\s*,?\s*\)/g
    )) {
      rustRules.set(m[1], {
        min: parseArg(m[2]),
        max: parseArg(m[3]),
        allowZero: true,
      });
    }

    // Fields intentionally owned by one side only, with documented semantics.
    const rustOnly = new Set(["dictionary.learning_threshold"]);
    const tsOnly: Record<
      string,
      { min: number; max: number; allowZero?: boolean; wideBounds?: boolean }
    > = {
      // Rust only enforces `retention_limit >= 1` under preserve_limit and
      // relies on the u32 type for the ceiling; TS mirrors the u32 max and
      // uses friendly wide-bounds copy.
      retention_limit: {
        min: 1,
        max: 4294967295,
        wideBounds: true,
      },
    };

    it("matches every registry numeric rule to the Rust validate_config rule", () => {
      for (const setting of SETTINGS_REGISTRY) {
        if (!setting.numeric) continue;
        if (setting.key in tsOnly) {
          expect(setting.numeric, setting.key).toMatchObject(tsOnly[setting.key]);
          continue;
        }
        const rust = rustRules.get(setting.key);
        expect(rust, `Rust validate_config missing rule for ${setting.key}`).toBeDefined();
        expect(setting.numeric.min ?? 0, `${setting.key} min`).toBe(rust!.min);
        expect(setting.numeric.max, `${setting.key} max`).toBe(rust!.max);
        expect(Boolean(setting.numeric.allowZero), `${setting.key} allowZero`).toBe(
          Boolean(rust!.allowZero)
        );
      }
    });

    it("accounts for every Rust numeric rule (registry or explicit Rust-only)", () => {
      for (const key of rustRules.keys()) {
        if (rustOnly.has(key)) continue;
        expect(
          SETTINGS_REGISTRY.some((s) => s.key === key && s.numeric),
          `registry missing numeric rule for Rust-validated ${key}`
        ).toBe(true);
      }
      for (const key of rustOnly) {
        expect(rustRules.has(key), `Rust rule removed: ${key}`).toBe(true);
      }
    });
  });

  describe("Task 6: hidden dead controls", () => {
    const hiddenKeys = [
      "cloud_provider",
      "overlay.size",
      "overlay.audio_boost",
      "overlay.backend",
      "auto_enter",
      "typing_delay",
      "notifications",
      "text_processing",
      "shortcut_bindings",
    ];

    it("omits dead/duplicate controls from the registry entirely", () => {
      const keys = SETTINGS_REGISTRY.map((s) => s.key);
      for (const key of hiddenKeys) {
        expect(keys, `${key} must not be rendered`).not.toContain(key);
      }
    });

    it("keeps AppConfig fields untouched (only UI visibility changes)", () => {
      // Fields are still part of the TS config type; registry hides them.
      expect(SETTINGS_REGISTRY.find((s) => s.key === "auto_type")).toBeDefined();
      expect(SETTINGS_REGISTRY.find((s) => s.key === "overlay.enabled")).toBeDefined();
    });
  });

  describe("Task 6: overlay toggle merge", () => {
    const overlayCfg = (enabled: boolean, backend: string): AppConfig =>
      ({
        ...({} as AppConfig),
        overlay: { enabled, backend },
      }) as AppConfig;

    it("reads any non-'none' backend as on (legacy backend values too)", () => {
      expect(resolveOverlayEnabled(overlayCfg(true, "webview"))).toBe(true);
      expect(resolveOverlayEnabled(overlayCfg(true, "auto"))).toBe(true);
      expect(resolveOverlayEnabled(overlayCfg(true, "nspanel"))).toBe(true);
    });

    it("reads 'none' backend or disabled enabled as off", () => {
      expect(resolveOverlayEnabled(overlayCfg(true, "none"))).toBe(false);
      expect(resolveOverlayEnabled(overlayCfg(false, "webview"))).toBe(false);
      expect(resolveOverlayEnabled(overlayCfg(false, "none"))).toBe(false);
    });

    it("syncs backend on save: on -> webview, off -> none", () => {
      const on = syncOverlayEnabled(overlayCfg(false, "none").overlay, true);
      expect(on.enabled).toBe(true);
      expect(on.backend).toBe("webview");
      const off = syncOverlayEnabled(overlayCfg(true, "auto").overlay, false);
      expect(off.enabled).toBe(false);
      expect(off.backend).toBe("none");
      // Other overlay fields are preserved.
      expect(syncOverlayEnabled({ ...overlayCfg(true, "none").overlay, position: "top_left", margin: 12 }, false)).toMatchObject({
        position: "top_left",
        margin: 12,
      });
    });
  });

  describe("Task 6: always_on_microphone platform gating", () => {
    const setPlatform = (platform: string) =>
      Object.defineProperty(navigator, "platform", {
        value: platform,
        configurable: true,
      });

    it("lives in Advanced and is enabled on macOS", () => {
      setPlatform("MacIntel");
      try {
        expect(getSettingsBySection("Advanced").map((s) => s.key)).toContain(
          "always_on_microphone"
        );
        expect(getSettingsBySection("Recording").map((s) => s.key)).not.toContain(
          "always_on_microphone"
        );
        const setting = SETTINGS_REGISTRY.find((s) => s.key === "always_on_microphone")!;
        expect(setting.disabledWhen?.(gatingCtx)).toBe(false);
        expect(setting.getDisabledNoteKey?.(gatingCtx)).toBeUndefined();
      } finally {
        setPlatform("");
      }
    });

    it.each(["Linux x86_64", "Win32"])(
      "is disabled with a reason on %s",
      (platform) => {
        setPlatform(platform);
        try {
          const setting = SETTINGS_REGISTRY.find(
            (s) => s.key === "always_on_microphone"
          )!;
          expect(setting.disabledWhen?.(gatingCtx)).toBe(true);
          expect(setting.getDisabledNoteKey?.(gatingCtx)).toBe(
            "settings.alwaysOnMicrophoneUnsupported"
          );
        } finally {
          setPlatform("");
        }
      }
    );
  });

  // ===========================================================================
  // Local-provider gating (PLAN §4.10)
  // ===========================================================================
  describe("local-provider gating (PLAN §4.10)", () => {
    const cloudKeys = ["api_key", "model", "api_url_override"];

    const installedModel = (
      overrides: Partial<LocalModelInfo> = {}
    ): LocalModelInfo => ({
      id: "gigaam-v4-rnnt-int8",
      name: "GigaAM-v4 RNN-T (RU/EN, int8)",
      size_bytes: 247_000_000,
      license: "MIT",
      languages: ["ru", "en"],
      capabilities: { translate: false },
      status: { status: "installed", path: "/tmp/models/gigaam", size: 247_000_000 },
      is_active: true,
      is_builtin: true,
      in_catalog: true,
      ...overrides,
    });

    const gigaam = installedModel();
    const whisper = installedModel({
      id: "whisper-large-v3-turbo-int8",
      name: "Whisper large-v3-turbo (int8)",
      languages: ["ru", "en", "de"],
      capabilities: { translate: true },
    });

    const ctx = (
      provider: string,
      activeLocalModel: LocalModelInfo | null
    ): SettingsGatingContext => ({
      config: {
        active_provider: provider,
        local_backend: activeLocalModel?.id ?? "gigaam-v4-rnnt-int8",
      } as AppConfig,
      activeLocalModel,
    });

    const getSetting = (key: string): SettingDefinition => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === key);
      expect(setting, `missing setting ${key}`).toBeDefined();
      return setting!;
    };

    it("hides cloud-only Provider fields in local mode and shows them in cloud mode", () => {
      const localCtx = ctx("local", gigaam);
      const cloudCtx = ctx("groq", null);

      for (const key of cloudKeys) {
        const setting = getSetting(key);
        expect(setting.visibleWhen, `${key} has visibleWhen`).toBeDefined();
        expect(setting.visibleWhen!(localCtx), `${key} hidden in local mode`).toBe(false);
        expect(setting.visibleWhen!(cloudCtx), `${key} shown in cloud mode`).toBe(true);
      }

      // The Active source switcher itself is never hidden.
      const source = getSetting("active_provider");
      expect(source.visibleWhen).toBeUndefined();
    });

    it("disables translate_to_english when the active local model cannot translate", () => {
      const translate = getSetting("translate_to_english");

      expect(translate.disabledWhen!(ctx("local", gigaam))).toBe(true);
      expect(translate.getDisabledNoteKey!(ctx("local", gigaam))).toBe(
        "settings.localGating.translateUnsupported"
      );

      expect(translate.disabledWhen!(ctx("local", whisper))).toBe(false);
      expect(translate.getDisabledNoteKey!(ctx("local", whisper))).toBeUndefined();

      // Cloud mode behaves as before.
      expect(translate.disabledWhen!(ctx("groq", null))).toBe(false);
      expect(translate.getDisabledNoteKey!(ctx("groq", null))).toBeUndefined();
    });

    it("disables translate_to_english and language with a note when the local model is missing", () => {
      const missingCtx = ctx("local", null);
      const translate = getSetting("translate_to_english");
      const language = getSetting("language");

      expect(translate.disabledWhen!(missingCtx)).toBe(true);
      expect(translate.getDisabledNoteKey!(missingCtx)).toBe(
        "settings.localGating.localModelMissing"
      );
      expect(language.disabledWhen!(missingCtx)).toBe(true);
      expect(language.getDisabledNoteKey!(missingCtx)).toBe(
        "settings.localGating.localModelMissing"
      );
    });

    it("restricts language options to the active local model's languages", () => {
      const language = getSetting("language");
      const optionValues = (c: SettingsGatingContext) =>
        (language.getOptions?.(c) ?? []).map((o) => o.value);

      expect(language.disabledWhen!(ctx("local", gigaam))).toBe(false);
      expect(optionValues(ctx("local", gigaam))).toEqual(["auto", "ru", "en"]);

      expect(optionValues(ctx("local", whisper))).toEqual([
        "auto",
        "ru",
        "en",
        "de",
      ]);

      // Models with non-UI language codes still keep auto-detect.
      const exotic = installedModel({ languages: ["und"] });
      expect(optionValues(ctx("local", exotic))).toEqual(["auto"]);
    });

    it("keeps full language options and enabled controls in cloud mode", () => {
      const cloudCtx = ctx("groq", null);
      const language = getSetting("language");
      const options = language.getOptions?.(cloudCtx) ?? [];
      const values = options.map((o) => o.value);

      expect(language.disabledWhen!(cloudCtx)).toBe(false);
      expect(values).toContain("de");
      expect(values).toContain("fr");
      expect(values.length).toBeGreaterThan(5);
      // Calling getOptions with no context (existing tests/back-compat) also works.
      expect(language.getOptions?.()).toEqual(options);
    });
  });

  // ===========================================================================
  // Task 10: VAD single toggle writes both fields + legacy migration
  // ===========================================================================
  describe("Task 10: VAD single toggle", () => {
    it("reads OFF for legacy enabled=true/backend=none", () => {
      expect(resolveVadEnabled({ enabled: true, backend: "none" })).toBe(false);
      expect(resolveVadEnabled({ enabled: false, backend: "silero" })).toBe(false);
      expect(resolveVadEnabled({ enabled: false, backend: "none" })).toBe(false);
      expect(resolveVadEnabled(undefined)).toBe(false);
    });

    it("reads ON only when enabled and a non-none backend are stored", () => {
      expect(resolveVadEnabled({ enabled: true, backend: "threshold" })).toBe(true);
      expect(resolveVadEnabled({ enabled: true, backend: "silero" })).toBe(true);
    });

    it("ON always writes enabled=true + backend=silero; OFF writes enabled=false + none", () => {
      const base = { threshold: 0.5, onset_frames: 3, hangover_frames: 5, prefill_frames: 6 };
      expect(
        applyVadToggle({ ...base, enabled: true, backend: "none" }, true)
      ).toMatchObject({ enabled: true, backend: "silero" });
      expect(
        applyVadToggle({ ...base, enabled: false, backend: "threshold" }, true)
      ).toMatchObject({ enabled: true, backend: "silero" });
      expect(
        applyVadToggle({ ...base, enabled: true, backend: "silero" }, false)
      ).toMatchObject({ enabled: false, backend: "none" });
    });

    it("documents the VAD toggle as bundled Silero (not model-catalog gated)", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "vad.enabled");
      expect(setting?.descriptionKey).toBe("settings.vadToggleDesc");
      expect(en.settings.vadToggleDesc).toContain("bundled Silero");
      expect(ru.settings.vadToggleDesc).toContain("Silero");
    });
  });

  describe("Task 10: history_enabled and llm decisions", () => {
    it("history_enabled is a switch in History & Privacy", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "history_enabled");
      expect(setting).toBeDefined();
      expect(setting?.widgetType).toBe("switch");
      expect(setting?.section).toBe("History");
      expect(setting?.labelKey).toBe("settings.historyEnabled");
    });

    it("llm.provider remains a custom provider row inside Output", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "llm.provider");
      expect(setting?.section).toBe("Output");
      expect(setting?.customComponent).toBe("provider-select");
    });
  });

  describe("Task 15: llm.api_key copy matches real fallback behavior", () => {
    it("does not promise a main-key fallback for live post-processing", () => {
      const setting = SETTINGS_REGISTRY.find((s) => s.key === "llm.api_key");
      expect(setting).toBeDefined();
      expect(setting?.placeholder).not.toMatch(/leave empty to use main api key/i);
      expect(setting?.placeholder).toMatch(/required/i);
      expect(setting?.descriptionKey).toBe("settings.llmApiKeyDesc");
    });

    it("localized description explains live requirement and suggestions-only fallback", () => {
      const enDesc = resolveI18nKey("settings.llmApiKeyDesc", en);
      const ruDesc = resolveI18nKey("settings.llmApiKeyDesc", ru);
      expect(enDesc).toMatch(/required for LLM post-processing/i);
      expect(enDesc).toMatch(/suggestion/i);
      expect(enDesc).toMatch(/main transcription API key/i);
      expect(ruDesc).toMatch(/Обязателен/i);
      expect(ruDesc).toMatch(/подсказок/i);
      expect(ruDesc).toMatch(/основной API-ключ/i);
    });
  });
});

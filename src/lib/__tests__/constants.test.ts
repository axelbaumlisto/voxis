import { describe, it, expect, vi, beforeEach } from "vitest";
import {
  LANGUAGE_OPTIONS,
  BACKEND_OPTIONS,
  OVERLAY_POSITION_OPTIONS,
  WHISPER_MODEL_OPTIONS,
  LEARNING_MODE_OPTIONS,
  getHotkeyOptions,
  SelectOption,
} from "../constants";

/**
 * Helper to validate option array structure.
 */
function validateOptions(options: SelectOption[], name: string) {
  it(`${name} has valid structure`, () => {
    expect(Array.isArray(options)).toBe(true);
    expect(options.length).toBeGreaterThan(0);

    for (const option of options) {
      expect(option).toHaveProperty("label");
      expect(option).toHaveProperty("value");
      expect(typeof option.label).toBe("string");
      expect(typeof option.value).toBe("string");
      expect(option.label.length).toBeGreaterThan(0);
      expect(option.value.length).toBeGreaterThan(0);
    }
  });

  it(`${name} has unique values`, () => {
    const values = options.map((o) => o.value);
    const uniqueValues = new Set(values);
    expect(uniqueValues.size).toBe(values.length);
  });
}

describe("Constants Validation", () => {
  describe("LANGUAGE_OPTIONS", () => {
    validateOptions(LANGUAGE_OPTIONS, "LANGUAGE_OPTIONS");

    it("includes auto-detect option", () => {
      const autoOption = LANGUAGE_OPTIONS.find((o) => o.value === "auto");
      expect(autoOption).toBeDefined();
      expect(autoOption?.label).toBe("Auto-detect");
    });

    it("includes common languages", () => {
      const values = LANGUAGE_OPTIONS.map((o) => o.value);
      expect(values).toContain("en");
      expect(values).toContain("ru");
      expect(values).toContain("de");
      expect(values).toContain("fr");
    });
  });

  describe("BACKEND_OPTIONS", () => {
    validateOptions(BACKEND_OPTIONS, "BACKEND_OPTIONS");

    it("includes auto option", () => {
      const autoOption = BACKEND_OPTIONS.find((o) => o.value === "auto");
      expect(autoOption).toBeDefined();
    });

    it("includes platform-specific backends", () => {
      const values = BACKEND_OPTIONS.map((o) => o.value);
      expect(values).toContain("x11");
      expect(values).toContain("wayland");
    });
  });

  describe("OVERLAY_POSITION_OPTIONS", () => {
    validateOptions(OVERLAY_POSITION_OPTIONS, "OVERLAY_POSITION_OPTIONS");

    it("has 9 positions", () => {
      expect(OVERLAY_POSITION_OPTIONS.length).toBe(9);
    });

    it("includes corner positions", () => {
      const values = OVERLAY_POSITION_OPTIONS.map((o) => o.value);
      expect(values).toContain("bottom_left");
      expect(values).toContain("bottom_right");
      expect(values).toContain("top_left");
      expect(values).toContain("top_right");
    });

    it("includes center position", () => {
      const centerOption = OVERLAY_POSITION_OPTIONS.find(
        (o) => o.value === "center"
      );
      expect(centerOption).toBeDefined();
    });
  });

  describe("WHISPER_MODEL_OPTIONS", () => {
    validateOptions(WHISPER_MODEL_OPTIONS, "WHISPER_MODEL_OPTIONS");

    it("includes whisper models", () => {
      for (const option of WHISPER_MODEL_OPTIONS) {
        expect(option.value.toLowerCase()).toContain("whisper");
      }
    });
  });

  describe("LEARNING_MODE_OPTIONS", () => {
    validateOptions(LEARNING_MODE_OPTIONS, "LEARNING_MODE_OPTIONS");

    it("includes disabled option", () => {
      const disabledOption = LEARNING_MODE_OPTIONS.find(
        (o) => o.value === "disabled"
      );
      expect(disabledOption).toBeDefined();
    });

    it("includes auto option", () => {
      const autoOption = LEARNING_MODE_OPTIONS.find((o) => o.value === "auto");
      expect(autoOption).toBeDefined();
    });
  });

  describe("getHotkeyOptions (dynamic)", () => {
    // jsdom has an empty navigator.platform in test setup, so the default
    // host is treated as non-macOS; platform-aware tests override it below.

    it("returns an array of options", () => {
      const options = getHotkeyOptions();
      expect(Array.isArray(options)).toBe(true);
      expect(options.length).toBeGreaterThan(0);
    });

    it("all options have label and value", () => {
      const options = getHotkeyOptions();
      for (const option of options) {
        expect(option).toHaveProperty("label");
        expect(option).toHaveProperty("value");
        expect(typeof option.label).toBe("string");
        expect(typeof option.value).toBe("string");
      }
    });

    it("includes Command keys", () => {
      const options = getHotkeyOptions();
      const superL = options.find(o => o.value === "super_l");
      const superR = options.find(o => o.value === "super_r");

      expect(superL).toBeDefined();
      expect(superR).toBeDefined();
    });

    it("uses the shared display labels that match the status bar", () => {
      const options = getHotkeyOptions();

      const superL = options.find(o => o.value === "super_l");
      const altL = options.find(o => o.value === "alt_l");
      const ctrlR = options.find(o => o.value === "ctrl_r");

      // Same wording as status.formatHotkey so select and status bar agree.
      expect(superL?.label).toBe("Super (Left)");
      expect(altL?.label).toBe("Alt (Left)");
      expect(ctrlR?.label).toBe("Ctrl (Right)");
    });

    it("provides a localized labelKey for every option", () => {
      for (const option of getHotkeyOptions()) {
        expect(option.labelKey).toBe(`hotkeys.${option.value}`);
      }
    });

    it("uses Cmd labels and hotkeys.mac.* keys on macOS", () => {
      const original = navigator.platform;
      Object.defineProperty(navigator, "platform", {
        value: "MacIntel",
        configurable: true,
      });
      try {
        const options = getHotkeyOptions();
        const superL = options.find(o => o.value === "super_l");
        const superR = options.find(o => o.value === "super_r");
        const ctrlR = options.find(o => o.value === "ctrl_r");

        expect(superL?.label).toBe("Cmd (Left)");
        expect(superR?.label).toBe("Cmd (Right)");
        expect(superL?.labelKey).toBe("hotkeys.mac.super_l");
        expect(superR?.labelKey).toBe("hotkeys.mac.super_r");
        // Non-Super keys keep the shared platform-neutral keys.
        expect(ctrlR?.label).toBe("Ctrl (Right)");
        expect(ctrlR?.labelKey).toBe("hotkeys.ctrl_r");
      } finally {
        Object.defineProperty(navigator, "platform", {
          value: original,
          configurable: true,
        });
      }
    });

    it("includes function keys", () => {
      const options = getHotkeyOptions();
      const f12 = options.find(o => o.value === "f12");
      const f8 = options.find(o => o.value === "f8");

      expect(f12).toBeDefined();
      expect(f8).toBeDefined();
      expect(f12?.label).toBe("F12");
    });

    it("includes Ctrl and Alt keys", () => {
      const options = getHotkeyOptions();

      expect(options.find(o => o.value === "ctrl_l")).toBeDefined();
      expect(options.find(o => o.value === "ctrl_r")).toBeDefined();
      expect(options.find(o => o.value === "alt_l")).toBeDefined();
      expect(options.find(o => o.value === "alt_r")).toBeDefined();
    });
  });
});

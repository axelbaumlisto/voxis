import { describe, it, expect } from "vitest";
import {
  getStatusClass,
  getStatusText,
  getStatusIcon,
  formatHotkey,
  formatHotkeySimple,
  RecordingState,
  StatusInfo,
} from "../status";

describe("status.ts", () => {
  // ===========================================================================
  // getStatusClass Tests
  // ===========================================================================
  describe("getStatusClass", () => {
    it("returns 'error' when idle with error", () => {
      expect(getStatusClass("idle", "Something went wrong")).toBe("error");
    });

    it("prioritizes recording/transcribing over a stale error", () => {
      expect(getStatusClass("recording", "Error message")).toBe("recording");
      expect(getStatusClass("transcribing", "Failed")).toBe("transcribing");
    });

    it("returns state when no error", () => {
      expect(getStatusClass("idle", null)).toBe("idle");
      expect(getStatusClass("recording", null)).toBe("recording");
      expect(getStatusClass("transcribing", null)).toBe("transcribing");
    });
  });

  // ===========================================================================
  // getStatusText Tests
  // ===========================================================================
  describe("getStatusText", () => {
    it("shows sanitized error message without '! ' prefix", () => {
      const info: StatusInfo = { state: "idle", error: "! API Error", hotkey: "Ctrl (Right)" };
      expect(getStatusText(info)).toBe("API Error");
    });

    it("sanitizes paths in error detail", () => {
      const info: StatusInfo = {
        state: "idle",
        error: "failed to open /Users/alice/config.db",
        hotkey: "Ctrl",
      };
      expect(getStatusText(info)).not.toContain("/Users/alice");
      expect(getStatusText(info)).toContain("[path]");
    });

    it("localizes structured error details", () => {
      const info: StatusInfo = {
        state: "idle",
        error: { code: "cloud_401", detail: "Cloud API rejected the API key" },
        hotkey: "Ctrl",
      };
      expect(getStatusText(info)).toBe("Cloud API rejected the API key");
    });

    it("uses the shared localized error funnel when t is provided", () => {
      const t = ((key: string) =>
        key === "errors.cloud_401" ? "Localized cloud key error" : key) as unknown as Parameters<
        typeof getStatusText
      >[1];
      const info: StatusInfo = {
        state: "idle",
        error: { code: "cloud_401", detail: "Cloud API rejected the API key" },
        hotkey: "Ctrl",
      };
      expect(getStatusText(info, t)).toBe("Localized cloud key error");
    });

    it("prefers pre-resolved errorText so the status bar matches the error surface", () => {
      const info: StatusInfo = {
        state: "idle",
        error: { code: "missing_api_key", detail: "raw detail" },
        hotkey: "Ctrl",
        errorText: "API key not configured",
      };
      expect(getStatusText(info)).toBe("API key not configured");
    });

    it("shows recording message with hotkey", () => {
      const info: StatusInfo = { state: "recording", error: null, hotkey: "F12" };
      expect(getStatusText(info)).toBe("REC  Recording...  Release F12 to stop");
    });

    it("shows transcribing message", () => {
      const info: StatusInfo = { state: "transcribing", error: null, hotkey: "Ctrl" };
      expect(getStatusText(info)).toBe("Transcribing...  Please wait");
    });

    it("shows ready message with hotkey", () => {
      const info: StatusInfo = { state: "idle", error: null, hotkey: "Alt (Right)" };
      expect(getStatusText(info)).toBe("Ready  Press Alt (Right) to record");
    });

    it("recording/transcribing take precedence over error", () => {
      const recording: StatusInfo = { state: "recording", error: "Connection lost", hotkey: "F12" };
      expect(getStatusText(recording)).toContain("Recording");
      expect(getStatusText(recording)).not.toContain("Connection lost");

      const transcribing: StatusInfo = { state: "transcribing", error: "Connection lost", hotkey: "F12" };
      expect(getStatusText(transcribing)).toContain("Transcribing");
      expect(getStatusText(transcribing)).not.toContain("Connection lost");
    });
  });

  // ===========================================================================
  // getStatusIcon Tests
  // ===========================================================================
  describe("getStatusIcon", () => {
    it("returns a distinct cross for error (never '!')", () => {
      expect(getStatusIcon("idle", "error")).toBe("\u2715");
      expect(getStatusIcon("idle", "error")).not.toBe("!");
    });

    it("prioritizes recording/transcribing icons over error", () => {
      expect(getStatusIcon("recording", "error")).toBe("\u25CF");
      expect(getStatusIcon("transcribing", "error")).toBe("\u25D0");
    });

    it("returns filled circle for recording", () => {
      expect(getStatusIcon("recording", null)).toBe("\u25CF");
    });

    it("returns half circle for transcribing", () => {
      expect(getStatusIcon("transcribing", null)).toBe("\u25D0");
    });

    it("returns empty circle for idle", () => {
      expect(getStatusIcon("idle", null)).toBe("\u25CB");
    });
  });

  // ===========================================================================
  // formatHotkey Tests
  // ===========================================================================
  describe("formatHotkey", () => {
    it("formats right modifier", () => {
      expect(formatHotkey("ctrl_r")).toBe("Ctrl (Right)");
      expect(formatHotkey("alt_r")).toBe("Alt (Right)");
    });

    it("formats left modifier", () => {
      expect(formatHotkey("ctrl_l")).toBe("Ctrl (Left)");
      expect(formatHotkey("alt_l")).toBe("Alt (Left)");
    });

    it("formats ctrl", () => {
      expect(formatHotkey("ctrl")).toBe("Ctrl");
      expect(formatHotkey("CTRL")).toBe("Ctrl");
    });

    it("formats alt", () => {
      expect(formatHotkey("alt")).toBe("Alt");
      expect(formatHotkey("ALT")).toBe("Alt");
    });

    it("formats shift", () => {
      expect(formatHotkey("shift")).toBe("Shift");
      expect(formatHotkey("SHIFT")).toBe("Shift");
    });

    it("formats super", () => {
      expect(formatHotkey("super")).toBe("Super");
    });

    it("formats function keys", () => {
      expect(formatHotkey("f1")).toBe("F1");
      expect(formatHotkey("f12")).toBe("F12");
      expect(formatHotkey("F10")).toBe("F10");
    });

    it("handles mixed case", () => {
      expect(formatHotkey("Ctrl_R")).toBe("Ctrl (Right)");
      expect(formatHotkey("Alt_L")).toBe("Alt (Left)");
    });
  });

  // ===========================================================================
  // formatHotkeySimple Tests
  // ===========================================================================
  describe("formatHotkeySimple", () => {
    it("replaces underscores with plus", () => {
      expect(formatHotkeySimple("ctrl_r")).toBe("Ctrl+r");
    });

    it("capitalizes modifiers", () => {
      expect(formatHotkeySimple("ctrl")).toBe("Ctrl");
      expect(formatHotkeySimple("alt")).toBe("Alt");
      expect(formatHotkeySimple("shift")).toBe("Shift");
      expect(formatHotkeySimple("super")).toBe("Super");
    });

    it("handles multiple underscores", () => {
      expect(formatHotkeySimple("ctrl_shift_a")).toBe("Ctrl+Shift+a");
    });
  });

  // ===========================================================================
  // Type Tests
  // ===========================================================================
  describe("types", () => {
    it("RecordingState accepts valid values", () => {
      const states: RecordingState[] = ["idle", "recording", "transcribing"];
      expect(states.length).toBe(3);
    });

    it("StatusInfo has required fields", () => {
      const info: StatusInfo = {
        state: "idle",
        error: null,
        hotkey: "F12",
      };
      expect(info.state).toBe("idle");
      expect(info.error).toBeNull();
      expect(info.hotkey).toBe("F12");
    });
  });
});

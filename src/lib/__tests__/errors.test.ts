import { describe, it, expect } from "vitest";
import {
  APP_ERROR_CODES,
  describeError,
  getErrorMessage,
  normalizeError,
  parseAppError,
  sanitizeErrorDetail,
  shouldOpenSettings,
} from "../errors";
import en from "../../i18n/locales/en.json";
import ru from "../../i18n/locales/ru.json";

describe("getErrorMessage", () => {
  it("extracts message from Error instance", () => {
    const error = new Error("Something went wrong");
    expect(getErrorMessage(error)).toBe("Something went wrong");
  });

  it("returns string as-is", () => {
    expect(getErrorMessage("Direct error string")).toBe("Direct error string");
  });

  it("converts number to string", () => {
    expect(getErrorMessage(404)).toBe("404");
  });

  it("converts null to string", () => {
    expect(getErrorMessage(null)).toBe("null");
  });

  it("converts undefined to string", () => {
    expect(getErrorMessage(undefined)).toBe("undefined");
  });

  it("converts object to string", () => {
    const obj = { code: 500, message: "Server error" };
    expect(getErrorMessage(obj)).toBe("[object Object]");
  });

  it("handles TypeError", () => {
    const error = new TypeError("Cannot read property");
    expect(getErrorMessage(error)).toBe("Cannot read property");
  });

  it("handles RangeError", () => {
    const error = new RangeError("Value out of range");
    expect(getErrorMessage(error)).toBe("Value out of range");
  });

  it("handles empty string", () => {
    expect(getErrorMessage("")).toBe("");
  });

  it("handles boolean", () => {
    expect(getErrorMessage(false)).toBe("false");
    expect(getErrorMessage(true)).toBe("true");
  });
});

describe("structured error payload parsing", () => {
  it("parses the { code, detail } wire shape and sanitizes detail", () => {
    const err = parseAppError({
      code: "diagnostics_export",
      detail: "! ! failed to write /Users/alice/config/diagnostics",
    });
    expect(err.code).toBe("diagnostics_export");
    expect(err.detail).toBe("failed to write [path]");
  });

  it("parses JSON-encoded command rejection strings", () => {
    const raw = JSON.stringify({
      code: "config_validation",
      detail: "retention_limit: must be at least 1",
    });
    const err = parseAppError(raw);
    expect(err.code).toBe("config_validation");
    expect(err.detail).toBe("retention_limit: must be at least 1");
    expect(getErrorMessage(raw)).toBe("retention_limit: must be at least 1");
  });

  it("normalizes legacy { code, message } payloads", () => {
    const err = parseAppError({ code: "sha_mismatch", message: "bad file" });
    expect(err).toEqual({ code: "sha_mismatch", detail: "bad file" });
  });

  it("maps legacy plain strings to unknown without prefix noise", () => {
    expect(parseAppError("! ! plain failure")).toEqual({
      code: "unknown",
      detail: "plain failure",
    });
  });
});

describe("sanitizeErrorDetail", () => {
  it("strips duplicate prefixes and bang noise", () => {
    expect(
      sanitizeErrorDetail("! ! Transcription failed: Transcription failed: boom")
    ).toBe("boom");
  });

  it("redacts absolute paths and secrets", () => {
    const out = sanitizeErrorDetail(
      "read /Users/alice/.config/voxis.db, C:\\Users\\bob\\voxis.db with gsk_SECRET_123"
    );
    expect(out).not.toContain("alice");
    expect(out).not.toContain("bob");
    expect(out).not.toContain("gsk_SECRET_123");
    expect(out).toContain("[path]");
    expect(out).toContain("[redacted]");
  });

  it("redacts punctuation-wrapped paths and secrets like the Rust sanitizer", () => {
    expect(
      sanitizeErrorDetail("path (/Users/alice/config.db); secret 'gsk_SECRET_123',")
    ).toBe("path [path] secret [redacted]");
  });

  it("redacts key/value secrets and tokens like the Rust sanitizer", () => {
    const out = sanitizeErrorDetail(
      "Authorization token=abc123 api_key=key123 apikey=k2 password=pw secret=s1"
    );
    for (const secret of ["abc123", "key123", "k2", "pw", "s1"]) {
      expect(out).not.toContain(secret);
    }
    expect(out).toContain("[redacted]");
  });

  it("caps very long details", () => {
    const out = sanitizeErrorDetail("x".repeat(500));
    expect(out.length).toBeLessThanOrEqual(301);
    expect(out.endsWith("…")).toBe(true);
  });

  it("keeps relative filenames and normal prose", () => {
    expect(sanitizeErrorDetail("sha256 mismatch for 'encoder.onnx'")).toBe(
      "sha256 mismatch for 'encoder.onnx'"
    );
  });
});

describe("describeError i18n mapping", () => {
  const t = ((key: string) => {
    const parts = key.split(".");
    let current: unknown = en;
    for (const part of parts) {
      if (current && typeof current === "object" && part in current) {
        current = (current as Record<string, unknown>)[part];
      } else {
        return key;
      }
    }
    return typeof current === "string" ? current : key;
  }) as unknown as Parameters<typeof describeError>[0];

  it("maps each known code to a localized phrase", () => {
    for (const code of APP_ERROR_CODES) {
      const described = describeError(t, { code, detail: "fallback detail" });
      expect(described.text, `missing translation for ${code}`).toBeTruthy();
      expect(described.text, `untranslated ${code}`).not.toBe(`errors.${code}`);
      const ruLoc = (ru.errors as Record<string, string>)[code];
      const enLoc = (en.errors as Record<string, string>)[code];
      expect(enLoc, `en missing ${code}`).toBeTruthy();
      expect(ruLoc, `ru missing ${code}`).toBeTruthy();
      expect(ruLoc, `ru untranslated ${code}`).not.toBe(enLoc);
    }
  });

  it("falls back to the local-model i18n table for local command codes", () => {
    const described = describeError(t, {
      code: "catalog_unavailable",
      detail: "remote catalog is not configured",
    });
    expect(described.text).toBe(en.settings.localModels.errors.catalog_unavailable);
  });

  it("uses the generic localized fallback for unknown structured codes", () => {
    const described = describeError(t, {
      code: "future_code",
      detail: "raw serde error at /tmp/file",
    });
    expect(described.text).toBe(en.errors.unknown);
    expect(described.text).not.toContain("serde");
    expect(described.text).not.toContain("[path]");
    expect(described.detail).toBe("raw serde error at [path]");
  });

  it("keeps sanitized detail for legacy plain strings", () => {
    expect(describeError(t, "plain failure").text).toBe("plain failure");
  });

  it("maps missing-api-key/local-model to the Open Settings action", () => {
    expect(shouldOpenSettings("missing_api_key")).toBe(true);
    expect(shouldOpenSettings("missing_local_model")).toBe(true);
    expect(shouldOpenSettings("no_audio_device")).toBe(false);
    expect(shouldOpenSettings("cloud_401")).toBe(false);
  });

  it("normalizeError keeps structured payloads and stringifies unstructured errors", () => {
    expect(normalizeError({ code: "cloud_401", detail: "bad key" })).toEqual({
      code: "cloud_401",
      detail: "bad key",
    });
    expect(normalizeError("! ! plain failure")).toBe("plain failure");
    expect(normalizeError(new Error("boom"))).toBe("boom");
  });
});

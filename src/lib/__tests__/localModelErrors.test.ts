import { describe, it, expect } from "vitest";
import en from "../../i18n/locales/en.json";
import ru from "../../i18n/locales/ru.json";
import {
  LOCAL_MODEL_ERROR_CODES,
  brokenReasonText,
  localModelErrorText,
} from "../localModelErrors";

function getErrorText(
  locale: Record<string, unknown>,
  code: string
): string | undefined {
  const errors = (
    (locale.settings as Record<string, unknown>).localModels as Record<
      string,
      unknown
    >
  ).errors as Record<string, unknown>;
  const value = errors[code];
  return typeof value === "string" ? value : undefined;
}

describe("local model error codes i18n parity", () => {
  it("has an en and ru phrase for every known code", () => {
    for (const code of LOCAL_MODEL_ERROR_CODES) {
      const enText = getErrorText(en as Record<string, unknown>, code);
      const ruText = getErrorText(ru as Record<string, unknown>, code);
      expect(enText, `en missing ${code}`).toBeTruthy();
      expect(ruText, `ru missing ${code}`).toBeTruthy();
      expect(ruText, `ru not translated for ${code}`).not.toBe(enText);
    }
  });

  it("keeps the errors table free of codes absent from LOCAL_MODEL_ERROR_CODES", () => {
    const errors = (
      (en.settings.localModels as Record<string, unknown>).errors as Record<
        string,
        unknown
      >
    );
    expect(Object.keys(errors).sort()).toEqual(
      [...LOCAL_MODEL_ERROR_CODES].sort()
    );
  });
});

// Minimal TFunction stand-in backed by the English locale, mirroring the
// real i18next behavior of returning the key when a translation is missing.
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
}) as unknown as Parameters<typeof localModelErrorText>[0];

describe("localModelErrorText", () => {
  it("prefers the localized phrase for a known code over the English message", () => {
    expect(
      localModelErrorText(t, {
        code: "sha_mismatch",
        message: "sha256 mismatch for 'encoder.onnx'",
      })
    ).toBe(en.settings.localModels.errors.sha_mismatch);
  });

  it("falls back to the generic localized message for an unknown code", () => {
    expect(
      localModelErrorText(t, {
        code: "some_future_code",
        message: "detail from backend",
      })
    ).toBe(en.errors.unknown);
  });

  it("falls back to plain strings and Error instances", () => {
    expect(localModelErrorText(t, "legacy string error")).toBe(
      "legacy string error"
    );
    expect(localModelErrorText(t, new Error("dialog unavailable"))).toBe(
      "dialog unavailable"
    );
  });
});

describe("brokenReasonText", () => {
  it("localizes a structured reason_code without parsing raw detail", () => {
    expect(
      brokenReasonText(
        t,
        "invalid_manifest",
        "invalid manifest JSON: key must be a string at line 1 column 3"
      )
    ).toBe(en.settings.localModels.errors.invalid_manifest);
    expect(
      brokenReasonText(
        t,
        "missing_file",
        "file 'encoder.onnx' is not a regular file"
      )
    ).toBe(en.settings.localModels.errors.missing_file);
    expect(
      brokenReasonText(t, "unsupported_architecture", "unsupported architecture 'ctc'")
    ).toBe(en.settings.localModels.errors.unsupported_architecture);
  });

  it("falls back to sanitized detail for an unknown reason_code", () => {
    expect(
      brokenReasonText(
        t,
        "some_future_code",
        "failed to read /Users/alice/.config/voxis/models/x/manifest.json"
      )
    ).toBe("failed to read [path]");
    expect(
      brokenReasonText(t, "some_future_code", "request failed api_key=secret")
    ).toBe("request failed [redacted]");
  });
});

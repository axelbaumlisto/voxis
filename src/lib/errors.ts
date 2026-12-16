import type { TFunction } from "i18next";

/**
 * Structured error wire payload `{ code, detail }` shared by the Tauri `error`
 * event and command rejections (command strings may carry the JSON-encoded
 * form; local-model errors use the older `{ code, message }` shape and are
 * normalized here too).
 */
export interface AppErrorPayload {
  code: string;
  detail: string;
}

/** Stable error codes mirrored by the `errors.*` i18n tables. */
export const APP_ERROR_CODES = [
  "missing_api_key",
  "missing_local_model",
  "local_broken_model",
  "cloud_401",
  "missing_model",
  "no_audio_device",
  "microphone_permission",
  "config_validation",
  "diagnostics_export",
  "import_failed",
  "catalog_error",
  "transcription_failed",
  "transcription_too_large",
  "recording_interrupted",
  "no_speech",
  "unknown",
] as const;

export type AppErrorCode = (typeof APP_ERROR_CODES)[number];

const ABS_PATH_RE =
  /(?:file:\/\/\S+|\b[A-Za-z]:[\\/][^\s"'`<>()]*|~\/[^\s"'`<>()]+|(?<![\w:/])\/(?![\s/])[^\s"'`<>()]+)/g;

const SECRET_RE = /\b(?:gsk_[A-Za-z0-9_-]+|sk-[A-Za-z0-9_-]+)\b/g;

/**
 * Sanitize an error detail before it reaches the UI: strip leading `!` noise,
 * collapse duplicate `Transcription failed:` prefixes, redact absolute OS
 * paths and secret-shaped tokens, collapse whitespace, and cap the length.
 */
export function sanitizeErrorDetail(input: string): string {
  let text = input.replace(/\s+/g, " ").trim();
  let prev: string;
  do {
    prev = text;
    text = text.replace(/^[!\s]+/, "").trim();
    text = text.replace(/^(?:transcription failed:\s*)+/i, "").trim();
  } while (text !== prev);

  text = text.replace(ABS_PATH_RE, "[path]");
  text = text.replace(SECRET_RE, "[redacted]");
  if (text.length > 300) {
    text = `${text.slice(0, 300)}…`;
  }
  return text;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function readWireError(value: unknown): AppErrorPayload | null {
  if (!isRecord(value)) return null;
  const code = value.code;
  if (typeof code !== "string" || code.length === 0) return null;
  const rawDetail =
    typeof value.detail === "string"
      ? value.detail
      : typeof value.message === "string"
        ? value.message
        : "";
  return { code, detail: sanitizeErrorDetail(rawDetail) };
}

function parseStructuredString(input: string): AppErrorPayload | null {
  const trimmed = input.trim();
  if (!trimmed.startsWith("{") || !trimmed.endsWith("}")) return null;
  try {
    return readWireError(JSON.parse(trimmed));
  } catch {
    return null;
  }
}

/** Parse any rejection/event payload into a structured `{ code, detail }`. */
export function parseAppError(err: unknown): AppErrorPayload {
  if (err instanceof Error) {
    const parsed = parseStructuredString(err.message);
    if (parsed) return parsed;
    return { code: "unknown", detail: sanitizeErrorDetail(err.message) };
  }
  if (typeof err === "string") {
    const parsed = parseStructuredString(err);
    if (parsed) return parsed;
    return { code: "unknown", detail: sanitizeErrorDetail(err) };
  }
  const structured = readWireError(err);
  if (structured) return structured;
  return { code: "unknown", detail: sanitizeErrorDetail(String(err)) };
}

/**
 * Normalize an incoming error while preserving the legacy plain-string shape
 * for unstructured errors (existing hooks/tests compare those strings).
 */
export function normalizeError(err: unknown): string | AppErrorPayload {
  if (typeof err === "string") {
    return parseStructuredString(err) ?? sanitizeErrorDetail(err);
  }
  if (err instanceof Error) {
    return parseStructuredString(err.message) ?? sanitizeErrorDetail(err.message);
  }
  const structured = readWireError(err);
  if (structured) return structured;
  return String(err);
}

/**
 * Extract a sanitized human-readable message from unknown error type.
 * Handles structured payloads (object or JSON string), Error instances,
 * strings, and other types uniformly.
 */
export function getErrorMessage(err: unknown): string {
  if (err instanceof Error) {
    const parsed = parseStructuredString(err.message);
    return parsed ? parsed.detail : sanitizeErrorDetail(err.message);
  }
  if (typeof err === "string") {
    const parsed = parseStructuredString(err);
    return parsed ? parsed.detail : sanitizeErrorDetail(err);
  }
  const structured = readWireError(err);
  if (structured) return structured.detail;
  return String(err);
}

/**
 * Localize a structured error using `errors.<code>` (with the existing
 * `settings.localModels.errors.<code>` table as a fallback for local-model
 * command codes). Unknown structured codes fall back to the generic localized
 * `errors.unknown` text (never raw OS/serde detail); legacy unstructured strings
 * keep their sanitized detail for backwards compatibility.
 */
export function describeError(
  t: TFunction,
  err: unknown
): AppErrorPayload & { text: string } {
  const payload = parseAppError(err);
  if (payload.code !== "unknown") {
    const key = `errors.${payload.code}`;
    const translated = t(key);
    if (translated && translated !== key) {
      return { ...payload, text: translated };
    }
    const localKey = `settings.localModels.errors.${payload.code}`;
    const localTranslated = t(localKey);
    if (localTranslated && localTranslated !== localKey) {
      return { ...payload, text: localTranslated };
    }
    const generic = t("errors.unknown");
    return {
      ...payload,
      text: generic && generic !== "errors.unknown" ? generic : "Something went wrong",
    };
  }
  return {
    ...payload,
    text: payload.detail || t("errors.unknown") || "Something went wrong",
  };
}

/** Typed error actions available in the single error surface. */
export function errorAction(code: string): "open_settings" | null {
  return code === "missing_api_key" || code === "missing_local_model"
    ? "open_settings"
    : null;
}

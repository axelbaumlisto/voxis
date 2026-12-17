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

const TOKEN_TRIM_RE = /^[()[\]<>"',;:]+|[()[\]<>"',;:]+$/g;

/** Mirror Rust `error.rs::is_absolute_path` (token-based, no lookbehind). */
function isAbsolutePath(token: string): boolean {
  if (token.startsWith("file://") || token.startsWith("~/")) return true;
  if (token.startsWith("/") && !token.startsWith("//") && token.length > 1) {
    return true;
  }
  return (
    token.length >= 3 &&
    /[A-Za-z]/.test(token[0]) &&
    token[1] === ":" &&
    (token[2] === "\\" || token[2] === "/")
  );
}

/** Mirror Rust `error.rs::looks_secret` (token-based, no lookbehind). */
function looksSecret(token: string): boolean {
  const lower = token.toLowerCase();
  return (
    lower.startsWith("gsk_") ||
    lower.startsWith("sk-") ||
    lower.includes("api_key=") ||
    lower.includes("apikey=") ||
    lower.includes("token=") ||
    lower.includes("password=") ||
    lower.includes("secret=")
  );
}

function sanitizeToken(token: string): string {
  const trimmed = token.replace(TOKEN_TRIM_RE, "");
  if (isAbsolutePath(token) || isAbsolutePath(trimmed)) return "[path]";
  if (looksSecret(token) || looksSecret(trimmed)) return "[redacted]";
  return token;
}

/**
 * Sanitize an error detail before it reaches the UI. Mirrors the Rust
 * `sanitize_detail` rules: strip leading `!` noise and duplicate
 * `Transcription failed:` prefixes, collapse whitespace, redact absolute OS
 * paths and secret-shaped tokens (`gsk_`, `sk-`, `api_key=`, `apikey=`,
 * `token=`, `password=`, `secret=`), and cap the length.
 */
export function sanitizeErrorDetail(input: string): string {
  let text = input.trim();
  for (;;) {
    const trimmed = text.trimStart();
    const withoutBang = trimmed.replace(/^!+/, "").trimStart();
    if (withoutBang.length !== trimmed.length) {
      text = withoutBang;
      continue;
    }
    if (trimmed.toLowerCase().startsWith("transcription failed:")) {
      text = trimmed.slice("transcription failed:".length).trimStart();
      continue;
    }
    if (trimmed.length !== text.length) {
      text = trimmed;
      continue;
    }
    break;
  }

  const joined = text
    .split(/\s+/)
    .filter((token) => token.length > 0)
    .map(sanitizeToken)
    .join(" ");
  const chars = Array.from(joined);
  return chars.length > 300 ? `${chars.slice(0, 300).join("")}…` : joined;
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

/**
 * Single decoder for any rejection/event payload: structured `{ code, detail }`
 * objects or JSON strings, legacy `{ code, message }` payloads, `Error`
 * instances, and plain values. Always returns a sanitized `{ code, detail }`.
 */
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
 * Legacy adapter for hooks that store unstructured errors as plain strings:
 * structured payloads stay structured, unstructured errors become sanitized
 * detail strings.
 */
export function normalizeError(err: unknown): string | AppErrorPayload {
  const payload = parseAppError(err);
  return payload.code === "unknown" ? payload.detail : payload;
}

/** Extract a sanitized human-readable message from any error value. */
export function getErrorMessage(err: unknown): string {
  return parseAppError(err).detail;
}

export function translationOrNull(
  t: TFunction,
  key: string
): string | null {
  const translated = t(key);
  return translated && translated !== key ? translated : null;
}

/**
 * Single localization funnel for structured errors: `errors.<code>` first,
 * then `settings.localModels.errors.<code>` for local-model command codes,
 * then the generic localized `errors.unknown` text (never raw OS/serde
 * detail). Legacy unstructured strings keep their sanitized detail.
 */
export function describeError(
  t: TFunction,
  err: unknown
): AppErrorPayload & { text: string } {
  const payload = parseAppError(err);
  if (payload.code !== "unknown") {
    const translated =
      translationOrNull(t, `errors.${payload.code}`) ??
      translationOrNull(t, `settings.localModels.errors.${payload.code}`);
    if (translated) {
      return { ...payload, text: translated };
    }
    return {
      ...payload,
      text:
        translationOrNull(t, "errors.unknown") ?? "Something went wrong",
    };
  }
  return {
    ...payload,
    text:
      payload.detail ||
      translationOrNull(t, "errors.unknown") ||
      "Something went wrong",
  };
}

/** Whether an error code's remediation is opening Settings. */
export function shouldOpenSettings(code: string): boolean {
  return code === "missing_api_key" || code === "missing_local_model";
}

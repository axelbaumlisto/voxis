import type { TFunction } from "i18next";
import { sanitizeErrorDetail } from "./errors";

/**
 * Stable error codes returned by `local_model_*` Tauri commands
 * (`LocalModelError { code, message }`). Kept in sync with
 * `StoreError::code`, `ManifestError::code`, `HostError::code`,
 * `EngineError::code` and the command-level codes in
 * `src-tauri/src/commands/local_models.rs`.
 *
 * Every entry must have a `settings.localModels.errors.<code>` string in both
 * `en.json` and `ru.json` (guarded by `localModelErrors.test.ts`).
 */
export const LOCAL_MODEL_ERROR_CODES = [
  "id_taken",
  "already_downloading",
  "sha_mismatch",
  "size_mismatch",
  "missing_file",
  "missing_url",
  "not_enough_space",
  "insecure_url",
  "invalid_manifest",
  "invalid_model_id",
  "unsupported_architecture",
  "feature_dim_mismatch",
  "not_found",
  "not_installed",
  "busy",
  "cancelled",
  "io",
  "http",
  "verify_failed",
  "import_too_deep",
  "catalog_unavailable",
  "catalog_sha_mismatch",
  "invalid_model",
  "invalid_input",
  "engine",
  "engine_load",
  "audio_too_long",
  "timeout",
  "config_error",
  "internal",
] as const;

export type LocalModelErrorCode = (typeof LOCAL_MODEL_ERROR_CODES)[number];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

/**
 * Resolve a local-model error to a user-facing, localized string.
 *
 * Backend commands reject with `LocalModelError { code, message }` (or the
 * unified `{ code, detail }` shape). When the code has a translation under
 * `settings.localModels.errors.<code>` that phrase is returned; otherwise
 * (unknown code, plain `Error`, string, or any other rejection value) we fall
 * back to the sanitized backend detail/message.
 */
export function localModelErrorText(t: TFunction, err: unknown): string {
  if (isRecord(err)) {
    const code = err.code;
    const detail =
      typeof err.detail === "string"
        ? err.detail
        : typeof err.message === "string"
          ? err.message
          : undefined;
    if (typeof code === "string" && code.length > 0) {
      const key = `settings.localModels.errors.${code}`;
      const translated = t(key);
      if (translated && translated !== key) {
        return translated;
      }
    }
    if (typeof detail === "string" && detail.length > 0) {
      return sanitizeErrorDetail(detail);
    }
  }
  if (err instanceof Error) return sanitizeErrorDetail(err.message);
  if (typeof err === "string") return sanitizeErrorDetail(err);
  return sanitizeErrorDetail(String(err));
}

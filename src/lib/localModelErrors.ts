import type { TFunction } from "i18next";
import { describeError, sanitizeErrorDetail } from "./errors";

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
  "catalog_id_reserved",
  "path_not_found",
  "not_a_directory",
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
  "catalog_not_configured",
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

/**
 * Resolve a local-model error through the shared error localization funnel
 * (`describeError`): `errors.<code>` then `settings.localModels.errors.<code>`,
 * with the sanitized backend detail as the fallback for unstructured errors.
 */
export function localModelErrorText(t: TFunction, err: unknown): string {
  return describeError(t, err).text;
}

/**
 * Translate the backend's `Broken { reason }` detail into human localized copy.
 *
 * Residual debt: the store's reasons are English parser/verifier strings
 * (including raw serde JSON errors from untrusted manifests). Known classes map
 * to the same error table as command rejections; anything unknown is sanitized
 * (no paths/secrets) and shown as a fallback. Moving classification into Rust
 * (a structured reason code) is tracked as a follow-up.
 */
export function brokenReasonText(t: TFunction, reason: string): string {
  const text = reason.trim();
  if (
    /^invalid manifest JSON:/i.test(text) ||
    /^invalid JSON:/i.test(text) ||
    /^unsupported manifest schema/i.test(text) ||
    /^unsupported engine /i.test(text) ||
    /^invalid (?:path|sha256|size|url|model id|config)/i.test(text) ||
    /^config entry /i.test(text) ||
    /^languages must not be empty/i.test(text) ||
    /^runtime\./i.test(text) ||
    /^bundled catalog is invalid/i.test(text) ||
    /^failed to read manifest/i.test(text)
  ) {
    return t("settings.localModels.errors.invalid_manifest");
  }
  if (/^unsupported architecture/i.test(text)) {
    return t("settings.localModels.errors.unsupported_architecture");
  }
  if (/^unsupported runtime\.provider/i.test(text)) {
    return t("settings.localModels.errors.invalid_manifest");
  }
  if (
    /^missing file /i.test(text) ||
    /is not a regular file/i.test(text)
  ) {
    return t("settings.localModels.errors.missing_file");
  }
  if (/^sha256 mismatch/i.test(text)) {
    return t("settings.localModels.errors.sha_mismatch");
  }
  if (/size mismatch/i.test(text)) {
    return t("settings.localModels.errors.size_mismatch");
  }
  if (/manifest id .* does not match folder/i.test(text)) {
    return t("settings.localModels.errors.invalid_model");
  }
  return sanitizeErrorDetail(text);
}

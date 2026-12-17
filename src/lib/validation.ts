import { LlmProvider } from "./commands";
import { validateProviderUrl, validateProviderForm } from "./providerValidation";

/**
 * Backward-compatible alias for provider URL validation.
 */
export function isValidApiUrl(url: string): boolean {
  return validateProviderUrl(url);
}

/**
 * Backward-compatible wrapper for provider validation with snake_case fields.
 */
export function validateProvider(provider: Partial<LlmProvider>): string[] {
  return validateProviderForm({
    name: provider.name ?? "",
    apiUrl: provider.api_url ?? "",
    models: provider.models ?? [],
  });
}

// =============================================================================
// Numeric settings validation (client-side parity with Rust `validate_config`)
// =============================================================================

/**
 * Range constraint for an integer settings field. Mirrors the server-side
 * ranges in `crates/voxis-core/src/config/validation.rs` (parity guarded by
 * `settingsRegistry.test.ts`).
 * - `allowZero` keeps `0` as a valid "disabled" sentinel even when below `min`.
 * - `signed` allows negative values (e.g. `overlay.margin`).
 * - `wideBounds` uses friendly too-large/too-small copy instead of exposing a
 *   technical upper bound (e.g. `retention_limit`'s u32 ceiling).
 */
export interface NumericRule {
  min?: number;
  max?: number;
  allowZero?: boolean;
  signed?: boolean;
  wideBounds?: boolean;
}

export type NumericErrorCode = "invalid" | "range" | "too_small" | "too_large";

/**
 * True when `raw` is an acceptable numeric-input prefix: digits only, with an
 * optional leading `-` for signed fields. Empty / lone `-` are valid transient
 * editing states (validated as `invalid` until completed).
 */
export function isNumericInputAllowed(raw: string, signed = false): boolean {
  return (signed ? /^-?\d*$/ : /^\d*$/).test(raw);
}

/** Parse a pure integer string; returns null for blank / non-integer input. */
export function parseNumericInput(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^-?\d+$/.test(trimmed)) return null;
  const value = Number(trimmed);
  return Number.isSafeInteger(value) ? value : null;
}

/** Validate a parsed integer against a rule. */
export function validateNumericValue(
  value: number,
  rule: NumericRule
): NumericErrorCode | null {
  if (!Number.isSafeInteger(value)) return "invalid";
  if (rule.allowZero && value === 0) return null;
  const belowMin = rule.min !== undefined && value < rule.min;
  const aboveMax = rule.max !== undefined && value > rule.max;
  if (!belowMin && !aboveMax) return null;
  if (rule.wideBounds) {
    return aboveMax ? "too_large" : "too_small";
  }
  return "range";
}

/** Clamp a parsed integer into the rule's allowed bounds. */
export function clampNumericValue(value: number, rule: NumericRule): number {
  if (rule.allowZero && value === 0) return 0;
  let clamped = value;
  if (rule.min !== undefined && clamped < rule.min) clamped = rule.min;
  if (rule.max !== undefined && clamped > rule.max) clamped = rule.max;
  return clamped;
}

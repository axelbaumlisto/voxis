/**
 * Settings snapshot fixtures built on the shared Tauri IPC mock harness.
 *
 * `installSettingsMock` is a thin Settings-snapshot adapter over
 * `installTauriMock` (from `e2e/helpers/tauriMock.ts`): it seeds the locale
 * for deterministic i18n before first paint and uses the shared baseline
 * config + local-model catalog. No external Tauri binary is required: the real
 * React app runs against `window.__TAURI_INTERNALS__`.
 */
import type { Page } from "@playwright/test";
import { installTauriMock, makeSettingsConfig } from "../helpers/tauriMock";

export { makeSettingsConfig };

export type SnapshotLocale = "en" | "ru";

export interface SettingsMockOptions {
  locale: SnapshotLocale;
  config: Record<string, unknown>;
  models?: Record<string, unknown>[];
}

/** Installed local models used for the Local-provider snapshot state. */
export const SNAPSHOT_LOCAL_MODELS = [
  {
    id: "whisper-large-v3-turbo",
    name: "Whisper Large v3 Turbo",
    size_bytes: 1_040_000_000,
    license: "MIT",
    languages: ["en", "ru", "de", "fr", "es"],
    capabilities: { translate: true },
    status: {
      status: "installed",
      path: "/models/whisper-large-v3-turbo",
      size: 1_040_000_000,
      verified: true,
    },
    is_active: true,
    is_builtin: true,
    in_catalog: true,
    update_available: false,
  },
  {
    id: "gigaam-v4-rnnt-int8",
    name: "GigaAM v4 RNNT int8",
    size_bytes: 247_000_000,
    license: "MIT",
    languages: ["ru", "en"],
    capabilities: { translate: false },
    status: {
      status: "installed",
      path: "/models/gigaam-v4-rnnt-int8",
      size: 247_000_000,
      verified: true,
    },
    is_active: false,
    is_builtin: true,
    in_catalog: true,
    update_available: false,
  },
];

/**
 * Install the Settings snapshot mock before the page loads. Locale is seeded
 * in localStorage so i18next resolves the requested language deterministically
 * before first paint.
 */
export async function installSettingsMock(
  page: Page,
  options: SettingsMockOptions
): Promise<void> {
  await installTauriMock(page, {
    config: options.config,
    models: options.models ?? [],
    locale: options.locale,
  });
}

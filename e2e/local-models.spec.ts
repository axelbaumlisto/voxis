import { test, expect, type Page } from "@playwright/test";
import { addTauriMockEssentials } from "./helpers/tauriMock";

/**
 * E2E coverage for the Settings → Provider local-models UI (PLAN §4.10).
 *
 * The real React app is mounted with mocked Tauri IPC. The mock keeps mutable
 * config + model catalog state so install/select/remove flows refresh
 * deterministically, and records every invoke() so tests can assert which
 * backend commands were issued with which arguments.
 */

interface MockModel {
  id: string;
  name: string;
  size_bytes: number;
  license: string;
  languages: string[];
  capabilities: { translate: boolean };
  status:
    | { status: "not_installed" }
    | { status: "installed"; path: string; size: number; verified: boolean }
    | { status: "broken"; reason_code: string; reason: string }
    | { status: "downloading"; bytes: number; total: number };
  is_active: boolean;
  is_builtin: boolean;
  update_available: boolean;
}

type InstallBehavior = "installed" | "cancelled";

interface MockOptions {
  config: Record<string, unknown>;
  models: MockModel[];
  installBehavior?: InstallBehavior;
  installDelayMs?: number;
}

function makeConfig(overrides: Record<string, unknown> = {}) {
  return {
    api_key: "test-api-key",
    model: "whisper-large-v3",
    language: "auto",
    hotkey: "alt_r",
    auto_type: true,
    auto_enter: false,
    typing_delay: 10,
    notifications: true,
    backend: "cloud",
    debug: false,
    audio_device: "default",
    history_enabled: true,
    history_days: 30,
    active_provider: "groq",
    cloud_provider: "groq",
    local_backend: "faster-whisper",
    text_processing: true,
    paste_shortcuts: "ctrl_shift_v",
    vad: { enabled: false, threshold: 0.5 },
    overlay: {
      enabled: true,
      position: "bottom_right",
      size: "medium",
      margin: 20,
      audio_boost: 1.0,
    },
    llm: {
      enabled: false,
      provider: "groq",
      api_url: "",
      api_key: "",
      model: "llama-3.1-8b-instant",
      prompt: "",
    },
    dictionary: {
      path: "",
      learning_mode: "disabled",
      learning_threshold: 3,
    },
    ...overrides,
  };
}

const gigaamNotInstalled: MockModel = {
  id: "gigaam-v4-rnnt-int8",
  name: "GigaAM v4 RNNT int8",
  size_bytes: 247_000_000,
  license: "MIT",
  languages: ["ru", "en"],
  capabilities: { translate: false },
  status: { status: "not_installed" },
  is_active: false,
  is_builtin: true,
  update_available: false,
};

const gigaamInstalled: MockModel = {
  ...gigaamNotInstalled,
  status: {
    status: "installed",
    path: "/models/gigaam-v4-rnnt-int8",
    size: 247_000_000,
    verified: true,
  },
};

const whisperInstalledActive: MockModel = {
  id: "whisper-large-v3-turbo",
  name: "Whisper Large v3 Turbo",
  size_bytes: 1_040_000_000,
  license: "MIT",
  languages: ["en", "ru"],
  capabilities: { translate: true },
  status: {
    status: "installed",
    path: "/models/whisper-large-v3-turbo",
    size: 1_040_000_000,
    verified: true,
  },
  is_active: true,
  is_builtin: true,
  update_available: false,
};

/**
 * Installs the Tauri IPC mock before page load and adds the shared
 * transformCallback/permission essentials afterwards (init scripts run in
 * registration order).
 */
async function setupLocalModelsMock(page: Page, options: MockOptions) {
  await page.addInitScript(
    ([opts]: [MockOptions]) => {
      (window as any).__TAURI_OS_PLUGIN_INTERNALS__ = {
        platform: "macos",
        eol: "\n",
        version: "15.0.0",
      };

      const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value));
      let currentConfig = clone(opts.config);
      let currentModels = clone(opts.models);
      const installBehavior: InstallBehavior =
        opts.installBehavior ?? "installed";
      const installDelayMs = opts.installDelayMs ?? 250;

      const invokeCalls: { cmd: string; args: any }[] = [];
      const callbacks = new Map<number, (data: any) => void>();
      const eventListeners = new Map<string, Map<number, number>>();
      let callbackId = 0;
      let eventIdCounter = 0;

      (window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
        unregisterListener: () => {},
      };
      let pendingInstall:
        | { id: string; resolve: (value: any) => void }
        | null = null;

      (window as any).__TAURI_INTERNALS__ = {
        invoke: async (cmd: string, args?: any) => {
          invokeCalls.push({ cmd, args: args ? clone(args) : {} });

          switch (cmd) {
            case "get_config":
              return clone(currentConfig);

            case "save_config":
              if (args?.config) {
                currentConfig = { ...currentConfig, ...clone(args.config) };
                currentModels = currentModels.map((model) => ({
                  ...model,
                  is_active:
                    currentConfig.active_provider === "local" &&
                    currentConfig.local_backend === model.id,
                }));
              }
              return undefined;

            case "local_models_list":
              return clone(currentModels);

            case "local_catalog_refresh":
              return {
                models: clone(currentModels),
                updates_available: currentModels.filter(
                  (model) => model.update_available
                ).length,
              };

            case "local_model_install": {
              const id: string = args?.id ?? "";
              if (installBehavior === "cancelled") {
                return await new Promise((resolve) => {
                  pendingInstall = { id, resolve };
                  // Safety fallback in case cancellation never arrives.
                  setTimeout(() => {
                    if (pendingInstall && pendingInstall.id === id) {
                      pendingInstall = null;
                      resolve({ outcome: "cancelled", id });
                    }
                  }, 5000);
                });
              }
              await new Promise((resolve) =>
                setTimeout(resolve, installDelayMs)
              );
              currentModels = currentModels.map((model) =>
                model.id === id
                  ? {
                      ...model,
                      update_available: false,
                      status: {
                        status: "installed",
                        path: `/models/${id}`,
                        size: model.size_bytes,
                        verified: true,
                      },
                    }
                  : model
              );
              const installed = currentModels.find((model) => model.id === id);
              return {
                outcome: "installed",
                model: clone(installed ?? null),
              };
            }

            case "local_model_install_cancel": {
              const id: string = args?.id ?? "";
              if (pendingInstall && pendingInstall.id === id) {
                const pending = pendingInstall;
                pendingInstall = null;
                pending.resolve({ outcome: "cancelled", id });
              }
              return undefined;
            }

            case "local_model_verify": {
              const id: string = args?.id ?? "";
              currentModels = currentModels.map((model) =>
                model.id === id && model.status.status === "installed"
                  ? {
                      ...model,
                      status: { ...model.status, verified: true },
                    }
                  : model
              );
              return null;
            }

            case "local_model_set_active": {
              const id: string = args?.id ?? "";
              currentModels = currentModels.map((model) => ({
                ...model,
                is_active: model.id === id,
              }));
              currentConfig = {
                ...currentConfig,
                active_provider: "local",
                local_backend: id,
              };
              return undefined;
            }

            case "local_model_remove": {
              const id: string = args?.id ?? "";
              const removed = currentModels.find((model) => model.id === id);
              currentModels = currentModels.filter(
                (model) => model.id !== id
              );
              const wasActive =
                Boolean(removed?.is_active) ||
                (currentConfig.active_provider === "local" &&
                  currentConfig.local_backend === id);
              if (wasActive) {
                currentConfig = {
                  ...currentConfig,
                  active_provider: "groq",
                };
              }
              return undefined;
            }

            case "list_audio_devices":
              return [
                { id: "default", name: "Default Device", is_default: true },
              ];

            case "get_llm_providers":
              return [];

            case "get_history":
            case "get_dictionary":
            case "get_pending_suggestions":
            case "get_failed_transcriptions":
              return [];

            case "check_permissions":
              return [];

            case "check_secure_input":
              return { enabled: false, holder_pid: null, holder_name: null };

            case "request_microphone_permission":
            case "request_accessibility_permission":
              return true;

            case "get_audio_level":
              return 0;

            case "get_visualization_themes":
              return [
                { id: "default", name: "Default", description: "Default" },
                {
                  id: "winamp_classic",
                  name: "Winamp Classic",
                  description: "Fire",
                },
              ];

            case "get_theme_colors":
              return {
                use_gradient: true,
                gradient_bottom: "#299400",
                gradient_middle: "#d6b521",
                gradient_top: "#ef3110",
                recording: "#ef3110",
                transcribing: "#69f0ae",
                idle: "#299400",
              };

            case "is_first_run":
              return false;

            case "plugin:event|listen": {
              const eventId = eventIdCounter++;
              const event = String(args?.event ?? "");
              const handler = Number(args?.handler ?? -1);
              let handlers = eventListeners.get(event);
              if (!handlers) {
                handlers = new Map();
                eventListeners.set(event, handlers);
              }
              handlers.set(eventId, handler);
              return eventId;
            }

            case "plugin:event|unlisten": {
              const event = String(args?.event ?? "");
              const eventId = Number(args?.eventId ?? -1);
              eventListeners.get(event)?.delete(eventId);
              return null;
            }

            default:
              return undefined;
          }
        },

        transformCallback: (callback: (data: any) => void) => {
          const id = callbackId++;
          callbacks.set(id, callback);
          return id;
        },
      };

      (window as any).__testHelpers = {
        getInvokeCalls: () => invokeCalls,
        getCall: (cmd: string) =>
          invokeCalls.filter((call) => call.cmd === cmd),
        getConfig: () => clone(currentConfig),
        getModels: () => clone(currentModels),
        emitEvent: (event: string, payload: unknown) => {
          for (const handlerId of eventListeners.get(event)?.values() ?? []) {
            callbacks.get(handlerId)?.({ event, payload });
          }
        },
      };
    },
    [options]
  );

  await addTauriMockEssentials(page);
}

async function gotoSettings(page: Page) {
  await page.goto("/settings");
  await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });
}

async function getCalls(page: Page, cmd: string) {
  return page.evaluate(
    (command) => (window as any).__testHelpers.getCall(command),
    cmd
  );
}

test.describe("Local models settings", () => {
  test("Provider shows transcription source and local models; Local hides cloud fields and saves active_provider local", async ({
    page,
  }) => {
    await setupLocalModelsMock(page, {
      config: makeConfig(),
      models: [gigaamNotInstalled, whisperInstalledActive],
    });
    await gotoSettings(page);

    await expect(
      page.locator(".settings-section-title", { hasText: "Transcription" })
    ).toBeVisible();
    await expect(
      page.locator("label.settings-field-label", {
        hasText: "Transcription source",
      })
    ).toBeVisible();

    const modeGroup = page.getByRole("group", {
      name: "Transcription source",
    });
    const cloudBtn = modeGroup.getByRole("button", {
      name: "Cloud",
      exact: true,
    });
    const localBtn = modeGroup.getByRole("button", {
      name: "Local (on-device)",
      exact: true,
    });
    await expect(cloudBtn).toBeVisible();
    await expect(localBtn).toBeVisible();

    // Fresh config (active_provider = groq) opens on Cloud, shows Cloud fields
    // immediately and keeps the local management panel hidden.
    await expect(
      page.getByTestId("local-models-mode-cloud")
    ).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByLabel("API Key", { exact: true })).toBeVisible();
    await expect(
      page.locator("label.settings-field-label", {
        hasText: /^Custom Endpoint URL/,
      })
    ).toBeVisible();
    await expect(page.getByTestId("local-models-list")).toHaveCount(0);

    // Switching to Local is pending until Save: it reveals the local panel and
    // hides cloud-only fields without writing config.db yet.
    await page.getByTestId("local-models-mode-local").click();
    await expect(page.getByTestId("local-models-mode-local")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    await expect(page.getByLabel("API Key", { exact: true })).toHaveCount(0);
    await expect(
      page.locator("label.settings-field-label", {
        hasText: /^Custom Endpoint URL/,
      })
    ).toHaveCount(0);
    await expect(page.getByTestId("local-models-list")).toBeVisible();
    expect(
      (await page.evaluate(() =>
        (window as any).__testHelpers.getConfig()
      )).active_provider
    ).toBe("groq");

    // Local model catalog list is rendered with capabilities/state.
    await expect(
      page.getByTestId("local-model-gigaam-v4-rnnt-int8")
    ).toBeVisible();
    await expect(
      page.getByTestId("local-model-status-gigaam-v4-rnnt-int8")
    ).toHaveText("Not installed");
    const gigaamCard = page.getByTestId("local-model-gigaam-v4-rnnt-int8");
    await expect(gigaamCard).toContainText("247.0 MB");
    await expect(gigaamCard).toContainText("License: MIT");
    await expect(gigaamCard).toContainText("Catalog");
    await expect(
      page.getByTestId("local-model-languages-gigaam-v4-rnnt-int8")
    ).toContainText("Languages: ru, en");
    await expect(
      page.getByTestId("local-model-translate-gigaam-v4-rnnt-int8")
    ).toContainText("English translation: not supported");

    await expect(
      page.getByTestId("local-model-status-whisper-large-v3-turbo")
    ).toHaveText("Installed");
    // The draft selects local_backend=faster-whisper, so the stale backend
    // is_active flag on whisper must not render an "Active" badge.
    await expect(
      page.getByTestId("local-model-active-whisper-large-v3-turbo")
    ).toHaveCount(0);
    await expect(
      page.getByTestId("local-model-select-whisper-large-v3-turbo")
    ).toBeVisible();
    await expect(page.getByTestId("local-models-disk-usage")).toContainText(
      "1040.0 MB"
    );

    // Legacy backend id that is not installed surfaces the choose-model banner.
    const banner = page.getByTestId("local-models-choose-banner");
    await expect(banner).toBeVisible();
    await expect(banner).toContainText(
      "no installed local model is active"
    );
    await expect(banner).toHaveAttribute("role", "status");

    // Save persists active_provider = "local" (and no instant set_active call).
    expect((await getCalls(page, "local_model_set_active")).length).toBe(0);
    const saveButton = page.locator('button:has-text("Save")');
    await expect(saveButton).toBeEnabled();
    await saveButton.click();

    await expect
      .poll(async () => (await getCalls(page, "save_config")).length)
      .toBeGreaterThan(0);
    const saveCalls = await getCalls(page, "save_config");
    const savedConfig = saveCalls[saveCalls.length - 1].args.config;
    expect(savedConfig.active_provider).toBe("local");
  });

  test("Download installs a model, shows Verify, and Verify marks it Verified ✓", async ({
    page,
  }) => {
    await setupLocalModelsMock(page, {
      config: makeConfig({ active_provider: "local" }),
      models: [gigaamNotInstalled, whisperInstalledActive],
      installBehavior: "installed",
      installDelayMs: 200,
    });
    await gotoSettings(page);

    const downloadBtn = page.getByTestId(
      "local-model-download-gigaam-v4-rnnt-int8"
    );
    await expect(downloadBtn).toBeVisible();
    await downloadBtn.click();

    // While installing, the progress bar and Cancel button are shown.
    const cancelBtn = page.getByTestId(
      "local-model-cancel-gigaam-v4-rnnt-int8"
    );
    await expect(cancelBtn).toBeVisible();
    await expect(
      page.getByTestId("local-model-progress-gigaam-v4-rnnt-int8")
    ).toBeVisible();

    // Install resolves → list refreshes to Installed and Verify appears.
    await expect(
      page.getByTestId("local-model-status-gigaam-v4-rnnt-int8")
    ).toHaveText("Installed", { timeout: 5000 });
    const verifyBtn = page.getByTestId(
      "local-model-verify-gigaam-v4-rnnt-int8"
    );
    await expect(verifyBtn).toBeVisible();
    await expect(downloadBtn).toHaveCount(0);
    await expect(
      page.getByTestId("local-model-select-gigaam-v4-rnnt-int8")
    ).toBeVisible();

    const installCalls = await getCalls(page, "local_model_install");
    expect(installCalls.map((call) => call.args.id)).toContain(
      "gigaam-v4-rnnt-int8"
    );

    // Click Verify → backend verify command is called and badge appears.
    await verifyBtn.click();
    await expect
      .poll(async () => (await getCalls(page, "local_model_verify")).length)
      .toBeGreaterThan(0);
    const verifyCalls = await getCalls(page, "local_model_verify");
    expect(verifyCalls[0].args.id).toBe("gigaam-v4-rnnt-int8");

    const verifiedBadge = page.getByTestId(
      "local-model-verified-gigaam-v4-rnnt-int8"
    );
    await expect(verifiedBadge).toBeVisible();
    await expect(verifiedBadge).toHaveText("Verified ✓");

    await expect(page.getByTestId("local-models-disk-usage")).toContainText(
      "1287.0 MB"
    );
  });

  test("Check catalog updates shows the update badge and Update reinstalls the model", async ({
    page,
  }) => {
    const gigaamUpdateAvailable: MockModel = {
      ...gigaamInstalled,
      is_active: false,
      update_available: true,
    };
    await setupLocalModelsMock(page, {
      config: makeConfig({ active_provider: "local" }),
      models: [gigaamUpdateAvailable, whisperInstalledActive],
      installBehavior: "installed",
      installDelayMs: 100,
    });
    await gotoSettings(page);

    const badge = page.getByTestId(
      "local-model-update-badge-gigaam-v4-rnnt-int8"
    );
    await expect(badge).toBeVisible();
    await expect(badge).toHaveText("Update available");

    await page.getByTestId("local-models-catalog-refresh").click();
    await expect(
      page.getByTestId("local-models-catalog-notice")
    ).toContainText("1 update(s) available");
    expect((await getCalls(page, "local_catalog_refresh")).length).toBe(1);

    const updateBtn = page.getByTestId(
      "local-model-update-gigaam-v4-rnnt-int8"
    );
    await expect(updateBtn).toBeVisible();
    await updateBtn.click();

    await expect
      .poll(async () => (await getCalls(page, "local_model_install")).length)
      .toBeGreaterThan(0);
    await expect(badge).toHaveCount(0);
    await expect(
      page.getByTestId("local-model-verified-gigaam-v4-rnnt-int8")
    ).toBeVisible();
  });

  test("Cancel during install calls local_model_install_cancel and shows a neutral notice", async ({
    page,
  }) => {
    await setupLocalModelsMock(page, {
      config: makeConfig({ active_provider: "local" }),
      models: [gigaamNotInstalled],
      installBehavior: "cancelled",
    });
    await gotoSettings(page);

    await page
      .getByTestId("local-model-download-gigaam-v4-rnnt-int8")
      .click();

    const cancelBtn = page.getByTestId(
      "local-model-cancel-gigaam-v4-rnnt-int8"
    );
    await expect(cancelBtn).toBeVisible();
    await expect(cancelBtn).toHaveText("Cancel");
    await cancelBtn.click();

    await expect
      .poll(
        async () => (await getCalls(page, "local_model_install_cancel")).length
      )
      .toBeGreaterThan(0);
    const cancelCalls = await getCalls(page, "local_model_install_cancel");
    expect(cancelCalls[0].args.id).toBe("gigaam-v4-rnnt-int8");

    // Install resolves with { outcome: "cancelled", id } → neutral notice, no error.
    const notice = page.getByTestId("local-models-notice");
    await expect(notice).toBeVisible();
    await expect(notice).toHaveText("Download cancelled.");
    await expect(notice).toHaveAttribute("role", "status");

    await expect(page.locator(".local-models-error")).toHaveCount(0);
    await expect(
      page.getByTestId("local-model-error-gigaam-v4-rnnt-int8")
    ).toHaveCount(0);
    await expect(
      page.getByTestId("local-model-status-gigaam-v4-rnnt-int8")
    ).toHaveText("Not installed");
    await expect(
      page.getByTestId("local-model-download-gigaam-v4-rnnt-int8")
    ).toBeVisible();
  });

  test("Select is pending until Save; deleting the active model confirms in the dialog, removes it, and resets config to cloud", async ({
    page,
  }) => {
    await setupLocalModelsMock(page, {
      config: makeConfig({
        active_provider: "local",
        local_backend: "whisper-large-v3-turbo",
      }),
      models: [gigaamInstalled, whisperInstalledActive],
    });
    await gotoSettings(page);

    // Both installed; whisper is the draft-active model, gigaam offers Select.
    await expect(
      page.getByTestId("local-model-active-whisper-large-v3-turbo")
    ).toBeVisible();
    const selectBtn = page.getByTestId(
      "local-model-select-gigaam-v4-rnnt-int8"
    );
    await expect(selectBtn).toBeVisible();
    await selectBtn.click();

    // Select does not persist immediately (no local_model_set_active call).
    expect((await getCalls(page, "local_model_set_active")).length).toBe(0);
    await expect(
      page.getByTestId("local-model-active-gigaam-v4-rnnt-int8")
    ).toBeVisible();
    await expect(
      page.getByTestId("local-model-select-gigaam-v4-rnnt-int8")
    ).toHaveCount(0);
    await expect(page.getByTestId("local-models-mode-local")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    await expect(page.getByLabel("API Key", { exact: true })).toHaveCount(0);
    expect(
      (await page.evaluate(() =>
        (window as any).__testHelpers.getConfig()
      )).local_backend
    ).toBe("whisper-large-v3-turbo");

    // Save persists the selected local model.
    const saveButton = page.locator('button:has-text("Save")');
    await expect(saveButton).toBeEnabled();
    await saveButton.click();
    await expect
      .poll(async () => (await getCalls(page, "save_config")).length)
      .toBeGreaterThan(0);
    const saveCalls = await getCalls(page, "save_config");
    const savedConfig = saveCalls[saveCalls.length - 1].args.config;
    expect(savedConfig.active_provider).toBe("local");
    expect(savedConfig.local_backend).toBe("gigaam-v4-rnnt-int8");

    // Delete active model → in-app confirmation dialog first (no removal yet).
    await page
      .getByTestId("local-model-delete-gigaam-v4-rnnt-int8")
      .click();
    const confirmDialog = page.getByRole("dialog");
    await expect(confirmDialog).toBeVisible();
    await expect(confirmDialog).toContainText(
      'Delete local model "GigaAM v4 RNNT int8"?'
    );
    const confirmBtn = confirmDialog.getByRole("button", { name: "Delete" });
    await expect(confirmBtn).toBeVisible();
    await expect(
      confirmDialog.getByRole("button", { name: "Cancel" })
    ).toBeVisible();
    expect((await getCalls(page, "local_model_remove")).length).toBe(0);

    await confirmBtn.click();

    await expect
      .poll(async () => (await getCalls(page, "local_model_remove")).length)
      .toBeGreaterThan(0);
    const removeCalls = await getCalls(page, "local_model_remove");
    expect(removeCalls[0].args.id).toBe("gigaam-v4-rnnt-int8");

    // List refreshed: gigaam gone, whisper remains.
    await expect
      .poll(async () =>
        page.evaluate(() =>
          (window as any).__testHelpers
            .getModels()
            .map((model: any) => model.id)
        )
      )
      .toEqual(["whisper-large-v3-turbo"]);

    // Active model removal resets provider config to cloud (groq); the
    // inactive local panel is hidden and Cloud fields are visible again.
    await expect(page.getByTestId("local-models-mode-cloud")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    await expect(page.getByLabel("API Key", { exact: true })).toBeVisible();
    await expect(page.getByTestId("local-models-list")).toHaveCount(0);
    const config = await page.evaluate(() =>
      (window as any).__testHelpers.getConfig()
    );
    expect(config.active_provider).toBe("groq");
  });

  test("Leaving Settings during a download keeps progress in the global indicator and on return", async ({
    page,
  }) => {
    const downloading: MockModel = {
      ...gigaamNotInstalled,
      status: {
        status: "downloading",
        bytes: 123_500_000,
        total: 247_000_000,
      },
    };
    await setupLocalModelsMock(page, {
      config: makeConfig({ active_provider: "local" }),
      models: [downloading, whisperInstalledActive],
    });
    await gotoSettings(page);

    // Restored snapshot from local_models_list is shown at 50%.
    const progressbar = page.getByTestId(
      "local-model-progress-gigaam-v4-rnnt-int8"
    );
    await expect(progressbar).toBeVisible();
    await expect(progressbar).toHaveAttribute("aria-valuenow", "50");

    // The provider subscribes to progress events once a download is active.
    await expect
      .poll(async () =>
        page.evaluate(() =>
          (window as any).__testHelpers
            .getInvokeCalls()
            .filter(
              (call: any) =>
                call.cmd === "plugin:event|listen" &&
                call.args?.event === "local-model-progress"
            ).length
        )
      )
      .toBeGreaterThan(0);

    // Simulate a backend progress event: 75%.
    await page.evaluate(() => {
      (window as any).__testHelpers.emitEvent("local-model-progress", {
        id: "gigaam-v4-rnnt-int8",
        bytes: 185_250_000,
        total: 247_000_000,
      });
    });
    await expect(progressbar).toHaveAttribute("aria-valuenow", "75");

    // Navigate away from Settings (History tab): the global indicator shows
    // the live download on the other page.
    await page.locator(".tabs a", { hasText: "History" }).click();
    await expect(page).toHaveURL(/\/history/);
    const indicator = page.getByTestId("local-models-indicator");
    await expect(indicator).toBeVisible();
    await expect(
      page.getByTestId("local-models-indicator-gigaam-v4-rnnt-int8")
    ).toContainText("Downloading GigaAM v4 RNNT int8 75%");

    // Return to Settings: progress is still shown at 75%, and the inline card
    // bar replaces the global indicator (no duplicate progress surface).
    await page.locator(".tabs a", { hasText: "Settings" }).click();
    await expect(page).toHaveURL(/\/settings/);
    await expect(
      page.getByTestId("local-model-progress-gigaam-v4-rnnt-int8")
    ).toHaveAttribute("aria-valuenow", "75");
    await expect(indicator).toBeHidden();

    // Cancel from the inline card progress reaches the backend.
    await page
      .getByTestId("local-model-cancel-gigaam-v4-rnnt-int8")
      .click();
    await expect
      .poll(
        async () => (await getCalls(page, "local_model_install_cancel")).length
      )
      .toBeGreaterThan(0);
    const cancelCalls = await getCalls(page, "local_model_install_cancel");
    expect(cancelCalls[0].args.id).toBe("gigaam-v4-rnnt-int8");
  });
});

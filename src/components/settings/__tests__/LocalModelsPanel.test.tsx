import { describe, it, expect, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { useState } from "react";
import { render, screen, fireEvent, waitFor, act, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import LocalModelsPanel from "../LocalModelsPanel";
import LocalModelsIndicator from "../../LocalModelsIndicator";
import SettingsPage from "../../../pages/SettingsPage";
import {
  LocalModelsProvider,
  useLocalModelsService,
  type LocalModelsService,
} from "../../../hooks/useLocalModels";
import {
  mockInvoke,
  resetMocks,
  mockConfig,
  mockLocalModelError,
} from "../../../test/mocks/tauri";
import en from "../../../i18n/locales/en.json";
import type {
  AppConfig,
  LocalModelInfo,
  LocalModelInstallOutcome,
  LocalModelProgress,
} from "../../../lib/commands";

type ProgressHandler = (event: { payload: LocalModelProgress }) => void;

let progressHandler: ProgressHandler | null = null;

function setupListen() {
  progressHandler = null;
  vi.mocked(listen).mockImplementation(((
    _event: string,
    handler: ProgressHandler
  ) => {
    progressHandler = handler;
    return Promise.resolve(() => {});
  }) as unknown as typeof listen);
}

const gigaamNotInstalled: LocalModelInfo = {
  id: "gigaam-v4-rnnt-int8",
  name: "GigaAM-v4 RNN-T (RU/EN, int8)",
  size_bytes: 247_000_000,
  license: "MIT",
  languages: ["ru", "en"],
  capabilities: { translate: false },
  status: { status: "not_installed" },
  is_active: false,
  is_builtin: true,
  in_catalog: true,
  update_available: false,
};

const gigaamInstalled: LocalModelInfo = {
  ...gigaamNotInstalled,
  status: {
    status: "installed",
    path: "/tmp/models/gigaam-v4-rnnt-int8",
    size: 247_000_000,
    verified: true,
  },
};

const whisperInstalled: LocalModelInfo = {
  id: "whisper-large-v3-turbo-int8",
  name: "Whisper large-v3-turbo (int8)",
  size_bytes: 1_040_000_000,
  license: "MIT",
  languages: ["ru", "en"],
  capabilities: { translate: true },
  status: {
    status: "installed",
    path: "/tmp/models/whisper-large-v3-turbo-int8",
    size: 1_040_000_000,
    verified: false,
  },
  is_active: false,
  is_builtin: true,
  update_available: false,
};

const whisperInstalledVerified: LocalModelInfo = {
  ...whisperInstalled,
  status: {
    status: "installed",
    path: "/tmp/models/whisper-large-v3-turbo-int8",
    size: 1_040_000_000,
    verified: true,
  },
};

const brokenModel: LocalModelInfo = {
  id: "custom-broken",
  name: "custom-broken",
  size_bytes: 0,
  license: "",
  languages: [],
  capabilities: { translate: false },
  status: {
    status: "broken",
    reason_code: "sha_mismatch",
    reason: "sha256 mismatch for 'encoder.onnx'",
  },
  is_active: false,
  is_builtin: false,
  in_catalog: false,
  update_available: false,
};

function makeConfig(overrides: Partial<AppConfig> = {}): AppConfig {
  return {
    ...mockConfig,
    active_provider: "local",
    local_backend: "gigaam-v4-rnnt-int8",
    ...overrides,
  } as AppConfig;
}

function renderPanel(overrides: Partial<AppConfig> = {}) {
  const onChange = vi.fn();
  const onPersistedConfigChange = vi.fn();
  const config = makeConfig(overrides);
  const utils = render(
    <LocalModelsPanel
      config={config}
      onChange={onChange}
      onPersistedConfigChange={onPersistedConfigChange}
    />
  );
  return { ...utils, onChange, onPersistedConfigChange, config };
}

function mockListOnly(models: LocalModelInfo[]) {
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === "local_models_list") return models;
    if (cmd === "local_model_install_cancel") return undefined;
    return undefined;
  });
}

describe("LocalModelsPanel", () => {
  beforeEach(() => {
    resetMocks();
    vi.clearAllMocks();
    setupListen();
    vi.mocked(open).mockReset();
    vi.mocked(open).mockResolvedValue(null);
  });

  it("renders catalog and imported models with statuses, size, license, languages and translate capability", async () => {
    mockListOnly([gigaamNotInstalled, whisperInstalled, brokenModel]);
    renderPanel();

    await waitFor(() => {
      expect(screen.getByTestId("local-models-list")).toBeInTheDocument();
    });

    expect(
      screen.getByText("GigaAM-v4 RNN-T (RU/EN, int8)")
    ).toBeInTheDocument();
    expect(
      screen.getByText("Whisper large-v3-turbo (int8)")
    ).toBeInTheDocument();
    expect(
      screen.getByTestId("local-model-status-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("Not installed");
    expect(
      screen.getByTestId("local-model-status-whisper-large-v3-turbo-int8")
    ).toHaveTextContent("Installed");
    expect(
      screen.getByTestId("local-model-status-custom-broken")
    ).toHaveTextContent("Broken");
    expect(
      screen.getByTestId("local-model-broken-reason-custom-broken")
    ).toHaveTextContent(en.settings.localModels.errors.sha_mismatch);

    expect(
      screen.getByTestId("local-model-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("247.0 MB");
    expect(
      screen.getByTestId("local-model-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("License: MIT");
    expect(
      screen.getByTestId("local-model-languages-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("ru, en");
    expect(
      screen.getByTestId("local-model-translate-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("not supported");
    expect(
      screen.getByTestId("local-model-translate-whisper-large-v3-turbo-int8")
    ).toHaveTextContent("supported");

    // Download offered for builtin not-installed, not for a broken imported model.
    expect(
      screen.getByTestId("local-model-download-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
    expect(
      screen.queryByTestId("local-model-download-custom-broken")
    ).toBeNull();
    // Delete offered for installed/broken models, not for not-installed ones.
    expect(
      screen.getByTestId("local-model-delete-custom-broken")
    ).toBeInTheDocument();
    expect(
      screen.queryByTestId("local-model-delete-gigaam-v4-rnnt-int8")
    ).toBeNull();
  });

  it("toggles between cloud and local via active_provider config updates", async () => {
    mockListOnly([gigaamNotInstalled]);
    const { onChange } = renderPanel({ active_provider: "groq" });

    const cloud = await screen.findByTestId("local-models-mode-cloud");
    const local = screen.getByTestId("local-models-mode-local");
    expect(cloud).toHaveAttribute("aria-pressed", "true");
    expect(local).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(local);
    expect(onChange).toHaveBeenCalledWith("active_provider", "local");

    fireEvent.click(cloud);
    expect(onChange).toHaveBeenCalledWith("active_provider", "groq");
  });

  it("shows a choose-model banner that reflects installed models", async () => {
    // Nothing installed: tell the user to download one (nothing to choose).
    mockListOnly([gigaamNotInstalled]);
    const first = renderPanel({
      active_provider: "local",
      local_backend: "legacy-backend",
    });

    const banner = await screen.findByTestId("local-models-choose-banner");
    expect(banner).toHaveTextContent(
      en.settings.localModels.chooseModelBannerNoneInstalled
    );
    expect(banner).not.toHaveTextContent(/choose a model/i);
    first.unmount();

    // An installed model exists: point at Select, not at downloading again.
    resetMocks();
    mockListOnly([gigaamInstalled]);
    const second = renderPanel({
      active_provider: "local",
      local_backend: "legacy-backend",
    });
    const installedBanner = await screen.findByTestId(
      "local-models-choose-banner"
    );
    expect(installedBanner).toHaveTextContent(
      en.settings.localModels.chooseModelBanner
    );
    expect(installedBanner).toHaveTextContent(/select an installed model/i);
    expect(installedBanner).not.toHaveTextContent(/download/i);
    second.unmount();

    // No banner when the active backend is actually installed.
    resetMocks();
    mockListOnly([
      { ...gigaamInstalled, is_active: true },
    ]);
    render(
      <LocalModelsPanel
        config={makeConfig({
          active_provider: "local",
          local_backend: "gigaam-v4-rnnt-int8",
        })}
        onChange={vi.fn()}
      />
    );
    await waitFor(() => {
      expect(screen.getByTestId("local-models-list")).toBeInTheDocument();
    });
    expect(screen.queryByTestId("local-models-choose-banner")).toBeNull();
  });

  it("downloads a model, renders progress events, and refreshes to Installed with Verified badge", async () => {
    let installed = false;
    let resolveInstall!: (outcome: LocalModelInstallOutcome) => void;

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return installed ? [gigaamInstalled] : [gigaamNotInstalled];
      }
      if (cmd === "local_model_install") {
        return new Promise<LocalModelInstallOutcome>((resolve) => {
          resolveInstall = (outcome: LocalModelInstallOutcome) => {
            installed = true;
            resolve(outcome);
          };
        });
      }
      return undefined;
    });

    renderPanel();

    fireEvent.click(
      await screen.findByTestId("local-model-download-gigaam-v4-rnnt-int8")
    );

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install", {
        id: "gigaam-v4-rnnt-int8",
      });
    });
    // The provider subscribes to progress events once a download is active.
    await waitFor(() => expect(progressHandler).not.toBeNull());

    const progressbar = await screen.findByTestId(
      "local-model-progress-gigaam-v4-rnnt-int8"
    );
    expect(progressbar).toHaveAttribute("aria-valuenow", "0");

    act(() => {
      progressHandler!({
        payload: { id: "gigaam-v4-rnnt-int8", bytes: 123_500_000, total: 247_000_000 },
      });
    });

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-progress-gigaam-v4-rnnt-int8")
      ).toHaveAttribute("aria-valuenow", "50");
    });
    expect(screen.getByTestId("local-model-gigaam-v4-rnnt-int8")).toHaveTextContent(
      "Downloading 50% (123.5 / 247.0 MB)"
    );

    await act(async () => {
      resolveInstall({ outcome: "installed", model: gigaamInstalled });
    });

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-status-gigaam-v4-rnnt-int8")
      ).toHaveTextContent("Installed");
    });
    expect(
      screen.getByTestId("local-model-verified-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("Verified ✓");
    expect(
      screen.queryByTestId("local-model-progress-gigaam-v4-rnnt-int8")
    ).toBeNull();
    // List was re-fetched after install.
    const listCalls = mockInvoke.mock.calls.filter(
      ([cmd]) => cmd === "local_models_list"
    );
    expect(listCalls.length).toBeGreaterThanOrEqual(2);
  });

  it("cancel shows Cancelling, keeps progress, then renders a neutral notice for cancelled outcome", async () => {
    let resolveInstall!: (outcome: LocalModelInstallOutcome) => void;

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamNotInstalled];
      if (cmd === "local_model_install") {
        return new Promise<LocalModelInstallOutcome>((resolve) => {
          resolveInstall = resolve;
        });
      }
      if (cmd === "local_model_install_cancel") return undefined;
      return undefined;
    });

    renderPanel();
    fireEvent.click(
      await screen.findByTestId("local-model-download-gigaam-v4-rnnt-int8")
    );

    const cancelBtn = await screen.findByTestId(
      "local-model-cancel-gigaam-v4-rnnt-int8"
    );
    fireEvent.click(cancelBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install_cancel", {
        id: "gigaam-v4-rnnt-int8",
      });
    });

    // While cancellation is pending the button is disabled/labelled and the
    // progress bar stays visible.
    await waitFor(() => {
      expect(cancelBtn).toBeDisabled();
    });
    expect(cancelBtn).toHaveTextContent(/cancelling/i);
    expect(
      screen.getByTestId("local-model-progress-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();

    await act(async () => {
      resolveInstall({ outcome: "cancelled", id: "gigaam-v4-rnnt-int8" });
    });

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-download-gigaam-v4-rnnt-int8")
      ).toBeInTheDocument();
    });
    const notice = screen.getByTestId("local-models-notice");
    expect(notice).toHaveAttribute("role", "status");
    expect(notice).toHaveTextContent("Download cancelled.");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(
      screen.queryByTestId("local-model-error-gigaam-v4-rnnt-int8")
    ).toBeNull();
  });

  it("restores progress bar and disables other cards when mounted with a downloading model", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return [
          {
            ...gigaamNotInstalled,
            status: {
              status: "downloading" as const,
              bytes: 123_500_000,
              total: 247_000_000,
            },
          },
          whisperInstalled,
        ];
      }
      return undefined;
    });

    renderPanel();
    const progressbar = await screen.findByTestId(
      "local-model-progress-gigaam-v4-rnnt-int8"
    );
    expect(progressbar).toHaveAttribute("aria-valuenow", "50");
    expect(
      screen.getByTestId("local-model-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("Downloading 50% (123.5 / 247.0 MB)");
    expect(
      screen.getByTestId("local-model-cancel-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();

    // Live events still merge on top of the restored snapshot.
    await waitFor(() => expect(progressHandler).not.toBeNull());
    act(() => {
      progressHandler!({
        payload: {
          id: "gigaam-v4-rnnt-int8",
          bytes: 185_250_000,
          total: 247_000_000,
        },
      });
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-progress-gigaam-v4-rnnt-int8")
      ).toHaveAttribute("aria-valuenow", "75");
    });

    // Other cards' actions are disabled while any install is running.
    expect(
      screen.getByTestId("local-model-select-whisper-large-v3-turbo-int8")
    ).toBeDisabled();
    expect(
      screen.getByTestId("local-model-verify-whisper-large-v3-turbo-int8")
    ).toBeDisabled();
    expect(
      screen.getByTestId("local-model-delete-whisper-large-v3-turbo-int8")
    ).toBeDisabled();
  });

  it("verify success shows Checking then Verified badge via refreshed list", async () => {
    let verified = false;
    let resolveVerify!: () => void;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return [verified ? whisperInstalledVerified : whisperInstalled];
      }
      if (cmd === "local_model_verify") {
        return new Promise<void>((resolve) => {
          resolveVerify = () => {
            verified = true;
            resolve();
          };
        });
      }
      return undefined;
    });

    renderPanel();
    const verifyBtn = await screen.findByTestId(
      "local-model-verify-whisper-large-v3-turbo-int8"
    );
    fireEvent.click(verifyBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_verify", {
        id: "whisper-large-v3-turbo-int8",
      });
    });
    await waitFor(() => expect(verifyBtn).toBeDisabled());
    expect(verifyBtn).toHaveTextContent("Checking…");
    expect(
      screen.queryByTestId("local-model-verified-whisper-large-v3-turbo-int8")
    ).toBeNull();

    await act(async () => {
      resolveVerify();
    });

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-verified-whisper-large-v3-turbo-int8")
      ).toHaveTextContent("Verified ✓");
    });
    expect(verifyBtn).not.toBeDisabled();
    expect(verifyBtn).toHaveTextContent("Verify");
    // Verify refreshes the list so the badge comes from backend state, not
    // component-local memory.
    const listCalls = mockInvoke.mock.calls.filter(
      ([cmd]) => cmd === "local_models_list"
    );
    expect(listCalls.length).toBeGreaterThanOrEqual(2);
  });

  it("shows the Verified badge from list state and it survives remounts", async () => {
    mockListOnly([whisperInstalledVerified]);
    const { unmount } = renderPanel();
    expect(
      await screen.findByTestId(
        "local-model-verified-whisper-large-v3-turbo-int8"
      )
    ).toHaveTextContent("Verified ✓");
    // No verify click was needed: the flag came from local_models_list.
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "local_model_verify",
      expect.anything()
    );

    unmount();
    mockInvoke.mockClear();
    mockListOnly([whisperInstalledVerified]);
    renderPanel();
    expect(
      await screen.findByTestId(
        "local-model-verified-whisper-large-v3-turbo-int8"
      )
    ).toHaveTextContent("Verified ✓");
  });

  it("revalidates the model list on window focus and remount", async () => {
    let models = [gigaamInstalled];
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return models;
      return undefined;
    });

    const { unmount } = renderPanel();
    await screen.findByTestId("local-model-gigaam-v4-rnnt-int8");
    const callsBeforeFocus = mockInvoke.mock.calls.filter(
      ([cmd]) => cmd === "local_models_list"
    ).length;

    // External repair/removal becomes visible when the window regains focus.
    models = [whisperInstalled];
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-whisper-large-v3-turbo-int8")
      ).toBeInTheDocument();
    });
    expect(
      mockInvoke.mock.calls.filter(([cmd]) => cmd === "local_models_list").length
    ).toBeGreaterThan(callsBeforeFocus);

    // Remounting Settings refreshes the stale list as well.
    unmount();
    models = [gigaamInstalled];
    mockInvoke.mockClear();
    renderPanel();
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-gigaam-v4-rnnt-int8")
      ).toBeInTheDocument();
    });
    expect(
      mockInvoke.mock.calls.filter(([cmd]) => cmd === "local_models_list").length
    ).toBeGreaterThan(0);
  });

  it("does not show the Verified badge for an installed but unverified model", async () => {
    mockListOnly([whisperInstalled]);
    renderPanel();
    expect(
      await screen.findByTestId("local-model-status-whisper-large-v3-turbo-int8")
    ).toHaveTextContent("Installed");
    expect(
      screen.queryByTestId("local-model-verified-whisper-large-v3-turbo-int8")
    ).toBeNull();
  });

  it("verify failure shows a per-card error and no Verified badge", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [whisperInstalled];
      if (cmd === "local_model_verify") {
        throw mockLocalModelError(
          "sha_mismatch",
          "sha256 mismatch for 'encoder.onnx'"
        );
      }
      return undefined;
    });

    renderPanel();
    fireEvent.click(
      await screen.findByTestId(
        "local-model-verify-whisper-large-v3-turbo-int8"
      )
    );

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-error-whisper-large-v3-turbo-int8")
      ).toHaveTextContent(
        `Verification failed: ${en.settings.localModels.errors.sha_mismatch}`
      );
    });
    expect(
      screen.queryByTestId("local-model-verified-whisper-large-v3-turbo-int8")
    ).toBeNull();
  });

  it("install failure renders a per-card error, not a global alert", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return [gigaamNotInstalled, whisperInstalled];
      }
      if (cmd === "local_model_install") {
        throw mockLocalModelError("http", "network timeout");
      }
      return undefined;
    });

    renderPanel();
    fireEvent.click(
      await screen.findByTestId("local-model-download-gigaam-v4-rnnt-int8")
    );

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-error-gigaam-v4-rnnt-int8")
      ).toHaveTextContent(en.settings.localModels.errors.http);
    });
    expect(
      screen.queryByTestId("local-model-error-whisper-large-v3-turbo-int8")
    ).toBeNull();
    expect(screen.queryByTestId("local-models-import-error")).toBeNull();
    // The failed download can be retried and actions are no longer locked.
    expect(
      screen.getByTestId("local-model-download-gigaam-v4-rnnt-int8")
    ).not.toBeDisabled();
    expect(
      screen.getByTestId("local-model-delete-whisper-large-v3-turbo-int8")
    ).not.toBeDisabled();
  });

  it("shows the total size of installed models on disk", async () => {
    mockListOnly([gigaamInstalled, whisperInstalled, brokenModel]);

    renderPanel();
    const usage = await screen.findByTestId("local-models-disk-usage");
    expect(usage).toHaveTextContent("On disk: 1287.0 MB");
  });

  it("select only marks the draft config dirty (no instant backend persist)", async () => {
    mockListOnly([whisperInstalled]);

    const { onChange, onPersistedConfigChange } = renderPanel({
      active_provider: "local",
      local_backend: "gigaam-v4-rnnt-int8",
    });
    fireEvent.click(
      await screen.findByTestId("local-model-select-whisper-large-v3-turbo-int8")
    );

    expect(onChange).toHaveBeenCalledWith("local_backend", "whisper-large-v3-turbo-int8");
    expect(onChange).toHaveBeenCalledWith("active_provider", "local");
    expect(onPersistedConfigChange).not.toHaveBeenCalled();
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "local_model_set_active",
      expect.anything()
    );
  });

  it("active badge follows the draft config, not the stale backend is_active flag", async () => {
    mockListOnly([
      gigaamInstalled,
      { ...whisperInstalled, is_active: true },
    ]);

    renderPanel({
      active_provider: "local",
      local_backend: "gigaam-v4-rnnt-int8",
    });

    expect(
      await screen.findByTestId("local-model-active-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
    // The backend list says whisper is active, but the draft selects gigaam.
    expect(
      screen.queryByTestId("local-model-active-whisper-large-v3-turbo-int8")
    ).toBeNull();
    expect(
      screen.getByTestId("local-model-select-whisper-large-v3-turbo-int8")
    ).toBeInTheDocument();
  });

  it("delete on the active model uses ConfirmDialog, refreshes the list and resets config to cloud", async () => {
    let removed = false;

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return removed
          ? [gigaamNotInstalled]
          : [{ ...whisperInstalled, is_active: true }];
      }
      if (cmd === "local_model_remove") {
        removed = true;
        return undefined;
      }
      return undefined;
    });

    const confirmSpy = vi.spyOn(window, "confirm");
    const { onChange, onPersistedConfigChange } = renderPanel({
      active_provider: "local",
      local_backend: "whisper-large-v3-turbo-int8",
    });

    fireEvent.click(
      await screen.findByTestId("local-model-delete-whisper-large-v3-turbo-int8")
    );
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(mockInvoke).not.toHaveBeenCalledWith("local_model_remove", {
      id: "whisper-large-v3-turbo-int8",
    });

    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAccessibleName(
      'Delete local model "Whisper large-v3-turbo (int8)"?'
    );
    expect(dialog).toHaveTextContent("The model files will be removed from disk.");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_remove", {
        id: "whisper-large-v3-turbo-int8",
      });
    });
    expect(onChange).toHaveBeenCalledWith("active_provider", "groq");
    expect(onPersistedConfigChange).toHaveBeenCalledWith({
      active_provider: "groq",
    });

    await waitFor(() => {
      expect(
        screen.queryByTestId("local-model-whisper-large-v3-turbo-int8")
      ).toBeNull();
      expect(
        screen.getByTestId("local-model-gigaam-v4-rnnt-int8")
      ).toBeInTheDocument();
    });
    const listCalls = mockInvoke.mock.calls.filter(
      ([cmd]) => cmd === "local_models_list"
    );
    expect(listCalls.length).toBeGreaterThanOrEqual(2);
  });

  it("delete of an inactive model does not report a persisted config change", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamInstalled];
      if (cmd === "local_model_remove") return undefined;
      return undefined;
    });

    const { onChange, onPersistedConfigChange } = renderPanel({
      active_provider: "local",
      local_backend: "whisper-large-v3-turbo-int8",
    });
    fireEvent.click(
      await screen.findByTestId("local-model-delete-gigaam-v4-rnnt-int8")
    );
    fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" })
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_remove", {
        id: "gigaam-v4-rnnt-int8",
      });
    });
    expect(onChange).not.toHaveBeenCalledWith("active_provider", "groq");
    expect(onPersistedConfigChange).not.toHaveBeenCalled();
  });

  it("switching mode clears stale panel errors", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamNotInstalled];
      if (cmd === "local_catalog_refresh") {
        throw mockLocalModelError("catalog_unavailable", "offline");
      }
      return undefined;
    });

    const { onChange } = renderPanel();
    await screen.findByTestId("local-models-list");
    fireEvent.click(screen.getByTestId("local-models-catalog-refresh"));
    await screen.findByTestId("local-models-catalog-error");

    fireEvent.click(screen.getByTestId("local-models-mode-cloud"));
    expect(onChange).toHaveBeenCalledWith("active_provider", "groq");
    // Stale catalog error is cleared on the mode switch.
    expect(screen.queryByTestId("local-models-catalog-error")).toBeNull();
  });

  it("delete Cancel closes the ConfirmDialog without calling remove", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamInstalled];
      return undefined;
    });

    const confirmSpy = vi.spyOn(window, "confirm");
    renderPanel();
    fireEvent.click(
      await screen.findByTestId("local-model-delete-gigaam-v4-rnnt-int8")
    );
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "Delete" })).toBeInTheDocument();

    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(
      screen.getByTestId("local-model-delete-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
    expect(mockInvoke).not.toHaveBeenCalledWith("local_model_remove", {
      id: "gigaam-v4-rnnt-int8",
    });
  });

  it("documents the folder-picker Ctrl+L workaround and imports a pasted path", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [];
      if (cmd === "local_model_import") return undefined;
      return undefined;
    });

    renderPanel();
    const input = await screen.findByTestId("local-models-import-input");
    expect(screen.getByTestId("local-models-import-hint")).toHaveTextContent(
      en.settings.localModels.importHint
    );

    // Native GTK Ctrl+L can leave the dialog with Open disabled; the import
    // field is the documented keyboard/paste workaround.
    fireEvent.change(input, { target: { value: "/root/demo-import" } });
    fireEvent.click(screen.getByTestId("local-models-import-button"));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_import", {
        source: "/root/demo-import",
      });
    });
  });

  it("import shows the localized error for a known code (unsupported architecture)", async () => {
    const backendError =
      "unknown model layout: expected nemo_transducer (encoder*.onnx, decoder*.onnx, joiner*.onnx, tokens.txt) or whisper (*encoder*.onnx, *decoder*.onnx, *tokens*.txt); found: foo.bin";

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [];
      if (cmd === "local_model_import") {
        throw mockLocalModelError("unsupported_architecture", backendError);
      }
      return undefined;
    });

    renderPanel();
    await waitFor(() => {
      expect(screen.getByTestId("local-models-import-input")).toBeInTheDocument();
    });

    fireEvent.change(screen.getByTestId("local-models-import-input"), {
      target: { value: "/tmp/broken-folder" },
    });
    fireEvent.click(screen.getByTestId("local-models-import-button"));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_import", {
        source: "/tmp/broken-folder",
      });
    });
    await waitFor(() => {
      expect(screen.getByTestId("local-models-import-error")).toHaveTextContent(
        en.settings.localModels.errors.unsupported_architecture
      );
    });
  });

  it("import falls back to the generic localized error for an unknown code", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [];
      if (cmd === "local_model_import") {
        throw mockLocalModelError("brand_new_code", "raw backend detail");
      }
      return undefined;
    });

    renderPanel();
    await screen.findByTestId("local-models-import-input");
    fireEvent.change(screen.getByTestId("local-models-import-input"), {
      target: { value: "/tmp/broken-folder" },
    });
    fireEvent.click(screen.getByTestId("local-models-import-button"));

    await waitFor(() => {
      expect(screen.getByTestId("local-models-import-error")).toHaveTextContent(
        en.errors.unknown
      );
    });
  });

  it("localizes list load failures via the error code", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        throw mockLocalModelError("io", "disk error");
      }
      return undefined;
    });

    renderPanel();

    await waitFor(() => {
      expect(screen.getByTestId("local-models-load-error")).toHaveTextContent(
        `Could not load local models: ${en.settings.localModels.errors.io}`
      );
    });
  });

  it("choose folder fills the import input with the picked directory without importing", async () => {
    mockListOnly([]);
    vi.mocked(open).mockResolvedValue("/models/my-model");

    renderPanel();
    await screen.findByTestId("local-models-import-input");

    fireEvent.click(screen.getByTestId("local-models-choose-folder"));

    await waitFor(() => {
      expect(screen.getByTestId("local-models-import-input")).toHaveValue(
        "/models/my-model"
      );
    });
    expect(open).toHaveBeenCalledWith({ directory: true, multiple: false });
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "local_model_import",
      expect.anything()
    );
  });

  it("choose folder cancellation leaves the import input unchanged", async () => {
    mockListOnly([]);
    vi.mocked(open).mockResolvedValue(null);

    renderPanel();
    const input = await screen.findByTestId("local-models-import-input");
    fireEvent.change(input, { target: { value: "/tmp/existing" } });

    fireEvent.click(screen.getByTestId("local-models-choose-folder"));

    await waitFor(() => {
      expect(open).toHaveBeenCalledWith({ directory: true, multiple: false });
    });
    expect(input).toHaveValue("/tmp/existing");
    expect(screen.queryByTestId("local-models-import-error")).toBeNull();
  });

  it("choose folder failure shows the per-import error", async () => {
    mockListOnly([]);
    vi.mocked(open).mockRejectedValue(new Error("dialog unavailable"));

    renderPanel();
    await screen.findByTestId("local-models-import-input");

    fireEvent.click(screen.getByTestId("local-models-choose-folder"));

    await waitFor(() => {
      expect(screen.getByTestId("local-models-import-error")).toHaveTextContent(
        "Could not open folder picker: dialog unavailable"
      );
    });
    expect(screen.getByTestId("local-models-import-input")).toHaveValue("");
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "local_model_import",
      expect.anything()
    );
  });

  it("import passes an https manifest URL through and refreshes on success", async () => {
    let imported = false;

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return imported ? [gigaamNotInstalled, brokenModel] : [gigaamNotInstalled];
      }
      if (cmd === "local_model_import") {
        imported = true;
        return {
          ...brokenModel,
          status: {
            status: "installed",
            path: "/tmp/x",
            size: 10,
            verified: true,
          },
        };
      }
      return undefined;
    });

    renderPanel();
    await waitFor(() => {
      expect(screen.getByTestId("local-models-import-input")).toBeInTheDocument();
    });

    fireEvent.change(screen.getByTestId("local-models-import-input"), {
      target: { value: "https://example.com/model/manifest.json" },
    });
    fireEvent.click(screen.getByTestId("local-models-import-button"));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_import", {
        source: "https://example.com/model/manifest.json",
      });
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-custom-broken")
      ).toBeInTheDocument();
    });
    // Input is cleared after a successful import.
    expect(screen.getByTestId("local-models-import-input")).toHaveValue("");
  });
});

describe("SettingsPage local-provider gating (PLAN §4.10)", () => {
  function mockSettingsInvoke(
    config: AppConfig,
    models: LocalModelInfo[]
  ) {
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_config":
          return config;
        case "save_config":
          return undefined;
        case "list_audio_devices":
          return [];
        case "get_llm_providers":
          return [];
        case "get_visualization_themes":
          return [];
        case "local_models_list":
          return models;
        default:
          return undefined;
      }
    });
  }

  async function renderLoadedSettings() {
    render(
      <MemoryRouter
        future={{ v7_startTransition: true, v7_relativeSplatPath: true }}
      >
        <SettingsPage />
      </MemoryRouter>
    );
    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });
  }

  const fieldLabels = () =>
    Array.from(document.querySelectorAll(".settings-field-label")).map(
      (el) => el.textContent
    );

  const getFieldControl = <T extends HTMLElement>(
    labelText: string,
    selector: string
  ): T => {
    const label = screen.getByText(labelText);
    const field = label.closest(".settings-field");
    const control = field?.querySelector(selector) as T | null;
    expect(control).not.toBeNull();
    return control as T;
  };

  beforeEach(() => {
    resetMocks();
    vi.clearAllMocks();
    setupListen();
  });

  it("hides cloud fields and gates translate/language for an active GigaAM (translate=false)", async () => {
    mockSettingsInvoke(
      makeConfig({
        active_provider: "local",
        local_backend: "gigaam-v4-rnnt-int8",
      }),
      [{ ...gigaamInstalled, is_active: true }]
    );

    await renderLoadedSettings();
    await screen.findByTestId("local-models-list");

    // Cloud-only Provider fields are hidden in local mode.
    const labels = fieldLabels();
    expect(labels).not.toContain("Provider");
    expect(labels).not.toContain("API Key");
    expect(labels).not.toContain("Model");
    expect(labels).not.toContain("Custom Endpoint URL");

    // translate_to_english is disabled with an explanatory note.
    await screen.findByTestId("setting-disabled-translate_to_english");
    const translateCheckbox = getFieldControl<HTMLInputElement>(
      "Translate to English",
      'input[type="checkbox"]'
    );
    expect(translateCheckbox).toBeDisabled();
    expect(
      screen.getByTestId("setting-disabled-note-translate_to_english")
    ).toHaveTextContent(
      "Translate to English is not supported by the active local model."
    );

    // Language is restricted to auto + GigaAM's languages (ru, en).
    const languageSelect = getFieldControl<HTMLSelectElement>(
      "Language",
      "select"
    );
    expect(languageSelect).not.toBeDisabled();
    const values = Array.from(languageSelect.options).map((o) => o.value);
    expect(values).toEqual(["auto", "ru", "en"]);
    expect(screen.queryByRole("option", { name: "German" })).toBeNull();

    // Local model management list remains visible.
    expect(
      screen.getByTestId("local-model-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
  });

  it("keeps translate enabled for an active Whisper (translate=true) and restricts language to its languages", async () => {
    mockSettingsInvoke(
      makeConfig({
        active_provider: "local",
        local_backend: "whisper-large-v3-turbo-int8",
      }),
      [
        {
          ...whisperInstalled,
          languages: ["ru", "en", "de"],
          is_active: true,
        },
      ]
    );

    await renderLoadedSettings();
    await screen.findByTestId("local-models-list");
    await waitFor(() => {
      const labels = fieldLabels();
      expect(labels).not.toContain("API Key");
    });

    // Wait until the active model capabilities are fetched (list rendered).
    const translateCheckbox = getFieldControl<HTMLInputElement>(
      "Translate to English",
      'input[type="checkbox"]'
    );
    await waitFor(() => {
      expect(translateCheckbox).not.toBeDisabled();
    });
    expect(
      screen.queryByTestId("setting-disabled-translate_to_english")
    ).toBeNull();

    const languageSelect = getFieldControl<HTMLSelectElement>(
      "Language",
      "select"
    );
    const values = Array.from(languageSelect.options).map((o) => o.value);
    expect(values).toEqual(["auto", "ru", "en", "de"]);
    expect(screen.queryByRole("option", { name: "French" })).toBeNull();
  });

  it("disables translate and language with a note when local is active but no installed model matches", async () => {
    mockSettingsInvoke(
      makeConfig({
        active_provider: "local",
        local_backend: "legacy-backend",
      }),
      [gigaamNotInstalled]
    );

    await renderLoadedSettings();
    await screen.findByTestId("local-models-choose-banner");

    await screen.findByTestId("setting-disabled-translate_to_english");
    const languageWrapper = await screen.findByTestId(
      "setting-disabled-language"
    );
    expect(languageWrapper).toBeInTheDocument();
    expect(
      screen.getByTestId("setting-disabled-note-language")
    ).toHaveTextContent(
      "Select an installed local model to use this setting."
    );
    expect(
      screen.getByTestId("setting-disabled-note-translate_to_english")
    ).toHaveTextContent(
      "Select an installed local model to use this setting."
    );
  });

  it("model Select stays pending until Save and saves active_provider/local_backend", async () => {
    const savedConfigs: AppConfig[] = [];
    mockInvoke.mockImplementation(async (cmd: string, args?: any) => {
      switch (cmd) {
        case "get_config":
          return makeConfig({
            active_provider: "groq",
            local_backend: "gigaam-v4-rnnt-int8",
          });
        case "save_config":
          savedConfigs.push(args.config);
          return undefined;
        case "list_audio_devices":
          return [];
        case "get_llm_providers":
          return [];
        case "get_visualization_themes":
          return [];
        case "local_models_list":
          return [whisperInstalled];
        default:
          return undefined;
      }
    });

    await renderLoadedSettings();
    // Fresh `groq` config opens on Cloud and hides the local panel.
    expect(screen.getByTestId("local-models-mode-cloud")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(screen.queryByTestId("local-models-list")).toBeNull();
    const saveButton = screen.getByRole("button", { name: "Save" });
    expect(saveButton).toBeDisabled();

    // Switching to Local is pending (dirty) and reveals the local panel.
    fireEvent.click(screen.getByTestId("local-models-mode-local"));
    expect(screen.getByTestId("local-models-mode-local")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(await screen.findByTestId("local-models-list")).toBeInTheDocument();
    expect(saveButton).toBeEnabled();

    // Selecting a model is dirty, not an instant backend persist.
    fireEvent.click(
      await screen.findByTestId("local-model-select-whisper-large-v3-turbo-int8")
    );
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "local_model_set_active",
      expect.anything()
    );
    expect(saveButton).toBeEnabled();

    fireEvent.click(saveButton);
    await waitFor(() => expect(savedConfigs.length).toBe(1));
    expect(savedConfigs[0].active_provider).toBe("local");
    expect(savedConfigs[0].local_backend).toBe("whisper-large-v3-turbo-int8");
    await waitFor(() => expect(saveButton).toBeDisabled());
  });

  it("keeps cloud fields, translate and full language options unchanged in cloud mode", async () => {
    mockSettingsInvoke(
      makeConfig({ active_provider: "groq" }),
      [{ ...gigaamInstalled, is_active: true }]
    );

    await renderLoadedSettings();
    await waitFor(() => {
      expect(screen.getByTestId("local-models-mode-cloud")).toHaveAttribute(
        "aria-pressed",
        "true"
      );
    });
    expect(screen.queryByTestId("local-models-list")).toBeNull();
    expect(screen.queryByText("Active")).toBeNull();

    const labels = fieldLabels();
    // Task 6: the informational cloud_provider control is hidden everywhere.
    expect(labels).not.toContain("Provider");
    expect(labels).toContain("API Key");
    expect(labels).toContain("Model");
    expect(labels).toContain("Custom Endpoint URL");

    const translateCheckbox = getFieldControl<HTMLInputElement>(
      "Translate to English",
      'input[type="checkbox"]'
    );
    expect(translateCheckbox).not.toBeDisabled();
    expect(
      screen.queryByTestId("setting-disabled-translate_to_english")
    ).toBeNull();

    const languageSelect = getFieldControl<HTMLSelectElement>(
      "Language",
      "select"
    );
    const values = Array.from(languageSelect.options).map((o) => o.value);
    expect(values).toContain("de");
    expect(values).toContain("fr");
    expect(languageSelect).not.toBeDisabled();
  });

  it("changing the custom endpoint keeps Cloud selected and clears stale errors", async () => {
    let failNextSave = true;
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_config":
          return makeConfig({ active_provider: "groq", api_url_override: "" });
        case "save_config":
          if (failNextSave) {
            failNextSave = false;
            throw new Error("save failed");
          }
          return undefined;
        case "list_audio_devices":
          return [];
        case "get_llm_providers":
          return [];
        case "get_visualization_themes":
          return [];
        case "local_models_list":
          return [];
        default:
          return undefined;
      }
    });

    await renderLoadedSettings();
    expect(screen.getByTestId("local-models-mode-cloud")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    const endpoint = getFieldControl<HTMLInputElement>(
      "Custom Endpoint URL",
      "input"
    );

    // A failed save leaves a stale footer error.
    fireEvent.change(endpoint, {
      target: {
        value: "https://self-hosted.example/v1/audio/transcriptions",
      },
    });
    expect(screen.getByTestId("local-models-mode-cloud")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByTestId("settings-error");

    // Editing the endpoint clears the stale error and keeps Cloud selected.
    fireEvent.change(endpoint, {
      target: {
        value: "https://self-hosted.example/v2/audio/transcriptions",
      },
    });
    expect(screen.queryByTestId("settings-error")).toBeNull();
    expect(screen.getByTestId("local-models-mode-cloud")).toHaveAttribute(
      "aria-pressed",
      "true"
    );
  });

  it("checks catalog updates, shows the update badge/Update action and downloads remote-only entries", async () => {
    const remoteNewer: LocalModelInfo = {
      ...gigaamInstalled,
      name: "GigaAM-v4 remote",
      update_available: true,
    };
    const remoteOnly: LocalModelInfo = {
      ...gigaamNotInstalled,
      id: "remote-only-model",
      name: "Remote Only",
      is_builtin: false,
      update_available: false,
    };
    let updated = false;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return updated
          ? [{ ...remoteNewer, update_available: false }, remoteOnly]
          : [remoteNewer, remoteOnly];
      }
      if (cmd === "local_catalog_refresh") {
        return { models: [remoteNewer, remoteOnly], updates_available: 1 };
      }
      if (cmd === "local_model_install") {
        updated = true;
        return {
          outcome: "installed",
          model: { ...remoteNewer, update_available: false },
        };
      }
      return undefined;
    });

    renderPanel();

    await screen.findByTestId("local-models-list");
    expect(
      screen.getByTestId("local-model-update-badge-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
    expect(
      screen.getByTestId("local-model-update-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
    // Remote-only catalog entries (is_builtin=false, not installed) can be
    // downloaded just like bundled entries.
    expect(
      screen.getByTestId("local-model-download-remote-only-model")
    ).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("local-models-catalog-refresh"));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_catalog_refresh");
    });
    expect(
      await screen.findByTestId("local-models-catalog-notice")
    ).toHaveTextContent("1 update(s) available");

    fireEvent.click(
      screen.getByTestId("local-model-update-gigaam-v4-rnnt-int8")
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install", {
        id: "gigaam-v4-rnnt-int8",
      });
    });
    await waitFor(() => {
      expect(
        screen.queryByTestId("local-model-update-badge-gigaam-v4-rnnt-int8")
      ).toBeNull();
    });
  });

  it("shows an up-to-date notice when catalog refresh finds no updates", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamNotInstalled];
      if (cmd === "local_catalog_refresh") {
        return { models: [gigaamNotInstalled], updates_available: 0 };
      }
      return undefined;
    });

    renderPanel();
    await screen.findByTestId("local-models-list");
    fireEvent.click(screen.getByTestId("local-models-catalog-refresh"));
    expect(
      await screen.findByTestId("local-models-catalog-notice")
    ).toHaveTextContent("Catalog is up to date.");
    expect(screen.queryByTestId("local-models-catalog-error")).toBeNull();
  });

  it("localizes catalog refresh failures without network-blaming copy", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamNotInstalled];
      if (cmd === "local_catalog_refresh") {
        throw mockLocalModelError("catalog_unavailable", "offline");
      }
      return undefined;
    });

    renderPanel();
    await screen.findByTestId("local-models-list");
    fireEvent.click(screen.getByTestId("local-models-catalog-refresh"));
    const alert = await screen.findByTestId("local-models-catalog-error");
    expect(alert).toHaveTextContent(
      en.settings.localModels.errors.catalog_unavailable
    );
    expect(alert).not.toHaveTextContent(/internet/i);
    expect(
      screen.queryByTestId("local-models-catalog-notice")
    ).toBeNull();
  });
});


describe("LocalModelsPanel micro-UX (Task 12)", () => {
  const brokenCatalog: LocalModelInfo = {
    ...gigaamNotInstalled,
    status: {
      status: "broken",
      reason_code: "missing_file",
      reason: "missing file 'encoder.int8.onnx'",
    },
  };

  beforeEach(() => {
    resetMocks();
    vi.clearAllMocks();
    setupListen();
    vi.mocked(open).mockReset();
    vi.mocked(open).mockResolvedValue(null);
  });

  it("offers Re-download + Delete on a broken catalog card, Delete only on an imported one, and one primary", async () => {
    mockListOnly([brokenCatalog, brokenModel]);
    renderPanel();

    await screen.findByTestId("local-models-list");

    const catalogCard = screen.getByTestId("local-model-gigaam-v4-rnnt-int8");
    const redownload = within(catalogCard).getByTestId(
      "local-model-redownload-gigaam-v4-rnnt-int8"
    );
    expect(redownload).toHaveTextContent(en.settings.localModels.redownload);
    expect(
      within(catalogCard).getByTestId(
        "local-model-delete-gigaam-v4-rnnt-int8"
      )
    ).toBeInTheDocument();
    expect(
      within(catalogCard).queryByTestId(
        "local-model-download-gigaam-v4-rnnt-int8"
      )
    ).toBeNull();
    expect(
      catalogCard.querySelectorAll("button.primary")
    ).toHaveLength(1);
    // Broken reason is localized, not a raw verifier string.
    expect(
      screen.getByTestId("local-model-broken-reason-gigaam-v4-rnnt-int8")
    ).toHaveTextContent(en.settings.localModels.errors.missing_file);

    // Imported/custom broken model: Delete only, no dead Re-download.
    const customCard = screen.getByTestId("local-model-custom-broken");
    expect(
      within(customCard).getByTestId("local-model-delete-custom-broken")
    ).toBeInTheDocument();
    expect(
      within(customCard).queryByTestId("local-model-redownload-custom-broken")
    ).toBeNull();
    expect(customCard.querySelectorAll("button.primary")).toHaveLength(0);

    fireEvent.click(redownload);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install", {
        id: "gigaam-v4-rnnt-int8",
      });
    });
  });

  it("does not show the Broken state next to download progress", async () => {
    let resolveInstall!: (outcome: LocalModelInstallOutcome) => void;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [brokenCatalog];
      if (cmd === "local_model_install") {
        return new Promise<LocalModelInstallOutcome>((resolve) => {
          resolveInstall = resolve;
        });
      }
      return undefined;
    });

    renderPanel();
    fireEvent.click(
      await screen.findByTestId("local-model-redownload-gigaam-v4-rnnt-int8")
    );

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-progress-gigaam-v4-rnnt-int8")
      ).toBeInTheDocument();
    });
    expect(
      screen.getByTestId("local-model-status-gigaam-v4-rnnt-int8")
    ).toHaveTextContent("Downloading");
    expect(
      screen.queryByTestId("local-model-broken-reason-gigaam-v4-rnnt-int8")
    ).toBeNull();
    expect(
      screen.queryByTestId("local-model-delete-gigaam-v4-rnnt-int8")
    ).toBeNull();

    await act(async () => {
      resolveInstall({ outcome: "cancelled", id: "gigaam-v4-rnnt-int8" });
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-broken-reason-gigaam-v4-rnnt-int8")
      ).toBeInTheDocument();
    });
  });

  it("renders invalid_manifest reason_code as localized copy without raw JSON", async () => {
    mockListOnly([
      {
        ...brokenModel,
        id: "broken-json",
        name: "broken-json",
        status: {
          status: "broken",
          reason_code: "invalid_manifest",
          reason: "invalid manifest JSON: key must be a string at line 1 column 3",
        },
      },
    ]);
    renderPanel();

    const reason = await screen.findByTestId(
      "local-model-broken-reason-broken-json"
    );
    expect(reason).toHaveTextContent(
      en.settings.localModels.errors.invalid_manifest
    );
    expect(reason).not.toHaveTextContent(/line 1 column/i);
    expect(reason).not.toHaveTextContent(/serde|JSON/i);
    // Raw sanitized detail is still available for tooltip/fallback.
    expect(reason.getAttribute("title")).toContain("invalid manifest JSON");
  });

  it("falls back to sanitized raw reason for an unknown reason_code", async () => {
    mockListOnly([
      {
        ...brokenModel,
        id: "broken-unknown",
        name: "broken-unknown",
        status: {
          status: "broken",
          reason_code: "some_future_code",
          reason: "failed to read /Users/alice/.config/voxis/models/x/manifest.json",
        },
      },
    ]);
    renderPanel();

    const reason = await screen.findByTestId(
      "local-model-broken-reason-broken-unknown"
    );
    expect(reason).toHaveTextContent("failed to read [path]");
    expect(reason).not.toHaveTextContent(/\/Users\/alice/);
  });

  it("collapses long language lists to the first three plus +N", async () => {
    mockListOnly([
      {
        ...whisperInstalled,
        languages: ["ru", "en", "de", "fr", "es", "it"],
      },
    ]);
    renderPanel();

    const languages = await screen.findByTestId(
      "local-model-languages-whisper-large-v3-turbo-int8"
    );
    expect(languages).toHaveTextContent("Languages: ru, en, de +3");
    expect(languages).not.toHaveTextContent(/fr/);
    expect(languages).toHaveAttribute("title", "ru, en, de, fr, es, it");
  });

  it("shows an empty state when no models are available", async () => {
    mockListOnly([]);
    renderPanel();

    expect(await screen.findByTestId("local-models-empty")).toHaveTextContent(
      en.settings.localModels.emptyState
    );
  });

  it("computes On disk from Installed.size, not the catalog size_bytes", async () => {
    mockListOnly([
      {
        ...gigaamInstalled,
        size_bytes: 999_000_000,
        status: {
          status: "installed",
          path: "/tmp/models/gigaam-v4-rnnt-int8",
          size: 200_000_000,
          verified: true,
        },
      },
      brokenModel,
    ]);
    renderPanel();

    expect(
      await screen.findByTestId("local-models-disk-usage")
    ).toHaveTextContent("On disk: 200.0 MB");
  });

  it("reports an unconfigured catalog honestly and hides the refresh button", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamNotInstalled];
      if (cmd === "local_catalog_refresh") {
        throw mockLocalModelError(
          "catalog_not_configured",
          "remote catalog is not configured"
        );
      }
      return undefined;
    });

    renderPanel();
    await screen.findByTestId("local-models-list");
    fireEvent.click(screen.getByTestId("local-models-catalog-refresh"));

    const notice = await screen.findByTestId("local-models-catalog-notice");
    expect(notice).toHaveTextContent(
      en.settings.localModels.catalogNotConfigured
    );
    expect(notice).toHaveTextContent(/not configured in this build/i);
    expect(notice).not.toHaveTextContent(/internet/i);
    expect(screen.queryByTestId("local-models-catalog-refresh")).toBeNull();
    expect(screen.queryByTestId("local-models-catalog-error")).toBeNull();

    // Sticky not-configured state resets on mode switch like other notices.
    fireEvent.click(screen.getByTestId("local-models-mode-cloud"));
    expect(
      screen.getByTestId("local-models-catalog-refresh")
    ).toBeInTheDocument();
    expect(screen.queryByTestId("local-models-catalog-notice")).toBeNull();
  });

  it("shows Importing… without a global 0% progress bar for folder imports", async () => {
    const importedModel: LocalModelInfo = {
      ...brokenModel,
      id: "folder-imported-model",
      status: {
        status: "installed",
        path: "/tmp/models/folder-imported-model",
        size: 10,
        verified: true,
      },
    };
    let resolveImport!: (info: LocalModelInfo) => void;
    let imported = false;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return imported ? [importedModel] : [];
      if (cmd === "local_model_import") {
        return new Promise<LocalModelInfo>((resolve) => {
          resolveImport = (info) => {
            imported = true;
            resolve(info);
          };
        });
      }
      return undefined;
    });

    render(
      <LocalModelsProvider>
        <LocalModelsIndicator />
        <LocalModelsPanel
          config={makeConfig()}
          onChange={vi.fn()}
          onPersistedConfigChange={vi.fn()}
        />
      </LocalModelsProvider>
    );

    const input = await screen.findByTestId("local-models-import-input");
    fireEvent.change(input, { target: { value: "/tmp/local-folder-model" } });
    fireEvent.click(screen.getByTestId("local-models-import-button"));

    const importButton = screen.getByTestId("local-models-import-button");
    await waitFor(() => {
      expect(importButton).toBeDisabled();
      expect(importButton).toHaveTextContent("Importing…");
    });
    expect(screen.queryByTestId("local-models-indicator")).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByText(/0%/)).toBeNull();

    await act(async () => {
      resolveImport(importedModel);
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-folder-imported-model")
      ).toBeInTheDocument();
    });
    expect(screen.queryByTestId("local-models-indicator")).toBeNull();
  });

  it("disables Verify/Delete while a verification is running", async () => {
    let resolveVerify!: () => void;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return [gigaamInstalled, whisperInstalled];
      }
      if (cmd === "local_model_verify") {
        return new Promise<void>((resolve) => {
          resolveVerify = resolve;
        });
      }
      return undefined;
    });

    renderPanel({
      active_provider: "local",
      local_backend: "another-model",
    });
    fireEvent.click(
      await screen.findByTestId(
        "local-model-verify-whisper-large-v3-turbo-int8"
      )
    );

    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-verify-whisper-large-v3-turbo-int8")
      ).toBeDisabled();
    });
    expect(
      screen.getByTestId("local-model-delete-whisper-large-v3-turbo-int8")
    ).toBeDisabled();
    expect(
      screen.getByTestId("local-model-delete-gigaam-v4-rnnt-int8")
    ).toBeDisabled();
    expect(
      screen.getByTestId("local-model-select-gigaam-v4-rnnt-int8")
    ).toBeDisabled();

    await act(async () => {
      resolveVerify();
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-delete-whisper-large-v3-turbo-int8")
      ).not.toBeDisabled();
    });
  });

  it("keeps one primary action per installed card (Select over Update)", async () => {
    mockListOnly([
      { ...gigaamInstalled, update_available: true },
    ]);
    renderPanel({
      active_provider: "local",
      local_backend: "another-model",
    });

    const card = await screen.findByTestId(
      "local-model-gigaam-v4-rnnt-int8"
    );
    const primaries = card.querySelectorAll("button.primary");
    expect(primaries).toHaveLength(1);
    expect(
      screen.getByTestId("local-model-select-gigaam-v4-rnnt-int8")
    ).toHaveClass("primary");
    expect(
      screen.getByTestId("local-model-update-gigaam-v4-rnnt-int8")
    ).toHaveClass("secondary");
  });

  it("localizes import failures for catalog-id collisions, missing paths and raw JSON manifests", async () => {
    mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "local_models_list") return [];
      if (cmd === "local_model_import") {
        const source = (args as { source?: string } | undefined)?.source ?? "";
        if (source.includes("catalog")) {
          throw mockLocalModelError(
            "catalog_id_reserved",
            "model id belongs to catalog"
          );
        }
        if (source.includes("missing")) {
          throw mockLocalModelError("path_not_found", "import folder not found");
        }
        throw mockLocalModelError(
          "invalid_manifest",
          "invalid manifest JSON: key must be a string at line 1 column 3"
        );
      }
      return undefined;
    });

    renderPanel();
    const input = await screen.findByTestId("local-models-import-input");
    const submit = async (source: string, expected: string) => {
      fireEvent.change(input, { target: { value: source } });
      fireEvent.click(screen.getByTestId("local-models-import-button"));
      await waitFor(() => {
        expect(screen.getByTestId("local-models-import-error")).toHaveTextContent(
          expected
        );
      });
    };

    await submit("/tmp/catalog-model", en.settings.localModels.errors.catalog_id_reserved);
    await submit("missing-folder", en.settings.localModels.errors.path_not_found);
    await submit(
      "/tmp/bad-json",
      en.settings.localModels.errors.invalid_manifest
    );
    expect(screen.getByTestId("local-models-import-error")).not.toHaveTextContent(
      /line 1 column/i
    );
  });

  it("offers Re-download on a broken remote-only catalog entry (in_catalog, not bundled)", async () => {
    const remoteCatalogBroken: LocalModelInfo = {
      ...gigaamNotInstalled,
      id: "remote-only-model",
      name: "Remote Only Model",
      is_builtin: false,
      in_catalog: true,
      status: {
        status: "broken",
        reason_code: "missing_file",
        reason: "missing file 'encoder.onnx'",
      },
    };
    mockListOnly([remoteCatalogBroken]);
    renderPanel();

    const card = await screen.findByTestId("local-model-remote-only-model");
    const redownload = within(card).getByTestId(
      "local-model-redownload-remote-only-model"
    );
    expect(redownload).toHaveTextContent(en.settings.localModels.redownload);
    expect(
      within(card).getByTestId("local-model-delete-remote-only-model")
    ).toBeInTheDocument();

    fireEvent.click(redownload);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install", {
        id: "remote-only-model",
      });
    });
  });

  it("renders unsupported architecture, runtime.provider and non-regular-file reason codes", async () => {
    const makeBroken = (
      id: string,
      reason_code: string,
      reason: string
    ): LocalModelInfo => ({
      ...brokenModel,
      id,
      name: id,
      status: { status: "broken", reason_code, reason },
    });
    mockListOnly([
      makeBroken(
        "bad-arch",
        "unsupported_architecture",
        "unsupported architecture 'ctc' (expected one of: nemo_transducer, whisper)"
      ),
      makeBroken(
        "bad-provider",
        "invalid_manifest",
        "unsupported runtime.provider 'cuda' (expected 'cpu' or 'coreml')"
      ),
      makeBroken(
        "not-file",
        "missing_file",
        "file 'encoder.onnx' is not a regular file"
      ),
    ]);
    renderPanel();

    expect(
      await screen.findByTestId("local-model-broken-reason-bad-arch")
    ).toHaveTextContent(en.settings.localModels.errors.unsupported_architecture);
    expect(
      screen.getByTestId("local-model-broken-reason-bad-provider")
    ).toHaveTextContent(en.settings.localModels.errors.invalid_manifest);
    expect(
      screen.getByTestId("local-model-broken-reason-not-file")
    ).toHaveTextContent(en.settings.localModels.errors.missing_file);
  });

  it("keeps the global indicator and Cancel visible for a URL import concurrent with a card download", async () => {
    const importedModel: LocalModelInfo = {
      ...brokenModel,
      id: "url-imported-model",
      name: "URL Imported Model",
      status: {
        status: "installed",
        path: "/tmp/models/url-imported-model",
        size: 10,
        verified: true,
      },
    };
    let resolveInstall!: (outcome: LocalModelInstallOutcome) => void;
    let resolveImport!: (info: LocalModelInfo) => void;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") return [gigaamNotInstalled];
      if (cmd === "local_model_install") {
        return new Promise<LocalModelInstallOutcome>((resolve) => {
          resolveInstall = resolve;
        });
      }
      if (cmd === "local_model_import") {
        return new Promise<LocalModelInfo>((resolve) => {
          resolveImport = resolve;
        });
      }
      return undefined;
    });

    render(
      <LocalModelsProvider>
        <LocalModelsIndicator />
        <LocalModelsPanel
          config={makeConfig()}
          onChange={vi.fn()}
          onPersistedConfigChange={vi.fn()}
        />
      </LocalModelsProvider>
    );

    fireEvent.click(
      await screen.findByTestId("local-model-download-gigaam-v4-rnnt-int8")
    );
    await waitFor(() => {
      expect(document.body).toHaveClass("local-models-inline-progress");
    });

    // Start a URL import while the card download is still running.
    fireEvent.change(screen.getByTestId("local-models-import-input"), {
      target: { value: "https://example.com/model/manifest.json" },
    });
    fireEvent.click(screen.getByTestId("local-models-import-button"));

    await waitFor(() => {
      expect(
        screen.getByTestId("local-models-indicator-url-import")
      ).toBeInTheDocument();
    });
    // Both downloads are listed in the global indicator, and because the URL
    // import has no card row the global indicator must NOT be hidden.
    expect(
      screen.getByTestId("local-models-indicator-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
    expect(document.body).not.toHaveClass("local-models-inline-progress");
    const cancel = screen.getByTestId(
      "local-models-indicator-cancel-url-import"
    );
    expect(cancel).toBeEnabled();
    fireEvent.click(cancel);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install_cancel", {
        id: "url-import",
      });
    });

    await act(async () => {
      resolveInstall({ outcome: "cancelled", id: "gigaam-v4-rnnt-int8" });
      resolveImport(importedModel);
    });
  });

  it("hides the duplicate global bar while card progress is visible and keeps indicator/layout CSS non-shifting", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return [
          {
            ...gigaamNotInstalled,
            status: {
              status: "downloading" as const,
              bytes: 10,
              total: 100,
            },
          },
        ];
      }
      return undefined;
    });

    const { unmount } = renderPanel();
    await screen.findByTestId("local-model-progress-gigaam-v4-rnnt-int8");
    await waitFor(() => {
      expect(document.body).toHaveClass("local-models-inline-progress");
    });
    unmount();
    expect(document.body).not.toHaveClass("local-models-inline-progress");

    const css = readFileSync(
      resolve(process.cwd(), "src/styles/settings.css"),
      "utf8"
    );
    const indicator = css.match(/\.local-models-indicator\s*\{([^}]*)\}/)?.[1] ?? "";
    expect(indicator).toMatch(/position:\s*fixed/);
    expect(css).toMatch(
      /body\.local-models-inline-progress \.local-models-indicator\s*\{[^}]*display:\s*none/
    );
    const card = css.match(/\.local-models-card\s*\{([^}]*)\}/)?.[1] ?? "";
    expect(card).toMatch(/overflow-wrap:\s*anywhere/);
    expect(card).toMatch(/height:\s*auto/);
    expect(card).not.toMatch(/overflow:\s*hidden/);
    expect(css).toMatch(
      /\.local-models-languages\s*\{[^}]*white-space:\s*normal/
    );
  });
});

describe("LocalModelsProvider service + global indicator", () => {
  function IndicatorHarness() {
    return <LocalModelsIndicator />;
  }

  it("restores downloading progress from local_models_list and cancels via the indicator", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return [
          {
            ...gigaamNotInstalled,
            status: {
              status: "downloading" as const,
              bytes: 123_500_000,
              total: 247_000_000,
            },
          },
        ];
      }
      if (cmd === "local_model_install_cancel") return undefined;
      return undefined;
    });

    render(
      <LocalModelsProvider>
        <IndicatorHarness />
      </LocalModelsProvider>
    );

    const item = await screen.findByTestId(
      "local-models-indicator-gigaam-v4-rnnt-int8"
    );
    expect(item).toHaveTextContent(
      "Downloading GigaAM-v4 RNN-T (RU/EN, int8) 50%"
    );

    // Restored progress subscribes to live progress events as well.
    await waitFor(() => expect(progressHandler).not.toBeNull());
    act(() => {
      progressHandler!({
        payload: {
          id: "gigaam-v4-rnnt-int8",
          bytes: 185_250_000,
          total: 247_000_000,
        },
      });
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-models-indicator-gigaam-v4-rnnt-int8")
      ).toHaveTextContent("75%");
    });

    fireEvent.click(
      screen.getByTestId("local-models-indicator-cancel-gigaam-v4-rnnt-int8")
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install_cancel", {
        id: "gigaam-v4-rnnt-int8",
      });
    });
  });

  it("keeps progress and indicator visible after leaving Settings, and restores it on return", async () => {
    let installed = false;
    let resolveInstall!: (outcome: LocalModelInstallOutcome) => void;

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return installed ? [gigaamInstalled] : [gigaamNotInstalled];
      }
      if (cmd === "local_model_install") {
        return new Promise<LocalModelInstallOutcome>((resolve) => {
          resolveInstall = (outcome: LocalModelInstallOutcome) => {
            if (outcome.outcome === "installed") installed = true;
            resolve(outcome);
          };
        });
      }
      return undefined;
    });

    function AppShell() {
      const [showSettings, setShowSettings] = useState(true);
      return (
        <LocalModelsProvider>
          <LocalModelsIndicator />
          <button
            type="button"
            data-testid="toggle-settings"
            onClick={() => setShowSettings((v) => !v)}
          >
            toggle
          </button>
          {showSettings && (
            <LocalModelsPanel
              config={makeConfig()}
              onChange={vi.fn()}
              onPersistedConfigChange={vi.fn()}
            />
          )}
        </LocalModelsProvider>
      );
    }

    render(<AppShell />);

    fireEvent.click(
      await screen.findByTestId("local-model-download-gigaam-v4-rnnt-int8")
    );
    await waitFor(() => expect(progressHandler).not.toBeNull());
    act(() => {
      progressHandler!({
        payload: {
          id: "gigaam-v4-rnnt-int8",
          bytes: 123_500_000,
          total: 247_000_000,
        },
      });
    });
    await waitFor(() => {
      expect(
        screen.getByTestId("local-model-progress-gigaam-v4-rnnt-int8")
      ).toHaveAttribute("aria-valuenow", "50");
    });

    // Leave Settings (panel unmounts): the global indicator keeps showing the
    // download from the shared provider.
    fireEvent.click(screen.getByTestId("toggle-settings"));
    expect(screen.queryByTestId("local-models-list")).toBeNull();
    const indicator = await screen.findByTestId("local-models-indicator");
    expect(indicator).toHaveTextContent(
      "Downloading GigaAM-v4 RNN-T (RU/EN, int8) 50%"
    );

    // Return to Settings: progress is still there (no lost state).
    fireEvent.click(screen.getByTestId("toggle-settings"));
    const progressbar = await screen.findByTestId(
      "local-model-progress-gigaam-v4-rnnt-int8"
    );
    expect(progressbar).toHaveAttribute("aria-valuenow", "50");

    // Cancel from the indicator works while the panel is visible.
    fireEvent.click(
      screen.getByTestId("local-models-indicator-cancel-gigaam-v4-rnnt-int8")
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install_cancel", {
        id: "gigaam-v4-rnnt-int8",
      });
    });

    await act(async () => {
      resolveInstall({ outcome: "cancelled", id: "gigaam-v4-rnnt-int8" });
    });
    await waitFor(() => {
      expect(screen.queryByTestId("local-models-indicator")).toBeNull();
    });
    expect(
      screen.getByTestId("local-model-download-gigaam-v4-rnnt-int8")
    ).toBeInTheDocument();
  });

  it("service install refreshes models, clears downloads and sends a best-effort notification", async () => {
    let installed = false;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return installed ? [gigaamInstalled] : [gigaamNotInstalled];
      }
      if (cmd === "local_model_install") {
        installed = true;
        return { outcome: "installed", model: gigaamInstalled };
      }
      return undefined;
    });

    let captured: LocalModelsService | null = null;
    function Harness() {
      const service = useLocalModelsService();
      captured = service;
      return (
        <WithService
          service={service}
        />
      );
    }
    function WithService({ service }: { service: LocalModelsService }) {
      return (
        <div>
          <span data-testid="harness-count">{service.models.length}</span>
        </div>
      );
    }

    render(
      <LocalModelsProvider>
        <Harness />
      </LocalModelsProvider>
    );
    await waitFor(() => expect(screen.getByTestId("harness-count")).toHaveTextContent("1"));

    let outcome: LocalModelInstallOutcome | null = null;
    await act(async () => {
      outcome = await captured!.install("gigaam-v4-rnnt-int8");
    });
    expect(outcome).toEqual({ outcome: "installed", model: gigaamInstalled });
    expect(captured!.downloads).toEqual({});
    await waitFor(() => {
      const installCalls = mockInvoke.mock.calls.filter(
        ([cmd]) => cmd === "local_models_list"
      );
      expect(installCalls.length).toBeGreaterThanOrEqual(2);
    });
    const notifyCall = mockInvoke.mock.calls.find(
      ([cmd]) => cmd === "plugin:notification|notify"
    );
    expect(notifyCall?.[1]).toMatchObject({
      options: {
        title: "Local model ready",
        body: "GigaAM-v4 RNN-T (RU/EN, int8) was downloaded and is ready to use.",
      },
    });
  });

  it("shows live progress and a working Cancel for a URL import with no other downloads", async () => {
    const importedModel: LocalModelInfo = {
      ...gigaamNotInstalled,
      id: "url-imported-model",
      name: "URL Imported Model",
      size_bytes: 1_000,
      is_builtin: false,
      status: {
        status: "installed",
        path: "/tmp/models/url-imported-model",
        size: 1_000,
        verified: true,
      },
    };
    let imported = false;
    let resolveImport!: (info: LocalModelInfo) => void;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "local_models_list") {
        return imported ? [importedModel] : [];
      }
      if (cmd === "local_model_import") {
        return new Promise<LocalModelInfo>((resolve) => {
          resolveImport = (info: LocalModelInfo) => {
            imported = true;
            resolve(info);
          };
        });
      }
      if (cmd === "local_model_install_cancel") return undefined;
      return undefined;
    });

    render(
      <LocalModelsProvider>
        <LocalModelsIndicator />
        <LocalModelsPanel
          config={makeConfig()}
          onChange={vi.fn()}
          onPersistedConfigChange={vi.fn()}
        />
      </LocalModelsProvider>
    );

    const input = await screen.findByTestId("local-models-import-input");
    fireEvent.change(input, {
      target: { value: "https://example.com/model/manifest.json" },
    });
    fireEvent.click(screen.getByTestId("local-models-import-button"));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_import", {
        source: "https://example.com/model/manifest.json",
      });
    });

    // Even with an empty model list, the seeded URL-import placeholder makes
    // the provider subscribe to progress events. URL imports have no card row,
    // so the global indicator must stay visible on Settings (inline-progress
    // body class must NOT hide it).
    await waitFor(() => expect(progressHandler).not.toBeNull());
    expect(document.body).not.toHaveClass("local-models-inline-progress");
    expect(screen.getByTestId("local-models-indicator")).toBeInTheDocument();
    act(() => {
      progressHandler!({
        payload: { id: "url-imported-model", bytes: 250, total: 1_000 },
      });
    });

    await waitFor(() => {
      expect(
        screen.getByTestId("local-models-indicator-url-imported-model")
      ).toHaveTextContent("Downloading url-imported-model 25%");
    });
    expect(document.body).not.toHaveClass("local-models-inline-progress");
    // The placeholder row is replaced by the manifest id (no duplicate row).
    expect(
      screen.queryByTestId("local-models-indicator-url-import")
    ).toBeNull();

    fireEvent.click(
      screen.getByTestId(
        "local-models-indicator-cancel-url-imported-model"
      )
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("local_model_install_cancel", {
        id: "url-imported-model",
      });
    });

    await act(async () => {
      resolveImport(importedModel);
    });
    await waitFor(() => {
      expect(screen.queryByTestId("local-models-indicator")).toBeNull();
    });
    expect(
      await screen.findByTestId("local-model-url-imported-model")
    ).toBeInTheDocument();
  });
});

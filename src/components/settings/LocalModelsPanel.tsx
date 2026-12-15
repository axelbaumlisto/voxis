import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AppConfig,
  LocalModelInfo,
  LocalModelProgress,
  cancelLocalModelInstall,
  importLocalModel,
  installLocalModel,
  listLocalModels,
  removeLocalModel,
  setActiveLocalModel,
  verifyLocalModel,
} from "../../lib/commands";
import { getErrorMessage } from "../../lib/errors";
import FieldWrapper from "./FieldWrapper";

export interface LocalModelsPanelProps {
  config: AppConfig;
  onChange: (key: string, value: unknown) => void;
  /**
   * Called after a backend command has already persisted config fields
   * (e.g. `local_model_set_active` / active-model removal), so the Settings
   * page can sync its originalConfig and clear stale unsaved-changes state.
   */
  onPersistedConfigChange?: (updates: Partial<AppConfig>) => void;
  /** Optional lift of the refreshed model list (used by SettingsPage gating). */
  onModelsChange?: (models: LocalModelInfo[]) => void;
}

/** Decimal megabytes, matching the catalog labels (247 MB / 1040 MB). */
function formatMb(bytes: number): string {
  return (bytes / 1_000_000).toFixed(1);
}

function progressPercent(progress: LocalModelProgress): number {
  if (progress.total <= 0) {
    return 0;
  }
  return Math.min(100, Math.floor((progress.bytes / progress.total) * 100));
}

function withoutKey<T>(record: Record<string, T>, id: string): Record<string, T> {
  if (!(id in record)) return record;
  const next = { ...record };
  delete next[id];
  return next;
}

/**
 * Settings → Provider panel for local (in-process) ASR models (PLAN §4.10).
 *
 * Self-contained: loads the model list directly via commands.*, subscribes to
 * `local-model-progress` events while downloading, and reports config changes
 * (active provider / active model) through `onChange` so the Settings page's
 * save state stays consistent with what the backend persisted.
 */
function LocalModelsPanel({
  config,
  onChange,
  onPersistedConfigChange,
  onModelsChange,
}: LocalModelsPanelProps) {
  const { t } = useTranslation();
  const importInputId = useId();

  const [models, setModels] = useState<LocalModelInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [importError, setImportError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [installing, setInstalling] = useState<Record<string, boolean>>({});
  const [cancelling, setCancelling] = useState<Record<string, boolean>>({});
  const [verifying, setVerifying] = useState<Record<string, boolean>>({});
  const [verified, setVerified] = useState<Set<string>>(() => new Set());
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [progress, setProgress] = useState<Record<string, LocalModelProgress>>({});
  const [importSource, setImportSource] = useState("");
  const [importing, setImporting] = useState(false);

  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const setCardError = useCallback((id: string, message: string) => {
    setErrors((prev) => ({ ...prev, [id]: message }));
  }, []);

  const clearCardError = useCallback((id: string) => {
    setErrors((prev) => withoutKey(prev, id));
  }, []);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const list = await listLocalModels();
      if (mounted.current) {
        // Defensive: tests/older backends may return undefined for unknown
        // commands; render an empty list instead of crashing.
        const safeList = Array.isArray(list) ? list : [];
        setModels(safeList);
        onModelsChange?.(safeList);
        setLoadError(null);

        // Restore progress for downloads already running (e.g. after remount).
        setInstalling(() => {
          const next: Record<string, boolean> = {};
          for (const model of safeList) {
            if (model.status.status === "downloading") {
              next[model.id] = true;
            }
          }
          return next;
        });
        setProgress((prev) => {
          const next: Record<string, LocalModelProgress> = {};
          for (const model of safeList) {
            if (model.status.status === "downloading") {
              const live = prev[model.id];
              const snapshot = {
                id: model.id,
                bytes: model.status.bytes,
                total: model.status.total,
              };
              next[model.id] =
                live && live.bytes >= snapshot.bytes ? live : snapshot;
            }
          }
          return next;
        });
        setVerified((prev) => {
          const next = new Set<string>();
          for (const id of prev) {
            if (
              safeList.some(
                (m) => m.id === id && m.status.status === "installed"
              )
            ) {
              next.add(id);
            }
          }
          return next;
        });
        setConfirmDeleteId((prev) =>
          prev && safeList.some((m) => m.id === prev) ? prev : null
        );
      }
    } catch (err) {
      if (mounted.current) {
        setLoadError(getErrorMessage(err));
      }
    } finally {
      if (mounted.current) {
        setLoading(false);
      }
    }
  }, [onModelsChange]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Progress events: { id, bytes, total } emitted ~10 Hz during downloads.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<LocalModelProgress>("local-model-progress", (event) => {
      const payload = event.payload;
      if (!payload || !payload.id) return;
      setProgress((prev) => ({ ...prev, [payload.id]: payload }));
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // Non-Tauri environment (tests/plain browser) — progress stays static.
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const isLocalActive = config.active_provider === "local";
  const activeBackend = config.local_backend ?? "";
  const activeModelInstalled = models.some(
    (m) => m.id === activeBackend && m.status.status === "installed"
  );

  const anyInstalling = models.some(
    (m) => Boolean(installing[m.id]) || m.status.status === "downloading"
  );

  const installedSize = models.reduce(
    (sum, m) => sum + (m.status.status === "installed" ? m.status.size : 0),
    0
  );

  const handleModeChange = (mode: "cloud" | "local") => {
    onChange("active_provider", mode === "local" ? "local" : "groq");
  };

  const handleDownload = async (model: LocalModelInfo) => {
    const id = model.id;
    clearCardError(id);
    setNotice(null);
    setConfirmDeleteId(null);
    setInstalling((prev) => ({ ...prev, [id]: true }));
    setProgress((prev) => ({
      ...prev,
      [id]: { id, bytes: 0, total: model.size_bytes },
    }));
    let installedId: string | null = null;
    try {
      const outcome = await installLocalModel(id);
      if (outcome?.outcome === "cancelled") {
        if (mounted.current) {
          setNotice(t("settings.localModels.downloadCancelled"));
        }
      } else if (outcome?.outcome === "installed") {
        installedId = outcome.model?.id ?? id;
      }
      if (mounted.current) {
        await refresh();
        const verifiedId = installedId;
        if (verifiedId) {
          setVerified((prev) => new Set(prev).add(verifiedId));
        }
      }
    } catch (err) {
      if (mounted.current) {
        setCardError(id, getErrorMessage(err));
      }
    } finally {
      if (mounted.current) {
        setInstalling((prev) => withoutKey(prev, id));
        setProgress((prev) => withoutKey(prev, id));
        setCancelling((prev) => withoutKey(prev, id));
      }
    }
  };

  const handleCancel = async (id: string) => {
    clearCardError(id);
    setNotice(null);
    setCancelling((prev) => ({ ...prev, [id]: true }));
    try {
      await cancelLocalModelInstall(id);
    } catch (err) {
      if (mounted.current) {
        setCancelling((prev) => withoutKey(prev, id));
        setCardError(id, getErrorMessage(err));
      }
    }
  };

  const handleSelect = async (id: string) => {
    clearCardError(id);
    setNotice(null);
    setConfirmDeleteId(null);
    try {
      await setActiveLocalModel(id);
      onChange("active_provider", "local");
      onChange("local_backend", id);
      onPersistedConfigChange?.({
        active_provider: "local",
        local_backend: id,
      });
      await refresh();
    } catch (err) {
      if (mounted.current) {
        setCardError(id, getErrorMessage(err));
      }
    }
  };

  const handleVerify = async (id: string) => {
    clearCardError(id);
    setNotice(null);
    setVerifying((prev) => ({ ...prev, [id]: true }));
    try {
      await verifyLocalModel(id);
      if (mounted.current) {
        setVerified((prev) => new Set(prev).add(id));
      }
    } catch (err) {
      if (mounted.current) {
        setCardError(
          id,
          t("settings.localModels.verifyFailed", {
            error: getErrorMessage(err),
          })
        );
      }
    } finally {
      if (mounted.current) {
        setVerifying((prev) => withoutKey(prev, id));
      }
    }
  };

  const handleDelete = async (model: LocalModelInfo) => {
    setConfirmDeleteId(null);
    clearCardError(model.id);
    setNotice(null);
    try {
      await removeLocalModel(model.id);
      const wasActive =
        model.is_active ||
        (config.active_provider === "local" && config.local_backend === model.id);
      if (wasActive) {
        onChange("active_provider", "groq");
        onPersistedConfigChange?.({ active_provider: "groq" });
      }
      if (mounted.current) {
        setVerified((prev) => {
          const next = new Set(prev);
          next.delete(model.id);
          return next;
        });
      }
      await refresh();
    } catch (err) {
      if (mounted.current) {
        setCardError(model.id, getErrorMessage(err));
      }
    }
  };

  const handleChooseFolder = async () => {
    setImportError(null);
    try {
      const selected = await open({ directory: true, multiple: false });
      if (typeof selected === "string" && mounted.current) {
        setImportSource(selected);
      }
    } catch (err) {
      if (mounted.current) {
        setImportError(
          t("settings.localModels.chooseFolderFailed", {
            error: getErrorMessage(err),
          })
        );
      }
    }
  };

  const handleImport = async (e: FormEvent) => {
    e.preventDefault();
    setImportError(null);
    setImporting(true);
    try {
      await importLocalModel(importSource.trim());
      if (mounted.current) {
        setImportSource("");
      }
      await refresh();
    } catch (err) {
      if (mounted.current) {
        setImportError(getErrorMessage(err));
      }
    } finally {
      if (mounted.current) {
        setImporting(false);
      }
    }
  };

  const mode = isLocalActive ? "local" : "cloud";

  return (
    <div className="local-models-panel">
      <FieldWrapper
        label={t("settings.transcriptionSource")}
        description={t("settings.transcriptionSourceDesc")}
      >
        <div
          role="group"
          aria-label={t("settings.transcriptionSource")}
          style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap" }}
        >
          <button
            type="button"
            className={mode === "cloud" ? "primary" : "secondary"}
            aria-pressed={mode === "cloud"}
            data-testid="local-models-mode-cloud"
            onClick={() => handleModeChange("cloud")}
          >
            {t("settings.localModels.cloud")}
          </button>
          <button
            type="button"
            className={mode === "local" ? "primary" : "secondary"}
            aria-pressed={mode === "local"}
            data-testid="local-models-mode-local"
            onClick={() => handleModeChange("local")}
          >
            {t("settings.localModels.local")}
          </button>
        </div>
      </FieldWrapper>

      {isLocalActive && !loading && models.length > 0 && !activeModelInstalled && (
        <p
          role="status"
          data-testid="local-models-choose-banner"
          style={{
            margin: 0,
            padding: "0.5rem",
            border: "1px solid var(--warning, var(--border))",
            color: "var(--warning, var(--fg))",
            fontSize: "var(--font-sm)",
          }}
        >
          {t("settings.localModels.chooseModelBanner")}
        </p>
      )}

      <div className="settings-field">
        <label className="settings-field-label">
          {t("settings.localModels.title")}
        </label>

        {loadError && (
          <p
            role="alert"
            data-testid="local-models-load-error"
            style={{ color: "var(--error)" }}
          >
            {t("settings.localModels.loadFailed", { error: loadError })}
          </p>
        )}

        {notice && (
          <p
            role="status"
            className="local-models-notice"
            data-testid="local-models-notice"
          >
            {notice}
          </p>
        )}

        {loading && models.length === 0 && (
          <p style={{ color: "var(--fg-muted)" }}>
            {t("settings.localModels.loading")}
          </p>
        )}

        {!loading && models.length > 0 && (
          <p
            className="local-models-disk-usage"
            data-testid="local-models-disk-usage"
          >
            {t("settings.localModels.onDisk", {
              size: formatMb(installedSize),
            })}
          </p>
        )}

        {models.length > 0 && (
          <ul data-testid="local-models-list" className="local-models-list">
            {models.map((model) => {
              const status = model.status;
              const isDownloading = status.status === "downloading";
              const isInstalling =
                Boolean(installing[model.id]) || isDownloading;
              const isCancelling = Boolean(cancelling[model.id]);
              const isVerifying = Boolean(verifying[model.id]);
              const isVerified = verified.has(model.id);
              const isConfirmingDelete = confirmDeleteId === model.id;
              const currentProgress =
                progress[model.id] ??
                (isDownloading
                  ? {
                      id: model.id,
                      bytes: status.bytes,
                      total: status.total,
                    }
                  : undefined);
              const percent = currentProgress
                ? progressPercent(currentProgress)
                : 0;
              const languagesLabel =
                model.languages.length > 0
                  ? model.languages.join(", ")
                  : t("settings.localModels.noLanguages");

              return (
                <li
                  key={model.id}
                  data-testid={`local-model-${model.id}`}
                  className="local-models-card"
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: "0.5rem",
                      flexWrap: "wrap",
                    }}
                  >
                    <strong>{model.name}</strong>
                    <span
                      data-testid={`local-model-status-${model.id}`}
                      style={{ fontSize: "var(--font-xs)" }}
                    >
                      {status.status === "not_installed" &&
                        t("settings.localModels.statusNotInstalled")}
                      {status.status === "installed" &&
                        t("settings.localModels.statusInstalled")}
                      {status.status === "broken" &&
                        t("settings.localModels.statusBroken")}
                      {status.status === "downloading" &&
                        t("settings.localModels.statusDownloading")}
                    </span>
                    {status.status === "installed" && isVerified && (
                      <span
                        className="local-models-badge-verified"
                        data-testid={`local-model-verified-${model.id}`}
                      >
                        {t("settings.localModels.verified")}
                      </span>
                    )}
                  </div>

                  {status.status === "broken" && (
                    <span
                      data-testid={`local-model-broken-reason-${model.id}`}
                      style={{
                        color: "var(--error)",
                        fontSize: "var(--font-xs)",
                      }}
                    >
                      {status.reason}
                    </span>
                  )}

                  {errors[model.id] && (
                    <p
                      role="alert"
                      className="local-models-error"
                      data-testid={`local-model-error-${model.id}`}
                    >
                      {errors[model.id]}
                    </p>
                  )}

                  <div
                    style={{
                      display: "flex",
                      flexWrap: "wrap",
                      gap: "0.5rem",
                      fontSize: "var(--font-xs)",
                      color: "var(--fg-muted)",
                    }}
                  >
                    <span>
                      {t("settings.localModels.sizeMb", {
                        size: formatMb(model.size_bytes),
                      })}
                    </span>
                    {model.license && (
                      <span>
                        {t("settings.localModels.license", {
                          license: model.license,
                        })}
                      </span>
                    )}
                    <span>
                      {model.is_builtin
                        ? t("settings.localModels.builtin")
                        : t("settings.localModels.userModel")}
                    </span>
                  </div>

                  <div
                    style={{
                      display: "flex",
                      flexWrap: "wrap",
                      gap: "0.5rem",
                      fontSize: "var(--font-xs)",
                    }}
                  >
                    <span
                      data-testid={`local-model-languages-${model.id}`}
                      style={{
                        color: "var(--fg-muted)",
                        opacity: model.languages.length > 0 ? 1 : 0.5,
                      }}
                    >
                      {t("settings.localModels.languages", {
                        languages: languagesLabel,
                      })}
                    </span>
                    <span
                      data-testid={`local-model-translate-${model.id}`}
                      style={{
                        color: "var(--fg-muted)",
                        opacity: model.capabilities.translate ? 1 : 0.5,
                      }}
                    >
                      {model.capabilities.translate
                        ? t("settings.localModels.translateSupported")
                        : t("settings.localModels.translateUnsupported")}
                    </span>
                  </div>

                  {isInstalling && (
                    <div className="local-models-progress">
                      <div
                        role="progressbar"
                        aria-valuemin={0}
                        aria-valuemax={100}
                        aria-valuenow={percent}
                        data-testid={`local-model-progress-${model.id}`}
                        className="local-models-progress-track"
                      >
                        <div
                          className="local-models-progress-fill"
                          style={{ width: `${percent}%` }}
                        />
                      </div>
                      <span>
                        {t("settings.localModels.downloading", {
                          percent,
                          done: formatMb(currentProgress?.bytes ?? 0),
                          total: formatMb(
                            currentProgress?.total ?? model.size_bytes
                          ),
                        })}
                      </span>
                      <button
                        type="button"
                        className="secondary"
                        data-testid={`local-model-cancel-${model.id}`}
                        disabled={isCancelling}
                        onClick={() => handleCancel(model.id)}
                      >
                        {isCancelling
                          ? t("settings.localModels.cancelling")
                          : t("settings.localModels.cancel")}
                      </button>
                    </div>
                  )}

                  {!isInstalling && isConfirmingDelete && (
                    <div className="local-models-confirm">
                      <span>
                        {t("settings.localModels.deleteConfirm", {
                          name: model.name,
                        })}
                      </span>
                      <button
                        type="button"
                        className="danger"
                        data-testid={`local-model-delete-confirm-${model.id}`}
                        disabled={anyInstalling}
                        onClick={() => handleDelete(model)}
                      >
                        {t("settings.localModels.deleteConfirmYes")}
                      </button>
                      <button
                        type="button"
                        className="secondary"
                        data-testid={`local-model-delete-cancel-${model.id}`}
                        disabled={anyInstalling}
                        onClick={() => setConfirmDeleteId(null)}
                      >
                        {t("settings.localModels.deleteConfirmNo")}
                      </button>
                    </div>
                  )}

                  {!isInstalling && !isConfirmingDelete && (
                    <div
                      style={{
                        display: "flex",
                        gap: "0.5rem",
                        flexWrap: "wrap",
                        marginTop: "0.25rem",
                      }}
                    >
                      {status.status !== "installed" && model.is_builtin && (
                        <button
                          type="button"
                          className="primary"
                          data-testid={`local-model-download-${model.id}`}
                          disabled={anyInstalling}
                          onClick={() => handleDownload(model)}
                        >
                          {t("settings.localModels.download")}
                        </button>
                      )}
                      {status.status === "installed" &&
                        (model.is_active ? (
                          <span
                            data-testid={`local-model-active-${model.id}`}
                            style={{ fontSize: "var(--font-sm)" }}
                          >
                            {t("settings.localModels.active")}
                          </span>
                        ) : (
                          <button
                            type="button"
                            className="primary"
                            data-testid={`local-model-select-${model.id}`}
                            disabled={anyInstalling}
                            onClick={() => handleSelect(model.id)}
                          >
                            {t("settings.localModels.select")}
                          </button>
                        ))}
                      {status.status === "installed" && (
                        <button
                          type="button"
                          className="secondary"
                          data-testid={`local-model-verify-${model.id}`}
                          disabled={anyInstalling || isVerifying}
                          onClick={() => handleVerify(model.id)}
                        >
                          {isVerifying
                            ? t("settings.localModels.verifying")
                            : t("settings.localModels.verify")}
                        </button>
                      )}
                      {status.status !== "not_installed" && (
                        <button
                          type="button"
                          className="danger"
                          data-testid={`local-model-delete-${model.id}`}
                          disabled={anyInstalling}
                          onClick={() => {
                            clearCardError(model.id);
                            setConfirmDeleteId(model.id);
                          }}
                        >
                          {t("settings.localModels.delete")}
                        </button>
                      )}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}

        <form
          onSubmit={handleImport}
          style={{
            display: "flex",
            flexDirection: "column",
            gap: "0.25rem",
            marginTop: "0.25rem",
          }}
        >
          <label
            htmlFor={importInputId}
            className="settings-field-label"
            style={{ fontSize: "var(--font-sm)" }}
          >
            {t("settings.localModels.importLabel")}
          </label>
          <div style={{ display: "flex", gap: "0.5rem" }}>
            <input
              id={importInputId}
              type="text"
              className="settings-field-input"
              value={importSource}
              onChange={(e) => setImportSource(e.target.value)}
              placeholder={t("settings.localModels.importPlaceholder")}
              data-testid="local-models-import-input"
              style={{ flex: 1 }}
            />
            <button
              type="button"
              className="secondary"
              onClick={() => void handleChooseFolder()}
              data-testid="local-models-choose-folder"
            >
              {t("settings.localModels.chooseFolder")}
            </button>
            <button
              type="submit"
              className="secondary"
              disabled={importing}
              data-testid="local-models-import-button"
            >
              {importing
                ? t("settings.localModels.importing")
                : t("settings.localModels.import")}
            </button>
          </div>
          {importError && (
            <p
              role="alert"
              className="local-models-error"
              data-testid="local-models-import-error"
            >
              {importError}
            </p>
          )}
        </form>
      </div>
    </div>
  );
}

export default LocalModelsPanel;

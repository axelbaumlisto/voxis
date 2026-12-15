import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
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
} from "../../lib/commands";
import { getErrorMessage } from "../../lib/errors";
import FieldWrapper from "./FieldWrapper";

export interface LocalModelsPanelProps {
  config: AppConfig;
  onChange: (key: string, value: unknown) => void;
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
  onModelsChange,
}: LocalModelsPanelProps) {
  const { t } = useTranslation();
  const importInputId = useId();

  const [models, setModels] = useState<LocalModelInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [installing, setInstalling] = useState<Record<string, boolean>>({});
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

  const handleModeChange = (mode: "cloud" | "local") => {
    onChange("active_provider", mode === "local" ? "local" : "groq");
  };

  const handleDownload = async (model: LocalModelInfo) => {
    setActionError(null);
    setInstalling((prev) => ({ ...prev, [model.id]: true }));
    setProgress((prev) => ({
      ...prev,
      [model.id]: { id: model.id, bytes: 0, total: model.size_bytes },
    }));
    try {
      await installLocalModel(model.id);
      await refresh();
    } catch (err) {
      if (mounted.current) {
        setActionError(getErrorMessage(err));
      }
    } finally {
      if (mounted.current) {
        setInstalling((prev) => {
          const next = { ...prev };
          delete next[model.id];
          return next;
        });
        setProgress((prev) => {
          const next = { ...prev };
          delete next[model.id];
          return next;
        });
      }
    }
  };

  const handleCancel = async (id: string) => {
    setActionError(null);
    try {
      await cancelLocalModelInstall(id);
    } catch (err) {
      setActionError(getErrorMessage(err));
    }
  };

  const handleSelect = async (id: string) => {
    setActionError(null);
    try {
      await setActiveLocalModel(id);
      onChange("active_provider", "local");
      onChange("local_backend", id);
      await refresh();
    } catch (err) {
      setActionError(getErrorMessage(err));
    }
  };

  const handleDelete = async (model: LocalModelInfo) => {
    const confirmed = window.confirm(
      t("settings.localModels.deleteConfirm", { name: model.name })
    );
    if (!confirmed) return;
    setActionError(null);
    try {
      await removeLocalModel(model.id);
      const wasActive =
        model.is_active ||
        (config.active_provider === "local" && config.local_backend === model.id);
      if (wasActive) {
        onChange("active_provider", "groq");
      }
      await refresh();
    } catch (err) {
      setActionError(getErrorMessage(err));
    }
  };

  const handleImport = async (e: FormEvent) => {
    e.preventDefault();
    setActionError(null);
    setImporting(true);
    try {
      await importLocalModel(importSource.trim());
      if (mounted.current) {
        setImportSource("");
      }
      await refresh();
    } catch (err) {
      if (mounted.current) {
        setActionError(getErrorMessage(err));
      }
    } finally {
      if (mounted.current) {
        setImporting(false);
      }
    }
  };

  const mode = isLocalActive ? "local" : "cloud";

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "0.75rem" }}>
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

        {actionError && (
          <p
            role="alert"
            data-testid="local-models-error"
            style={{ color: "var(--error)" }}
          >
            {t("settings.localModels.actionFailed", { error: actionError })}
          </p>
        )}

        {loading && models.length === 0 && (
          <p style={{ color: "var(--fg-muted)" }}>
            {t("settings.localModels.loading")}
          </p>
        )}

        {models.length > 0 && (
          <ul
            data-testid="local-models-list"
            style={{
              listStyle: "none",
              margin: 0,
              padding: 0,
              display: "flex",
              flexDirection: "column",
              gap: "0.5rem",
            }}
          >
            {models.map((model) => {
              const status = model.status;
              const isInstalling = Boolean(installing[model.id]);
              const currentProgress = progress[model.id];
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
                  style={{
                    border: "1px solid var(--border)",
                    padding: "0.5rem",
                    display: "flex",
                    flexDirection: "column",
                    gap: "0.25rem",
                  }}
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
                    </span>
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
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "0.5rem",
                      }}
                    >
                      <div
                        role="progressbar"
                        aria-valuemin={0}
                        aria-valuemax={100}
                        aria-valuenow={percent}
                        data-testid={`local-model-progress-${model.id}`}
                        style={{
                          flex: 1,
                          height: 8,
                          background: "var(--bg-panel)",
                          border: "1px solid var(--border)",
                        }}
                      >
                        <div
                          style={{
                            width: `${percent}%`,
                            height: "100%",
                            background: "var(--accent)",
                          }}
                        />
                      </div>
                      <span style={{ fontSize: "var(--font-xs)" }}>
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
                        onClick={() => handleCancel(model.id)}
                      >
                        {t("settings.localModels.cancel")}
                      </button>
                    </div>
                  )}

                  {!isInstalling && (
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
                            onClick={() => handleSelect(model.id)}
                          >
                            {t("settings.localModels.select")}
                          </button>
                        ))}
                      {status.status !== "not_installed" && (
                        <button
                          type="button"
                          className="secondary"
                          data-testid={`local-model-delete-${model.id}`}
                          onClick={() => handleDelete(model)}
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
        </form>
      </div>
    </div>
  );
}

export default LocalModelsPanel;

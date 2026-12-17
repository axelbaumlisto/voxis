import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { AppConfig, LocalModelInfo } from "../../lib/commands";
import {
  brokenReasonText,
  localModelErrorText,
} from "../../lib/localModelErrors";
import { parseAppError, sanitizeErrorDetail } from "../../lib/errors";
import {
  LocalModelsProvider,
  useLocalModelsService,
  useOptionalLocalModelsService,
} from "../../hooks/useLocalModels";
import ConfirmDialog from "../ConfirmDialog";
import FieldWrapper from "./FieldWrapper";

export interface LocalModelsPanelProps {
  config: AppConfig;
  onChange: (key: string, value: unknown) => void;
  /**
   * Called after a backend command has already persisted config fields
   * (e.g. active-model removal), so the Settings page can sync its
   * originalConfig and clear stale unsaved-changes state.
   */
  onPersistedConfigChange?: (updates: Partial<AppConfig>) => void;
  /** Optional lift of the refreshed model list (used by SettingsPage gating). */
  onModelsChange?: (models: LocalModelInfo[]) => void;
}

/** Decimal megabytes, matching the catalog labels (247 MB / 1040 MB). */
function formatMb(bytes: number): string {
  return (bytes / 1_000_000).toFixed(1);
}

function progressPercent(progress: { bytes: number; total: number }): number {
  if (progress.total <= 0) {
    return 0;
  }
  return Math.min(100, Math.floor((progress.bytes / progress.total) * 100));
}

/** Collapse long catalog language lists to the first three + "+N". */
function summarizeLanguages(languages: string[]): string {
  const visible = languages.slice(0, 3).join(", ");
  const hidden = languages.length - 3;
  return hidden > 0 ? `${visible} +${hidden}` : visible;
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
 * State/actions come from the app-level `LocalModelsService` (same owner as
 * the global download indicator), so a download keeps running and its
 * progress is still shown after navigating away from Settings and back. This
 * component only owns transient per-card UI state (errors, inline delete
 * confirmation, form input). Verification state comes from the backend list
 * (`status.verified`) so the badge survives remounts/restarts.
 */
function LocalModelsPanelWithService({
  config,
  onChange,
  onPersistedConfigChange,
  onModelsChange,
}: LocalModelsPanelProps) {
  const { t } = useTranslation();
  const importInputId = useId();
  const service = useLocalModelsService();
  const { models, loading, loadError, downloads, anyDownloading } = service;

  const [errors, setErrors] = useState<Record<string, string>>({});
  const [importError, setImportError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState<Record<string, boolean>>({});
  const [verifying, setVerifying] = useState<Record<string, boolean>>({});
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [importSource, setImportSource] = useState("");
  const [importing, setImporting] = useState(false);
  const [catalogChecking, setCatalogChecking] = useState(false);
  const [catalogNotice, setCatalogNotice] = useState<string | null>(null);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [catalogNotConfigured, setCatalogNotConfigured] = useState(false);

  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  // Lift refreshed models to SettingsPage (registry gating predicates).
  useEffect(() => {
    onModelsChange?.(models);
  }, [models, onModelsChange]);

  const setCardError = useCallback((id: string, message: string) => {
    setErrors((prev) => ({ ...prev, [id]: message }));
  }, []);

  const clearCardError = useCallback((id: string) => {
    setErrors((prev) => withoutKey(prev, id));
  }, []);

  const confirmDeleteModel =
    models.find((m) => m.id === confirmDeleteId) ?? null;
  const isLocalActive = config.active_provider === "local";
  const activeBackend = config.local_backend ?? "";
  const activeModelInstalled = models.some(
    (m) => m.id === activeBackend && m.status.status === "installed"
  );
  const hasInstalledModels = models.some(
    (m) => m.status.status === "installed"
  );

  // Revalidate the on-disk model list whenever Settings mounts/remounts or the
  // window regains focus, so external deletions/repairs are reflected without
  // restarting the app. Only needed while the local panel is visible.
  const { refresh } = service;
  useEffect(() => {
    if (!isLocalActive) return;
    void refresh();
    const onFocus = () => {
      void refresh();
    };
    window.addEventListener("focus", onFocus);
    // A successful Save can change the persisted active provider/backend;
    // refresh so backend-derived flags (e.g. `is_active` for deletion) match.
    window.addEventListener("config-saved", onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("config-saved", onFocus);
    };
  }, [refresh, isLocalActive]);

  const anyInstalling =
    anyDownloading || models.some((m) => m.status.status === "downloading");
  const anyVerifying = Object.values(verifying).some(Boolean);
  const anyBusy = anyInstalling || anyVerifying;

  // Only hide the app-wide indicator when EVERY active download has a visible
  // model card showing that same inline progress. URL imports (and any other
  // download without a card row, e.g. concurrent with a card download) have no
  // inline surface, so they keep the global indicator + Cancel visible.
  const activeDownloadIds = Array.from(
    new Set([
      ...Object.keys(downloads),
      ...models
        .filter((m) => m.status.status === "downloading")
        .map((m) => m.id),
    ])
  );
  const visibleCardIds = new Set(models.map((m) => m.id));
  const hasInlineProgress =
    isLocalActive &&
    activeDownloadIds.length > 0 &&
    activeDownloadIds.every((id) => visibleCardIds.has(id));
  useEffect(() => {
    const className = "local-models-inline-progress";
    if (hasInlineProgress) {
      document.body.classList.add(className);
    } else {
      document.body.classList.remove(className);
    }
    return () => {
      document.body.classList.remove(className);
    };
  }, [hasInlineProgress]);

  // "On disk" uses the verified on-disk size reported by Installed { size },
  // never the catalog's declared size_bytes.
  const installedSize = models.reduce(
    (sum, m) => sum + (m.status.status === "installed" ? m.status.size : 0),
    0
  );

  const handleModeChange = (mode: "cloud" | "local") => {
    // Switching provider clears stale panel errors/notices from the old mode.
    setErrors({});
    setNotice(null);
    setImportError(null);
    setCatalogError(null);
    setCatalogNotice(null);
    setCatalogNotConfigured(false);
    setConfirmDeleteId(null);
    onChange("active_provider", mode === "local" ? "local" : "groq");
  };

  const handleCheckCatalog = async () => {
    setCatalogNotice(null);
    setCatalogError(null);
    setCatalogChecking(true);
    try {
      const result = await service.refreshCatalog();
      if (mounted.current) {
        const updates = result.updates_available;
        setCatalogNotice(
          updates > 0
            ? t("settings.localModels.catalogUpdatedWithUpdates", {
                count: updates,
              })
            : t("settings.localModels.catalogUpToDate")
        );
      }
    } catch (err) {
      if (mounted.current) {
        if (parseAppError(err).code === "catalog_not_configured") {
          setCatalogNotConfigured(true);
          setCatalogError(null);
        } else {
          setCatalogError(localModelErrorText(t, err));
        }
      }
    } finally {
      if (mounted.current) {
        setCatalogChecking(false);
      }
    }
  };

  const handleDownload = async (model: LocalModelInfo) => {
    const id = model.id;
    clearCardError(id);
    setNotice(null);
    setConfirmDeleteId(null);
    try {
      const outcome = await service.install(id);
      if (outcome?.outcome === "cancelled") {
        if (mounted.current) {
          setNotice(t("settings.localModels.downloadCancelled"));
        }
      }
    } catch (err) {
      if (mounted.current) {
        setCardError(id, localModelErrorText(t, err));
      }
    } finally {
      if (mounted.current) {
        setCancelling((prev) => withoutKey(prev, id));
      }
    }
  };

  const handleCancel = async (id: string) => {
    clearCardError(id);
    setNotice(null);
    setCancelling((prev) => ({ ...prev, [id]: true }));
    try {
      await service.cancel(id);
    } catch (err) {
      if (mounted.current) {
        setCancelling((prev) => withoutKey(prev, id));
        setCardError(id, localModelErrorText(t, err));
      }
    }
  };

  const handleSelect = (id: string) => {
    clearCardError(id);
    setNotice(null);
    setConfirmDeleteId(null);
    // Select is a pending Settings edit: it marks the form dirty and only
    // takes effect after Save (no instant backend persist).
    onChange("active_provider", "local");
    onChange("local_backend", id);
  };

  const handleVerify = async (id: string) => {
    clearCardError(id);
    setNotice(null);
    setVerifying((prev) => ({ ...prev, [id]: true }));
    try {
      // The service refreshes the list on success/failure; the badge is
      // derived from `status.verified` in the refreshed list.
      await service.verify(id);
    } catch (err) {
      if (mounted.current) {
        setCardError(
          id,
          t("settings.localModels.verifyFailed", {
            error: localModelErrorText(t, err),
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
      await service.remove(model.id);
      const draftActive =
        config.active_provider === "local" && config.local_backend === model.id;
      if (draftActive) {
        onChange("active_provider", "groq");
      }
      // Backend resets the persisted provider to cloud only when the removed
      // model was the persisted active one (`is_active` comes from config.db).
      if (model.is_active) {
        onPersistedConfigChange?.({ active_provider: "groq" });
      }
    } catch (err) {
      if (mounted.current) {
        setCardError(model.id, localModelErrorText(t, err));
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
            error: localModelErrorText(t, err),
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
      await service.importModel(importSource.trim());
      if (mounted.current) {
        setImportSource("");
      }
    } catch (err) {
      if (mounted.current) {
        setImportError(localModelErrorText(t, err));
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
          {hasInstalledModels
            ? t("settings.localModels.chooseModelBanner")
            : t("settings.localModels.chooseModelBannerNoneInstalled")}
        </p>
      )}

      {isLocalActive && (
      <div className="settings-field">
        <label className="settings-field-label">
          {t("settings.localModels.title")}
        </label>

        {Boolean(loadError) && (
          <p
            role="alert"
            data-testid="local-models-load-error"
            style={{ color: "var(--error)" }}
          >
            {t("settings.localModels.loadFailed", {
              error: localModelErrorText(t, loadError),
            })}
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

        {!loading && models.length === 0 && !loadError && (
          <p className="local-models-empty" data-testid="local-models-empty">
            {t("settings.localModels.emptyState")}
          </p>
        )}

        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "0.5rem",
            flexWrap: "wrap",
          }}
        >
          {!loading && installedSize > 0 && (
            <p
              className="local-models-disk-usage"
              data-testid="local-models-disk-usage"
            >
              {t("settings.localModels.onDisk", {
                size: formatMb(installedSize),
              })}
            </p>
          )}
          {catalogNotConfigured ? (
            <p
              role="status"
              className="local-models-notice"
              data-testid="local-models-catalog-notice"
            >
              {t("settings.localModels.catalogNotConfigured")}
            </p>
          ) : (
            <button
              type="button"
              className="secondary"
              data-testid="local-models-catalog-refresh"
              disabled={catalogChecking || anyBusy}
              onClick={() => void handleCheckCatalog()}
            >
              {catalogChecking
                ? t("settings.localModels.catalogChecking")
                : t("settings.localModels.checkCatalogUpdates")}
            </button>
          )}
        </div>

        {catalogNotice && (
          <p
            role="status"
            className="local-models-notice"
            data-testid="local-models-catalog-notice"
          >
            {catalogNotice}
          </p>
        )}

        {catalogError && (
          <p
            role="alert"
            className="local-models-error"
            data-testid="local-models-catalog-error"
          >
            {catalogError}
          </p>
        )}

        {models.length > 0 && (
          <ul data-testid="local-models-list" className="local-models-list">
            {models.map((model) => {
              const status = model.status;
              const isDownloading = status.status === "downloading";
              const isInstalling =
                Boolean(downloads[model.id]) || isDownloading;
              const isCancelling = Boolean(cancelling[model.id]);
              const isVerifying = Boolean(verifying[model.id]);
              const isVerified =
                status.status === "installed" && status.verified;
              const isBroken = status.status === "broken";
              const inCatalog = model.in_catalog ?? model.is_builtin;
              const currentProgress =
                downloads[model.id] ??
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
              // Derive selection from the Settings draft (`active_provider` +
              // `local_backend`), never from the stale backend `is_active`
              // flag (the list is built from persisted config).
              const isSelected = isLocalActive && activeBackend === model.id;
              const languagesLabel =
                model.languages.length > 0
                  ? summarizeLanguages(model.languages)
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
                      {isInstalling
                        ? t("settings.localModels.statusDownloading")
                        : status.status === "not_installed"
                          ? t("settings.localModels.statusNotInstalled")
                          : status.status === "installed"
                            ? t("settings.localModels.statusInstalled")
                            : status.status === "broken"
                              ? t("settings.localModels.statusBroken")
                              : t("settings.localModels.statusDownloading")}
                    </span>
                    {isVerified && !isInstalling && (
                      <span
                        className="local-models-badge-verified"
                        data-testid={`local-model-verified-${model.id}`}
                      >
                        {t("settings.localModels.verified")}
                      </span>
                    )}
                    {model.update_available && !isInstalling && (
                      <span
                        className="local-models-badge-update"
                        data-testid={`local-model-update-badge-${model.id}`}
                      >
                        {t("settings.localModels.updateAvailable")}
                      </span>
                    )}
                  </div>

                  {/* A broken card must not show the stale Broken state next
                      to active download progress: progress supersedes it. */}
                  {isBroken && !isInstalling && (
                    <span
                      className="local-models-languages"
                      data-testid={`local-model-broken-reason-${model.id}`}
                      title={sanitizeErrorDetail(status.reason)}
                      style={{
                        color: "var(--error)",
                        fontSize: "var(--font-xs)",
                      }}
                    >
                      {brokenReasonText(t, status.reason_code, status.reason)}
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
                      className="local-models-languages"
                      data-testid={`local-model-languages-${model.id}`}
                      title={
                        model.languages.length > 0
                          ? model.languages.join(", ")
                          : undefined
                      }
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
                      className="local-models-languages"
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

                  {!isInstalling && (
                    <div className="local-models-actions">
                      {status.status === "not_installed" && (
                        <button
                          type="button"
                          className="primary"
                          data-testid={`local-model-download-${model.id}`}
                          disabled={anyBusy}
                          onClick={() => handleDownload(model)}
                        >
                          {t("settings.localModels.download")}
                        </button>
                      )}
                      {isBroken && inCatalog && (
                        <button
                          type="button"
                          className="primary"
                          data-testid={`local-model-redownload-${model.id}`}
                          disabled={anyBusy}
                          onClick={() => handleDownload(model)}
                        >
                          {t("settings.localModels.redownload")}
                        </button>
                      )}
                      {status.status === "installed" &&
                        model.update_available && (
                          <button
                            type="button"
                            className={isSelected ? "primary" : "secondary"}
                            data-testid={`local-model-update-${model.id}`}
                            disabled={anyBusy}
                            onClick={() => handleDownload(model)}
                          >
                            {t("settings.localModels.update")}
                          </button>
                        )}
                      {status.status === "installed" &&
                        (isSelected ? (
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
                            disabled={anyBusy}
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
                          disabled={anyBusy || isVerifying}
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
                          disabled={anyBusy}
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
          <div className="local-models-import-row">
            <input
              id={importInputId}
              type="text"
              className="settings-field-input"
              value={importSource}
              onChange={(e) => setImportSource(e.target.value)}
              placeholder={t("settings.localModels.importPlaceholder")}
              data-testid="local-models-import-input"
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
          <p
            className="settings-field-description"
            data-testid="local-models-import-hint"
          >
            {t("settings.localModels.importHint")}
          </p>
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
      )}

      {confirmDeleteModel && (
        <ConfirmDialog
          title={t("settings.localModels.deleteConfirm", {
            name: confirmDeleteModel.name,
          })}
          message={t("settings.localModels.deleteConfirmBody")}
          confirmLabel={t("common.delete")}
          cancelLabel={t("common.cancel")}
          onConfirm={() => void handleDelete(confirmDeleteModel)}
          onCancel={() => setConfirmDeleteId(null)}
          confirmDisabled={anyBusy}
        />
      )}
    </div>
  );
}

/**
 * Panel entry point: uses the app-level provider when present, otherwise
 * wraps itself in a standalone provider (SettingsPage rendered in isolation
 * in tests/storybook). In the real app App mounts the shared provider above
 * the router, so downloads survive navigation and power the global indicator.
 */
function LocalModelsPanel(props: LocalModelsPanelProps) {
  const service = useOptionalLocalModelsService();
  if (!service) {
    return (
      <LocalModelsProvider>
        <LocalModelsPanelWithService {...props} />
      </LocalModelsProvider>
    );
  }
  return <LocalModelsPanelWithService {...props} />;
}

export default LocalModelsPanel;

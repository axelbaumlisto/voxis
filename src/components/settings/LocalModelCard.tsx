import { useTranslation } from "react-i18next";
import type { LocalModelInfo, LocalModelProgress } from "../../lib/commands";
import { brokenReasonText } from "../../lib/localModelErrors";
import { sanitizeErrorDetail } from "../../lib/errors";

/** Decimal megabytes, matching the catalog labels (247 MB / 1040 MB). */
export function formatMb(bytes: number): string {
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

export interface LocalModelCardProps {
  model: LocalModelInfo;
  /** Live download progress for this model, if any (else derived from status). */
  downloadProgress?: LocalModelProgress;
  /** Selected in the Settings draft (`active_provider` + `local_backend`). */
  isSelected: boolean;
  /** Any install/verify in flight across the panel disables mutating actions. */
  anyBusy: boolean;
  isCancelling: boolean;
  isVerifying: boolean;
  error?: string;
  onDownload: (model: LocalModelInfo) => void;
  onCancel: (id: string) => void;
  onSelect: (id: string) => void;
  onVerify: (id: string) => void;
  onRequestDelete: (id: string) => void;
}

/**
 * Presentation + action controls for one local model card.
 *
 * Stateless: async operations and their transient state (progress, cancelling,
 * verifying, errors, delete confirmation) live in `LocalModelsPanel`/the
 * service hook; this component only renders the model and reports intent.
 */
function LocalModelCard({
  model,
  downloadProgress,
  isSelected,
  anyBusy,
  isCancelling,
  isVerifying,
  error,
  onDownload,
  onCancel,
  onSelect,
  onVerify,
  onRequestDelete,
}: LocalModelCardProps) {
  const { t } = useTranslation();
  const status = model.status;
  const isDownloading = status.status === "downloading";
  const isInstalling = Boolean(downloadProgress) || isDownloading;
  const isVerified = status.status === "installed" && status.verified;
  const isBroken = status.status === "broken";
  const inCatalog = model.in_catalog ?? model.is_builtin;
  const currentProgress =
    downloadProgress ??
    (isDownloading
      ? { id: model.id, bytes: status.bytes, total: status.total }
      : undefined);
  const percent = currentProgress ? progressPercent(currentProgress) : 0;
  const languagesLabel =
    model.languages.length > 0
      ? summarizeLanguages(model.languages)
      : t("settings.localModels.noLanguages");

  return (
    <li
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

      {error && (
        <p
          role="alert"
          className="local-models-error"
          data-testid={`local-model-error-${model.id}`}
        >
          {error}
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
              total: formatMb(currentProgress?.total ?? model.size_bytes),
            })}
          </span>
          <button
            type="button"
            className="secondary"
            data-testid={`local-model-cancel-${model.id}`}
            disabled={isCancelling}
            onClick={() => onCancel(model.id)}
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
              onClick={() => onDownload(model)}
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
              onClick={() => onDownload(model)}
            >
              {t("settings.localModels.redownload")}
            </button>
          )}
          {status.status === "installed" && model.update_available && (
            <button
              type="button"
              className={isSelected ? "primary" : "secondary"}
              data-testid={`local-model-update-${model.id}`}
              disabled={anyBusy}
              onClick={() => onDownload(model)}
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
                onClick={() => onSelect(model.id)}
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
              onClick={() => onVerify(model.id)}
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
              onClick={() => onRequestDelete(model.id)}
            >
              {t("settings.localModels.delete")}
            </button>
          )}
        </div>
      )}
    </li>
  );
}

export default LocalModelCard;

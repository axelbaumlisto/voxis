import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  URL_IMPORT_SLOT_ID,
  useOptionalLocalModelsService,
} from "../hooks/useLocalModels";

/**
 * Compact app-wide download indicator (PLAN R2): visible on every page inside
 * the app layout, listing each in-flight local model download with percent
 * and a Cancel button. Consumes the same `LocalModelsService` as the Settings
 * panel so progress continues across navigation; renders nothing outside a
 * provider or when no download is active.
 */
function LocalModelsIndicator() {
  const service = useOptionalLocalModelsService();
  const { t } = useTranslation();
  const [cancelling, setCancelling] = useState<Record<string, boolean>>({});

  if (!service || !service.anyDownloading) {
    return null;
  }
  const entries = Object.values(service.downloads).sort((a, b) =>
    a.id.localeCompare(b.id)
  );
  if (entries.length === 0) {
    return null;
  }

  const handleCancel = async (id: string) => {
    setCancelling((prev) => ({ ...prev, [id]: true }));
    try {
      await service.cancel(id);
    } catch {
      // Best-effort: the panel surfaces per-card errors; indicator stays quiet.
    } finally {
      setCancelling((prev) => {
        if (!(id in prev)) return prev;
        const next = { ...prev };
        delete next[id];
        return next;
      });
    }
  };

  return (
    <div
      className="local-models-indicator"
      data-testid="local-models-indicator"
      role="status"
      aria-live="polite"
    >
      {entries.map((entry) => {
        const model = service.models.find((m) => m.id === entry.id);
        const name =
          model?.name ??
          (entry.id === URL_IMPORT_SLOT_ID
            ? t("settings.localModels.indicatorImporting")
            : entry.id);
        const percent =
          entry.total > 0
            ? Math.min(100, Math.floor((entry.bytes / entry.total) * 100))
            : 0;
        const isCancelling = Boolean(cancelling[entry.id]);
        return (
          <div
            key={entry.id}
            className="local-models-indicator-item"
            data-testid={`local-models-indicator-${entry.id}`}
            style={{
              display: "flex",
              alignItems: "center",
              gap: "0.5rem",
              flexWrap: "wrap",
            }}
          >
            <span
              data-testid={`local-models-indicator-text-${entry.id}`}
              style={{ fontSize: "var(--font-xs)" }}
            >
              {t("settings.localModels.indicatorDownloading", {
                name,
                percent,
              })}
            </span>
            <button
              type="button"
              className="secondary"
              data-testid={`local-models-indicator-cancel-${entry.id}`}
              disabled={isCancelling}
              onClick={() => void handleCancel(entry.id)}
            >
              {isCancelling
                ? t("settings.localModels.cancelling")
                : t("settings.localModels.indicatorCancel")}
            </button>
          </div>
        );
      })}
    </div>
  );
}

export default LocalModelsIndicator;

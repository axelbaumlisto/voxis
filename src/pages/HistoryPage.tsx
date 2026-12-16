import { useState, useMemo, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";
import { useHistory } from "../hooks/useHistory";
import { getConfig, listLocalModels, LocalModelInfo } from "../lib/commands";
import { isTranscriptionConfigured } from "../lib/settingsRegistry";
import { useCopyToClipboard } from "../lib/clipboard";
import AsyncContent from "../components/AsyncContent";
import ConfirmDialog from "../components/ConfirmDialog";
import HistoryList from "../components/history/HistoryList";
import FailedTranscriptionList from "../components/history/FailedTranscriptionList";
import "../styles/history.css";

function HistoryPage() {
  const { t } = useTranslation();
  const {
    entries,
    loading,
    error,
    reload,
    clear,
    deleteEntry,
    deletingId,
    deleteErrors,
  } = useHistory(100);
  const [search, setSearch] = useState("");
  const [setupNeeded, setSetupNeeded] = useState(false);
  const [confirmingClear, setConfirmingClear] = useState(false);
  const { copied, copy } = useCopyToClipboard();

  // First-run guidance: only when there are no transcriptions at all and
  // transcription is not configured yet (cloud key missing or local model not
  // installed). Shares the exact same predicate as Settings' setup card.
  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      try {
        const config = await getConfig();
        let activeLocalModel: LocalModelInfo | null = null;
        if (config.active_provider === "local") {
          const models = await listLocalModels();
          activeLocalModel = Array.isArray(models)
            ? models.find(
                (m) =>
                  m.id === config.local_backend &&
                  m.status.status === "installed"
              ) ?? null
            : null;
        }
        if (!cancelled) {
          setSetupNeeded(
            !isTranscriptionConfigured({ config, activeLocalModel })
          );
        }
      } catch {
        if (!cancelled) setSetupNeeded(false);
      }
    };
    void load();
    const onSaved = () => void load();
    window.addEventListener("config-saved", onSaved);
    return () => {
      cancelled = true;
      window.removeEventListener("config-saved", onSaved);
    };
  }, []);

  const trimmedSearch = search.trim();
  const isSearching = trimmedSearch.length > 0;
  const filteredEntries = useMemo(() => {
    if (!trimmedSearch) return entries;
    const query = trimmedSearch.toLowerCase();
    return entries.filter((e) => e.text.toLowerCase().includes(query));
  }, [entries, trimmedSearch]);

  const handleClear = async () => {
    setConfirmingClear(false);
    await clear();
  };

  return (
    <div className="history-page">
      <header className="page-header">
        <div className="page-header-content">
          <div>
            <h1 className="page-title">{t("history.title")}</h1>
            <p className="page-description">
              {isSearching
                ? t("history.filteredDescription", {
                    shown: filteredEntries.length,
                    count: entries.length,
                  })
                : t("history.description", { count: entries.length })}
            </p>
          </div>
          <div className="page-header-actions">
            {copied && <span className="copied-toast">{t("common.copied")}</span>}
            <button className="secondary" onClick={reload}>
              {t("common.refresh")}
            </button>
            <button
              className="secondary"
              onClick={() => setConfirmingClear(true)}
              disabled={entries.length === 0}
            >
              {t("common.clear")}
            </button>
          </div>
        </div>
      </header>

      {/* Known env caveat: intermittent History-search focus blackout on
          WebKitGTK/X11 is not addressed here; verify on a composited desktop. */}
      <div className="history-search">
        <input
          type="text"
          placeholder={t("history.searchPlaceholder")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="history-search-input"
        />
      </div>

      <FailedTranscriptionList />

      <AsyncContent loading={loading} error={error} loadingText={t("common.loading")}>
        {entries.length === 0 && !isSearching && setupNeeded ? (
          <div className="history-empty" data-testid="history-setup-guidance">
            <p>{t("history.setupEmpty")}</p>
            <p className="empty-hint">{t("history.setupEmptyHint")}</p>
            <Link
              to="/settings"
              className="history-setup-link"
              data-testid="history-open-settings"
            >
              {t("history.openSettings")}
            </Link>
          </div>
        ) : (
          <HistoryList
            entries={filteredEntries}
            onCopy={copy}
            onDelete={deleteEntry}
            searchQuery={search}
            deletingId={deletingId}
            deleteErrors={deleteErrors}
          />
        )}
      </AsyncContent>

      {confirmingClear && (
        <ConfirmDialog
          title={t("history.clearTitle")}
          message={t("history.confirmClear")}
          confirmLabel={t("common.clear")}
          cancelLabel={t("common.cancel")}
          onConfirm={() => void handleClear()}
          onCancel={() => setConfirmingClear(false)}
        />
      )}
    </div>
  );
}

export default HistoryPage;

import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { useDictionary } from "../hooks/useDictionary";
import { usePendingSuggestions } from "../hooks/usePendingSuggestions";
import { getConfig, saveConfig } from "../lib/commands";
import { describeError, errorAction } from "../lib/errors";
import DictionaryEntry from "../components/dictionary/DictionaryEntry";
import AddEntryForm from "../components/dictionary/AddEntryForm";
import PendingSection from "../components/dictionary/PendingSection";
import "../styles/dictionary.css";

/**
 * Localize a pending-suggestions error. Structured errors go through the shared
 * `describeError` table; legacy/unstructured API-key messages are matched
 * broadly (the backend now emits the structured `missing_api_key` payload, but
 * older plain strings and already-detail-only hook state must still map to the
 * localized, actionable message with a Settings link).
 */
export function describePendingError(
  t: TFunction,
  error: string
): { text: string; showSettings: boolean } {
  const described = describeError(t, error);
  const detail = described.detail || error;
  const missingKey =
    described.code === "missing_api_key" ||
    /api key.*(?:not )?configured|no (?:groq |llm )?api key/i.test(detail);
  if (missingKey) {
    return { text: t("dictionary.generateNeedsApiKey"), showSettings: true };
  }
  return {
    text: described.text,
    showSettings: errorAction(described.code) === "open_settings",
  };
}

function DictionaryPage() {
  const { t } = useTranslation();
  const {
    entries,
    loading,
    error,
    hasLoaded,
    add,
    remove,
    update,
    reload,
  } = useDictionary();
  const {
    suggestions: pendingSuggestions,
    error: pendingError,
    reload: reloadSuggestions,
    approve,
    reject,
    approveAll,
    generateFromHistory,
    generating,
  } = usePendingSuggestions();
  const [threshold, setThreshold] = useState(3);
  const [learningMode, setLearningMode] = useState("auto");
  const [generateStatus, setGenerateStatus] = useState<string | null>(null);
  const sourceInputRef = useRef<HTMLInputElement>(null);

  // Load learning settings from config
  useEffect(() => {
    getConfig().then((config) => {
      setThreshold(config.dictionary.learning_threshold);
      setLearningMode(config.dictionary.learning_mode);
    });
  }, []);

  // Persist the learning mode. Optimistically updates local state, then writes
  // the single nested field back through the full-config save command (the only
  // way the backend persists config). Takes effect on the next tracker command.
  const handleLearningModeChange = async (mode: string) => {
    setLearningMode(mode);
    // Clear any stale suggestion/generation error when the user changes mode.
    void reloadSuggestions();
    try {
      const config = await getConfig();
      config.dictionary.learning_mode = mode;
      await saveConfig(config);
    } catch {
      // Revert on failure so the control reflects the persisted value.
      const config = await getConfig().catch(() => null);
      if (config) setLearningMode(config.dictionary.learning_mode);
    }
  };

  // Reload dictionary after approving suggestions
  const handleApprove = async (id: number) => {
    await approve(id);
    await reload();
  };

  const handleApproveAll = async () => {
    await approveAll();
    await reload();
  };

  const handleGenerateFromHistory = async () => {
    // generateFromHistory throws on failure (e.g. LLM API key not configured);
    // the hook stores the message in `pendingError`, which we surface below.
    // Swallow the rejection here so it isn't an unhandled promise error.
    // Clear any prior status so it never stacks with a fresh run or an error.
    setGenerateStatus(null);
    try {
      const { processed, recorded, promoted, skipped } =
        await generateFromHistory();
      setGenerateStatus(
        t("dictionary.generateResult", { processed, recorded, promoted, skipped })
      );
    } catch {
      // error already captured in pendingError and shown in PendingSection;
      // ensure status and error never coexist.
      setGenerateStatus(null);
    }
  };

  const dictionaryError = error ? describeError(t, error) : null;
  const loadErrorDetail =
    dictionaryError &&
    dictionaryError.code !== "unknown" &&
    dictionaryError.text !== t("dictionary.loadError")
      ? dictionaryError.text
      : null;
  const pendingErrorInfo = pendingError
    ? describePendingError(t, pendingError)
    : null;

  return (
    <div className="dictionary-page">
      <header className="page-header">
        <h1 className="page-title">{t("dictionary.title")}</h1>
        <p className="page-description">
          {t("dictionary.description", { count: entries.length })}
        </p>
      </header>

      <div className="card dictionary-add-card">
        <h3 className="dictionary-add-title">{t("dictionary.addNewEntry")}</h3>
        <AddEntryForm onAdd={add} sourceInputRef={sourceInputRef} />
      </div>

      {loading && !hasLoaded ? (
        <div className="card dictionary-state" role="status">
          {t("common.loading")}
        </div>
      ) : error && !hasLoaded ? (
        <div
          className="card dictionary-state dictionary-error"
          role="alert"
          data-testid="dictionary-error"
        >
          <p>{t("dictionary.loadError")}</p>
          {loadErrorDetail && (
            <p className="dictionary-error-detail">{loadErrorDetail}</p>
          )}
          <button
            type="button"
            className="secondary"
            onClick={() => void reload()}
          >
            {t("common.retry")}
          </button>
        </div>
      ) : (
        <>
          {error && hasLoaded && dictionaryError && (
            <div
              className="card dictionary-error-banner"
              role="alert"
              data-testid="dictionary-error"
            >
              {dictionaryError.text}
            </div>
          )}

          {entries.length === 0 ? (
            <div className="dictionary-empty" data-testid="dictionary-empty">
              <p>{t("dictionary.empty")}</p>
              <p className="empty-hint">{t("dictionary.emptyHint")}</p>
              <button
                type="button"
                className="secondary"
                data-testid="dictionary-empty-add"
                onClick={() => sourceInputRef.current?.focus()}
              >
                {t("dictionary.emptyAction")}
              </button>
            </div>
          ) : (
            <div className="dictionary-list" data-testid="dictionary-list">
              {entries.map((entry) => (
                <DictionaryEntry
                  key={entry.id}
                  entry={entry}
                  onUpdate={update}
                  onDelete={remove}
                />
              ))}
            </div>
          )}
        </>
      )}

      <PendingSection
        suggestions={pendingSuggestions}
        threshold={threshold}
        error={pendingErrorInfo?.text ?? null}
        errorSettingsHref={pendingErrorInfo?.showSettings ? "/settings" : null}
        onDismissError={pendingError ? () => void reloadSuggestions() : undefined}
        status={generateStatus}
        onApprove={handleApprove}
        onReject={reject}
        onApproveAll={handleApproveAll}
        onGenerateFromHistory={handleGenerateFromHistory}
        generating={generating}
      />

      <div className="card dictionary-learning-card">
        <label className="dictionary-learning-label" htmlFor="learning-mode-select">
          {t("dictionary.learningMode")}
        </label>
        <select
          id="learning-mode-select"
          className="dictionary-learning-select"
          data-testid="learning-mode-select"
          value={learningMode}
          onChange={(e) => handleLearningModeChange(e.target.value)}
        >
          <option value="auto">{t("dictionary.learningModeAuto")}</option>
          <option value="pending">{t("dictionary.learningModePending")}</option>
          <option value="disabled">{t("dictionary.learningModeDisabled")}</option>
        </select>
        <p className="dictionary-learning-hint">{t("dictionary.learningModeHint")}</p>
      </div>
    </div>
  );
}

export default DictionaryPage;

import { useTranslation } from "react-i18next";
import { useFailedTranscriptions } from "../../hooks/useFailedTranscriptions";
import { formatTimestamp } from "./HistoryEntry";

/**
 * SRP: renders the list of failed transcriptions with retry/dismiss actions.
 *
 * Relocated from the (deleted) home page so the failed-transcription recovery
 * flow lives alongside History. HistoryPage renders this below the search field.
 * Action errors (retry/dismiss) are shown inside the affected card so there is
 * no stray red line outside/above the cards; load errors render in a card too.
 */
function FailedTranscriptionList() {
  const { t } = useTranslation();
  const { items, retry, dismiss, retrying, error, errorId } =
    useFailedTranscriptions();

  if (!items || (items.length === 0 && !error)) {
    return null;
  }

  return (
    <div className="failed-transcription-list">
      {error && !errorId && (
        <div className="failed-transcription-card" role="alert">
          <p className="error-text">{error}</p>
        </div>
      )}
      {items.map((item) => (
        <div className="failed-transcription-card" key={item.id}>
          <div className="history-entry-header">
            <span className="history-entry-timestamp">
              {formatTimestamp(item.timestamp)}
            </span>
            <div className="history-entry-meta">
              {item.provider && (
                <span className="history-entry-language">{item.provider}</span>
              )}
              {item.language && (
                <span
                  className="history-entry-language"
                  title={t("common.language")}
                >
                  {item.language}
                </span>
              )}
              {item.duration != null && (
                <span
                  className="history-entry-duration"
                  title={t("history.duration")}
                >
                  {item.duration.toFixed(1)}s
                </span>
              )}
            </div>
          </div>
          <p className="error-text">
            {errorId === item.id && error ? error : item.error}
          </p>
          {item.whisper_text && (
            <p className="whisper-text">{item.whisper_text}</p>
          )}
          <div className="failed-actions">
            <button
              onClick={() => retry(item.id)}
              disabled={retrying === item.id}
            >
              {retrying === item.id ? t("common.retrying") : t("common.retry")}
            </button>
            <button onClick={() => dismiss(item.id)} className="dismiss">
              {t("common.dismiss")}
            </button>
          </div>
        </div>
      ))}
    </div>
  );
}

export default FailedTranscriptionList;

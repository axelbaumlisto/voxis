import { useState } from "react";
import { useTranslation } from "react-i18next";
import { HistoryEntry as HistoryEntryType } from "../../lib/commands";
import ConfirmDialog from "../ConfirmDialog";

interface HistoryEntryProps {
  entry: HistoryEntryType;
  onCopy: (text: string) => void;
  onDelete: (id: number) => void | Promise<void>;
  deleting?: boolean;
  deleteError?: string | null;
}

/**
 * Shared 24-hour timestamp formatter for history and failed-attempt cards.
 * Returns the raw value if it cannot be parsed as a date.
 */
export function formatTimestamp(ts: string): string {
  const date = new Date(ts.includes(" ") ? ts.replace(" ", "T") : ts);
  if (Number.isNaN(date.getTime())) return ts;
  return date.toLocaleString(undefined, { hour12: false });
}

function HistoryEntry({
  entry,
  onCopy,
  onDelete,
  deleting = false,
  deleteError = null,
}: HistoryEntryProps) {
  const { t } = useTranslation();
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const deletePending = isDeleting || deleting;

  const handleDelete = async () => {
    if (deletePending) return;
    setIsDeleting(true);
    try {
      await onDelete(entry.id);
    } finally {
      setIsDeleting(false);
      setConfirmingDelete(false);
    }
  };

  return (
    <>
      <div className="history-entry">
        <div className="history-entry-header">
          <span className="history-entry-timestamp">
            {formatTimestamp(entry.timestamp)}
          </span>
          <div className="history-entry-meta">
            {entry.language && (
              <span className="history-entry-language">{entry.language}</span>
            )}
            {entry.duration != null && (
              <span className="history-entry-duration">
                {entry.duration.toFixed(1)}s
              </span>
            )}
          </div>
        </div>
        <p className="history-entry-text">{entry.text}</p>
        <div className="history-entry-actions">
          <button className="secondary" onClick={() => onCopy(entry.text)}>
            {t("common.copy")}
          </button>
          <button
            className="secondary"
            onClick={() => setConfirmingDelete(true)}
          >
            {t("common.delete")}
          </button>
        </div>
        {deleteError && (
          <p className="history-entry-delete-error" role="alert">
            {deleteError}
          </p>
        )}
      </div>

      {confirmingDelete && (
        <ConfirmDialog
          title={t("history.deleteTitle")}
          message={t("history.confirmDelete")}
          confirmLabel={t("common.delete")}
          cancelLabel={t("common.cancel")}
          confirmDisabled={deletePending}
          onConfirm={() => void handleDelete()}
          onCancel={() => {
            if (!deletePending) setConfirmingDelete(false);
          }}
        />
      )}
    </>
  );
}

export default HistoryEntry;

import { useTranslation } from "react-i18next";
import { HistoryEntry as HistoryEntryType } from "../../lib/commands";
import HistoryEntry from "./HistoryEntry";

interface HistoryListProps {
  entries: HistoryEntryType[];
  onCopy: (text: string) => void;
  onDelete: (id: number) => void | Promise<void>;
  /** Active search query, used to distinguish "no results" from "no history". */
  searchQuery?: string;
  deletingId?: number | null;
  deleteErrors?: Record<number, string>;
}

function HistoryList({
  entries,
  onCopy,
  onDelete,
  searchQuery = "",
  deletingId = null,
  deleteErrors = {},
}: HistoryListProps) {
  const { t } = useTranslation();
  if (entries.length === 0) {
    const query = searchQuery.trim();
    if (query) {
      return (
        <div className="history-empty" data-testid="history-no-results">
          <p>{t("history.noResults", { query })}</p>
          <p className="empty-hint">{t("history.noResultsHint")}</p>
        </div>
      );
    }
    return (
      <div className="history-empty">
        <p>{t("history.empty")}</p>
        <p className="empty-hint">{t("history.emptyHint")}</p>
      </div>
    );
  }

  return (
    <div className="history-list">
      {entries.map((entry) => (
        <HistoryEntry
          key={entry.id}
          entry={entry}
          onCopy={onCopy}
          onDelete={onDelete}
          deleting={deletingId === entry.id}
          deleteError={deleteErrors[entry.id] ?? null}
        />
      ))}
    </div>
  );
}

export default HistoryList;

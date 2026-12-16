import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  clearHistory as clearHistoryCmd,
  deleteHistoryEntry as deleteHistoryEntryCmd,
  getHistory,
} from "../lib/commands";
import { getErrorMessage } from "../lib/errors";
import { useResource } from "./useResource";

export function useHistory(limit?: number) {
  const { data, setData, loading, error, setError, reload } = useResource(() => getHistory(limit), { maxRetries: 3, retryDelay: 100 });
  const entries = data ?? [];

  useEffect(() => {
    const unlistenPromise = listen("history-updated", reload);
    return () => { unlistenPromise.then((fn) => fn()); };
  }, [reload]);

  const clear = useCallback(async () => {
    try { await clearHistoryCmd(); setData([]); }
    catch (err) { setError(getErrorMessage(err)); }
  }, [setData, setError]);

  const [deletingId, setDeletingId] = useState<number | null>(null);
  const [deleteErrors, setDeleteErrors] = useState<Record<number, string>>({});
  const inFlightDeletes = useRef<Set<number>>(new Set());

  const deleteEntry = useCallback(async (id: number) => {
    if (inFlightDeletes.current.has(id)) return;
    inFlightDeletes.current.add(id);
    setDeletingId(id);
    setDeleteErrors((prev) => {
      if (!(id in prev)) return prev;
      const next = { ...prev };
      delete next[id];
      return next;
    });
    try {
      await deleteHistoryEntryCmd(id);
      setData((prev) => (prev ?? []).filter((entry) => entry.id !== id));
    } catch (err) {
      // Scope delete failures to the affected card; the page-level error state
      // is reserved for load failures so the list/search remain visible.
      setDeleteErrors((prev) => ({ ...prev, [id]: getErrorMessage(err) }));
    } finally {
      inFlightDeletes.current.delete(id);
      setDeletingId((prev) => (prev === id ? null : prev));
    }
  }, [setData]);

  return {
    entries,
    items: entries,
    loading,
    error,
    reload,
    clear,
    deleteEntry,
    deletingId,
    deleteErrors,
  };
}

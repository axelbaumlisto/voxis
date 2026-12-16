import {
  createContext,
  createElement,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import {
  cancelLocalModelInstall,
  importLocalModel,
  installLocalModel,
  listLocalModels,
  notifyDesktop,
  refreshRemoteCatalog,
  removeLocalModel,
  verifyLocalModel,
  type CatalogRefreshResult,
  type LocalModelInfo,
  type LocalModelInstallOutcome,
  type LocalModelProgress,
} from "../lib/commands";

/**
 * Single owner of local-model state on the frontend (SRP/DRY, PLAN R2):
 * the catalog/installed list, the in-flight downloads map (restored from
 * `local_models_list` statuses and updated by `local-model-progress` events),
 * and every backend action. Consumed by Settings → LocalModelsPanel and the
 * app-wide LocalModelsIndicator so progress survives navigation/remounts.
 */
export interface LocalModelsService {
  models: LocalModelInfo[];
  loading: boolean;
  /** Raw error from the last list refresh (localized by the panel). */
  loadError: unknown;
  /** In-flight downloads keyed by model id (or placeholder id before import). */
  downloads: Record<string, LocalModelProgress>;
  anyDownloading: boolean;
  refresh: () => Promise<LocalModelInfo[]>;
  /** Fetch the pinned remote catalog, update `models` and report updates. */
  refreshCatalog: () => Promise<CatalogRefreshResult>;
  install: (id: string) => Promise<LocalModelInstallOutcome | null>;
  cancel: (id: string) => Promise<void>;
  importModel: (source: string) => Promise<LocalModelInfo | null>;
  remove: (id: string) => Promise<void>;
  verify: (id: string) => Promise<void>;
}

const LocalModelsContext = createContext<LocalModelsService | null>(null);

/** Placeholder key the backend uses while a URL import fetches its manifest. */
export const URL_IMPORT_SLOT_ID = "url-import";

function withoutKey<T>(record: Record<string, T>, id: string): Record<string, T> {
  if (!(id in record)) return record;
  const next = { ...record };
  delete next[id];
  return next;
}

/**
 * Merge the list's `downloading` statuses with live progress events. Live
 * bytes win when they are further along; entries for locally started actions
 * (`keepIds`) are preserved until the action settles.
 */
function mergeDownloads(
  list: LocalModelInfo[],
  prev: Record<string, LocalModelProgress>,
  keepIds: Set<string>
): Record<string, LocalModelProgress> {
  const next: Record<string, LocalModelProgress> = {};
  for (const model of list) {
    if (model.status.status === "downloading") {
      const snapshot: LocalModelProgress = {
        id: model.id,
        bytes: model.status.bytes,
        total: model.status.total,
      };
      const live = prev[model.id];
      next[model.id] = live && live.bytes >= snapshot.bytes ? live : snapshot;
    }
  }
  for (const id of keepIds) {
    const live = prev[id];
    if (live) next[id] = live;
  }
  return next;
}

export function LocalModelsProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const [models, setModels] = useState<LocalModelInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<unknown>(null);
  const [downloads, setDownloads] = useState<Record<string, LocalModelProgress>>({});

  const mounted = useRef(true);
  const modelsRef = useRef<LocalModelInfo[]>([]);
  useEffect(() => {
    modelsRef.current = models;
  }, [models]);
  const activeOps = useRef<Set<string>>(new Set());
  /** Manifest id observed for an in-flight URL import (re-keyed from placeholder). */
  const importId = useRef<string | null>(null);

  const refresh = useCallback(async (): Promise<LocalModelInfo[]> => {
    setLoading(true);
    try {
      const list = await listLocalModels();
      // Defensive: tests/older backends may return undefined for unknown
      // commands; render an empty list instead of crashing.
      const safeList = Array.isArray(list) ? list : [];
      if (mounted.current) {
        setModels(safeList);
        modelsRef.current = safeList;
        setLoadError(null);
        setDownloads((prev) => mergeDownloads(safeList, prev, activeOps.current));
      }
      return safeList;
    } catch (err) {
      if (mounted.current) {
        setLoadError(err);
      }
      return [];
    } finally {
      if (mounted.current) {
        setLoading(false);
      }
    }
  }, []);

  const refreshCatalog = useCallback(async (): Promise<CatalogRefreshResult> => {
    const result = await refreshRemoteCatalog();
    // Defensive: tolerate missing fields from older backends/test doubles.
    const safeModels = Array.isArray(result?.models) ? result.models : [];
    const safeResult: CatalogRefreshResult = {
      models: safeModels,
      updates_available:
        typeof result?.updates_available === "number"
          ? result.updates_available
          : safeModels.filter((m) => m.update_available).length,
    };
    if (mounted.current) {
      setModels(safeModels);
      modelsRef.current = safeModels;
      setLoadError(null);
      setDownloads((prev) => mergeDownloads(safeModels, prev, activeOps.current));
    }
    return safeResult;
  }, []);

  // Initial load. The provider lives in App, so this runs once for the whole
  // app lifetime (reloads after actions are explicit).
  useEffect(() => {
    mounted.current = true;
    void refresh();
    return () => {
      mounted.current = false;
    };
  }, [refresh]);

  // Subscribe to progress events while at least one download is active.
  // Subscribing lazily keeps apps/tests without downloads free of extra
  // event listeners; restored downloads trigger it on mount via `refresh`.
  const hasDownloads = Object.keys(downloads).length > 0;
  useEffect(() => {
    if (!hasDownloads) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<LocalModelProgress>("local-model-progress", (event) => {
      const payload = event.payload;
      if (!payload || !payload.id) return;
      // URL imports start under a placeholder id until the backend parses the
      // manifest, then re-key to the real model id. Move the active-op marker
      // and the downloads entry over on the first event with the real id so
      // refreshes keep it and the indicator doesn't show a duplicate row.
      const rekeysImport =
        payload.id !== URL_IMPORT_SLOT_ID &&
        activeOps.current.has(URL_IMPORT_SLOT_ID) &&
        !activeOps.current.has(payload.id);
      if (rekeysImport) {
        activeOps.current.delete(URL_IMPORT_SLOT_ID);
        activeOps.current.add(payload.id);
        importId.current = payload.id;
      }
      setDownloads((prev) => {
        if (rekeysImport && URL_IMPORT_SLOT_ID in prev) {
          const next = withoutKey(prev, URL_IMPORT_SLOT_ID);
          next[payload.id] = payload;
          return next;
        }
        return { ...prev, [payload.id]: payload };
      });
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
  }, [hasDownloads]);

  const notifyReady = useCallback(
    (name: string) => {
      void notifyDesktop(
        t("settings.localModels.notificationTitle"),
        t("settings.localModels.notificationBody", { name })
      );
    },
    [t]
  );

  const install = useCallback(
    async (id: string): Promise<LocalModelInstallOutcome | null> => {
      const model = modelsRef.current.find((m) => m.id === id);
      const total = model?.size_bytes ?? 0;
      activeOps.current.add(id);
      setDownloads((prev) =>
        prev[id] ? prev : { ...prev, [id]: { id, bytes: 0, total } }
      );
      try {
        const outcome = await installLocalModel(id);
        await refresh();
        if (outcome?.outcome === "installed") {
          notifyReady(outcome.model?.name ?? model?.name ?? id);
        }
        return outcome;
      } finally {
        activeOps.current.delete(id);
        if (mounted.current) {
          setDownloads((prev) => withoutKey(prev, id));
        }
      }
    },
    [refresh, notifyReady]
  );

  const cancel = useCallback(async (id: string): Promise<void> => {
    await cancelLocalModelInstall(id);
  }, []);

  const importModel = useCallback(
    async (source: string): Promise<LocalModelInfo | null> => {
      // Only URL imports download bytes and have no row in `local_models_list`
      // while in flight; folder imports are a local copy, so they must not seed
      // the global download indicator / 0% progress bar.
      const isUrlImport = source.trim().startsWith("https://");
      if (isUrlImport) {
        // Their manifest id is unknown until the backend fetches it: seed the
        // placeholder slot before invoking so the event listener subscribes and
        // the indicator shows progress + Cancel immediately.
        activeOps.current.add(URL_IMPORT_SLOT_ID);
        importId.current = null;
        setDownloads((prev) =>
          prev[URL_IMPORT_SLOT_ID]
            ? prev
            : {
                ...prev,
                [URL_IMPORT_SLOT_ID]: {
                  id: URL_IMPORT_SLOT_ID,
                  bytes: 0,
                  total: 0,
                },
              }
        );
      }
      try {
        const info = await importLocalModel(source);
        await refresh();
        if (info?.name) notifyReady(info.name);
        return info;
      } catch (err) {
        // Drop any progress events that arrived before the failure.
        await refresh();
        throw err;
      } finally {
        const realId = importId.current;
        importId.current = null;
        activeOps.current.delete(URL_IMPORT_SLOT_ID);
        if (realId) activeOps.current.delete(realId);
        if (mounted.current && isUrlImport) {
          setDownloads((prev) => {
            const next = withoutKey(prev, URL_IMPORT_SLOT_ID);
            return realId ? withoutKey(next, realId) : next;
          });
        }
      }
    },
    [refresh, notifyReady]
  );

  const remove = useCallback(
    async (id: string): Promise<void> => {
      await removeLocalModel(id);
      await refresh();
    },
    [refresh]
  );

  const verify = useCallback(
    async (id: string): Promise<void> => {
      try {
        await verifyLocalModel(id);
      } finally {
        // Refresh even on failure: the backend clears a stale `.verified`
        // marker when verification fails, and the list carries the flag.
        await refresh();
      }
    },
    [refresh]
  );

  const value = useMemo<LocalModelsService>(
    () => ({
      models,
      loading,
      loadError,
      downloads,
      anyDownloading: hasDownloads,
      refresh,
      refreshCatalog,
      install,
      cancel,
      importModel,
      remove,
      verify,
    }),
    [
      models,
      loading,
      loadError,
      downloads,
      hasDownloads,
      refresh,
      refreshCatalog,
      install,
      cancel,
      importModel,
      remove,
      verify,
    ]
  );

  return createElement(LocalModelsContext.Provider, { value }, children);
}

/** Context lookup that tolerates absence of a provider (indicator/Layout tests). */
export function useOptionalLocalModelsService(): LocalModelsService | null {
  return useContext(LocalModelsContext);
}

/** Service hook; requires a surrounding {@link LocalModelsProvider}. */
export function useLocalModelsService(): LocalModelsService {
  const value = useContext(LocalModelsContext);
  if (!value) {
    throw new Error("useLocalModelsService must be used within LocalModelsProvider");
  }
  return value;
}

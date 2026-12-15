//! Unified registry of in-flight model downloads (PLAN R2, SRP).
//!
//! Owns the per-id cancel flag and latest progress for both catalog installs
//! and URL imports. Tauri commands are thin adapters over this registry; the
//! frontend reads the same state via `local_models_list` and progress events.
//!
//! Cleanup is explicit via [`DownloadsRegistry::finish`] (the caller keeps the
//! [`DownloadSlot`] alive while the download runs) so a slot can be re-keyed
//! mid-flight (URL import discovers the model id only after fetching the
//! manifest) without losing its cancel flag / progress counters.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// What kind of download a slot represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadKind {
    Install,
    UrlImport,
}

/// Point-in-time snapshot of one in-flight download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadInfo {
    pub id: String,
    pub bytes: u64,
    pub total: u64,
    pub kind: DownloadKind,
}

/// Returned by [`DownloadsRegistry::try_begin`] when the id is already in
/// flight (F2: parallel install/import of the same model is rejected).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlreadyDownloading {
    pub id: String,
}

impl fmt::Display for AlreadyDownloading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "model '{}' is already being downloaded", self.id)
    }
}

impl std::error::Error for AlreadyDownloading {}

/// Shared handle to one in-flight download: cancel flag + progress counters.
#[derive(Debug)]
pub struct DownloadSlot {
    flag: Arc<AtomicBool>,
    bytes: AtomicU64,
    total: AtomicU64,
    kind: DownloadKind,
}

impl DownloadSlot {
    /// Cancel flag passed to [`super::store::ModelStore`] download routines.
    pub fn flag(&self) -> &AtomicBool {
        self.flag.as_ref()
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// Request cancellation of this slot.
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::SeqCst)
    }

    pub fn total(&self) -> u64 {
        self.total.load(Ordering::SeqCst)
    }

    pub fn kind(&self) -> DownloadKind {
        self.kind
    }

    /// Update progress counters (called from the store's progress callback).
    pub fn update_progress(&self, bytes: u64, total: u64) {
        self.bytes.store(bytes, Ordering::SeqCst);
        if total > 0 {
            self.total.store(total, Ordering::SeqCst);
        }
    }

    fn info(&self, id: &str) -> DownloadInfo {
        DownloadInfo {
            id: id.to_string(),
            bytes: self.bytes(),
            total: self.total(),
            kind: self.kind,
        }
    }
}

/// Thread-safe registry of in-flight downloads keyed by id.
#[derive(Default)]
pub struct DownloadsRegistry {
    entries: Mutex<HashMap<String, Arc<DownloadSlot>>>,
}

impl DownloadsRegistry {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<DownloadSlot>>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Register a fresh download entry for `id`; rejects concurrent downloads
    /// of the same id.
    pub fn try_begin(
        &self,
        id: &str,
        kind: DownloadKind,
        total: u64,
    ) -> Result<Arc<DownloadSlot>, AlreadyDownloading> {
        let mut entries = self.lock();
        if entries.contains_key(id) {
            return Err(AlreadyDownloading { id: id.to_string() });
        }
        let slot = Arc::new(DownloadSlot {
            flag: Arc::new(AtomicBool::new(false)),
            bytes: AtomicU64::new(0),
            total: AtomicU64::new(total),
            kind,
        });
        entries.insert(id.to_string(), slot.clone());
        Ok(slot)
    }

    /// Update progress for an active id. Returns `false` when `id` is not
    /// currently registered.
    pub fn progress(&self, id: &str, bytes: u64, total: u64) -> bool {
        let entries = self.lock();
        match entries.get(id) {
            Some(slot) => {
                slot.update_progress(bytes, total);
                true
            }
            None => false,
        }
    }

    /// Request cancellation of an active download; a no-op (returns `false`)
    /// when `id` is not downloading.
    pub fn cancel(&self, id: &str) -> bool {
        let entries = self.lock();
        match entries.get(id) {
            Some(slot) => {
                slot.cancel();
                true
            }
            None => false,
        }
    }

    /// Release a slot once its download has finished (success, error or
    /// cancellation). Only removes the entry if it still points at `slot`.
    pub fn finish(&self, id: &str, slot: &Arc<DownloadSlot>) {
        let mut entries = self.lock();
        let is_ours = entries
            .get(id)
            .map(|existing| Arc::ptr_eq(existing, slot))
            .unwrap_or(false);
        if is_ours {
            entries.remove(id);
        }
    }

    /// Re-key an in-flight download once its real id is known (URL import
    /// discovers the model id after fetching the manifest). Rejects a target
    /// id that already has an active download.
    pub fn rekey(&self, old_id: &str, new_id: &str) -> Result<(), AlreadyDownloading> {
        let mut entries = self.lock();
        if old_id == new_id {
            return Ok(());
        }
        if entries.contains_key(new_id) {
            return Err(AlreadyDownloading {
                id: new_id.to_string(),
            });
        }
        let Some(slot) = entries.remove(old_id) else {
            return Ok(());
        };
        entries.insert(new_id.to_string(), slot);
        Ok(())
    }

    /// True when `id` currently has an in-flight download.
    pub fn is_active(&self, id: &str) -> bool {
        self.lock().contains_key(id)
    }

    /// Snapshot of all in-flight downloads (sorted by id for stable output).
    pub fn snapshot(&self) -> Vec<DownloadInfo> {
        let entries = self.lock();
        let mut out: Vec<DownloadInfo> = entries.iter().map(|(id, slot)| slot.info(id)).collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begin_tracks_progress_and_finish_releases_id() {
        let registry = DownloadsRegistry::default();
        let slot = registry
            .try_begin("model-a", DownloadKind::Install, 100)
            .unwrap();
        assert!(!slot.is_cancelled());
        assert_eq!(slot.kind(), DownloadKind::Install);

        // Duplicate id (same or different kind) is rejected while active.
        let dup = registry
            .try_begin("model-a", DownloadKind::UrlImport, 1)
            .unwrap_err();
        assert_eq!(dup.id, "model-a");

        assert!(registry.progress("model-a", 42, 100));
        assert!(!registry.progress("missing", 1, 2));
        assert_eq!(
            registry.snapshot(),
            vec![DownloadInfo {
                id: "model-a".to_string(),
                bytes: 42,
                total: 100,
                kind: DownloadKind::Install,
            }]
        );

        assert!(registry.cancel("model-a"));
        assert!(slot.is_cancelled());
        assert!(!registry.cancel("missing"));

        registry.finish("model-a", &slot);
        assert!(registry.snapshot().is_empty());
        assert!(!registry.is_active("model-a"));
        // A fresh slot for the same id starts uncancelled.
        let fresh = registry
            .try_begin("model-a", DownloadKind::Install, 5)
            .unwrap();
        assert!(!fresh.is_cancelled());
        // Finishing a stale slot must not remove the new entry.
        registry.finish("model-a", &slot);
        assert!(registry.is_active("model-a"));
        registry.finish("model-a", &fresh);
    }

    #[test]
    fn rekey_moves_slot_and_rejects_target_collision() {
        let registry = DownloadsRegistry::default();
        let slot = registry
            .try_begin("url-import", DownloadKind::UrlImport, 0)
            .unwrap();
        registry.rekey("url-import", "imported-model").unwrap();
        assert!(!registry.is_active("url-import"));
        assert!(registry.is_active("imported-model"));
        // Cancel via the new id reaches the same slot/flag.
        assert!(registry.cancel("imported-model"));
        assert!(slot.is_cancelled());

        let other = registry
            .try_begin("installing", DownloadKind::Install, 10)
            .unwrap();
        let err = registry.rekey("installing", "imported-model").unwrap_err();
        assert_eq!(err.id, "imported-model");
        // Failed rekey leaves the source entry in place.
        assert!(registry.is_active("installing"));
        registry.finish("installing", &other);
        registry.finish("imported-model", &slot);
        assert!(registry.snapshot().is_empty());
    }

    #[test]
    fn snapshot_is_sorted_by_id_and_keeps_kinds() {
        let registry = DownloadsRegistry::default();
        let b = registry.try_begin("b", DownloadKind::UrlImport, 2).unwrap();
        let a = registry.try_begin("a", DownloadKind::Install, 1).unwrap();
        b.update_progress(1, 2);
        let ids: Vec<String> = registry.snapshot().into_iter().map(|d| d.id).collect();
        assert_eq!(ids, vec!["a", "b"]);
        assert_eq!(registry.snapshot()[1].kind, DownloadKind::UrlImport);
        registry.finish("a", &a);
        registry.finish("b", &b);
    }
}

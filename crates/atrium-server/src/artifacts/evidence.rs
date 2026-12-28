//! A row lock keeps an artifact's identity stable. It cannot stop storage
//! loss or extend retention while the owner waits for a database write.

use super::{ArtifactRecord, ArtifactStore};
use crate::queue::QueueError;
use std::collections::BTreeSet;
use std::sync::Arc;
use time::OffsetDateTime;

/// Keep only the identities needed to verify bytes again before commit.
/// Several roles and paths may intentionally refer to the same storage key.
#[derive(Clone)]
pub(crate) struct VerifiedFiles {
    store: ArtifactStore,
    blobs: Arc<BTreeSet<(String, String, u64)>>,
    pub(crate) expires_at: Option<OffsetDateTime>,
}

impl VerifiedFiles {
    pub(crate) fn new(store: &ArtifactStore) -> Self {
        Self {
            store: store.clone(),
            blobs: Arc::default(),
            expires_at: None,
        }
    }

    pub(crate) fn include(&mut self, record: &ArtifactRecord) {
        Arc::make_mut(&mut self.blobs).insert((
            record.storage_key.clone(),
            record.sha256.clone(),
            record.size_bytes,
        ));
        if let Some(end) = record.retention_until {
            self.expires_at = Some(self.expires_at.map_or(end, |current| current.min(end)));
        }
    }

    pub(crate) fn expired(&self, now: OffsetDateTime) -> bool {
        self.expires_at.is_some_and(|end| end <= now)
    }

    pub(crate) async fn available(&self) -> Result<bool, QueueError> {
        let files = self.clone();
        tokio::task::spawn_blocking(move || {
            files
                .blobs
                .iter()
                .all(|(key, hash, size)| files.store.verify_blob(key, hash, Some(*size)).is_ok())
        })
        .await
        .map_err(|_| QueueError::Internal("artifact verification interrupted"))
    }
}

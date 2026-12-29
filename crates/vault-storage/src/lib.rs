//! Shared backend-agnostic physical object repository interface.
//!
//! Both physical storage engines (filesystem and append-only segment store)
//! implement [`ObjectRepository`] so higher layers never depend on storage
//! layout details.

use std::fmt;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use vault_core::{FencingToken, ObjectId, Result};

/// Supported physical storage backend implementations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageBackendKind {
    /// Content-sharded filesystem object store.
    Filesystem,
    /// Append-only segment store with rebuildable indexes.
    AppendOnly,
}

impl fmt::Display for StorageBackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Filesystem => f.write_str("filesystem"),
            Self::AppendOnly => f.write_str("append_only"),
        }
    }
}

/// Result returned after a durable object `put` operation completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutObjectResult {
    /// Content identifier verified and published.
    pub object_id: ObjectId,
    /// Number of bytes durably persisted.
    pub stored_size: u64,
    /// `true` if the object already existed and passed verification.
    pub already_existed: bool,
}

/// Result returned after a fenced deletion attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteObjectResult {
    /// Object was present and safely deleted under the supplied fence.
    Deleted,
    /// Object was already absent (idempotent deletion).
    NotPresent,
}

/// Outcome of inspecting a stored physical object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectIntegrityStatus {
    /// Physical object was read and matched its expected cryptographic identity.
    Valid,
    /// Object was not found in this repository.
    Missing,
    /// Object failed hash or checksum verification.
    Corrupt,
}

/// Detailed diagnostic report produced by [`ObjectRepository::inspect`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectInspection {
    /// Identifier of the inspected object.
    pub object_id: ObjectId,
    /// Backend reporting this inspection.
    pub backend: StorageBackendKind,
    /// Integrity verification status.
    pub status: ObjectIntegrityStatus,
    /// Physical stored byte length when present.
    pub stored_size: Option<u64>,
    /// Actual computed digest when corruption was detected.
    pub actual_digest: Option<ObjectId>,
}

/// Common contract implemented by every Vault physical storage backend.
///
/// A successful [`Self::put`] call guarantees:
/// 1. Complete object bytes have been written.
/// 2. Content identity has been verified.
/// 3. Physical publication has completed atomically.
/// 4. Required storage synchronization (`fsync`) has completed.
/// 5. The object remains retrievable after process restart.
#[async_trait]
pub trait ObjectRepository: Send + Sync {
    /// Returns the kind of physical backend implementing this repository.
    fn backend_kind(&self) -> StorageBackendKind;

    /// Verifies and durably stores `data` under `object_id`.
    ///
    /// Duplicate writes are idempotent: an already-present object must be
    /// verified before being reported as successfully stored.
    async fn put(&self, object_id: ObjectId, data: &[u8]) -> Result<PutObjectResult>;

    /// Retrieves the stored bytes for `object_id`, returning an error if
    /// missing or corrupted.
    async fn get(&self, object_id: ObjectId) -> Result<Vec<u8>>;

    /// Returns whether `object_id` currently exists in this repository.
    async fn contains(&self, object_id: ObjectId) -> Result<bool>;

    /// Deletes `object_id` guarded by a monotonically increasing `fence`.
    ///
    /// Implementations must reject stale fencing tokens.
    async fn delete(&self, object_id: ObjectId, fence: FencingToken) -> Result<DeleteObjectResult>;

    /// Flushes and synchronizes pending repository metadata and storage state.
    async fn sync(&self) -> Result<()>;

    /// Reads and cryptographically verifies the stored object, returning an
    /// explicit [`ObjectInspection`] report without deleting or modifying data.
    async fn inspect(&self, object_id: ObjectId) -> Result<ObjectInspection>;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use vault_chunking::{chunk_bytes, ChunkerConfig};
    use vault_compression::{compress_object, decompress_and_verify, CompressionConfig};
    use vault_hashing::hash_bytes;

    use super::*;

    #[test]
    fn repository_trait_is_object_safe() {
        fn _assert_object_safe(_: Arc<dyn ObjectRepository>) {}
    }

    #[test]
    fn end_to_end_chunk_hash_compress_reconstruct_pipeline() {
        let input = b"Vault Phase 2 deterministic object pipeline test payload! ".repeat(5_000);
        let cfg = ChunkerConfig::new(1024, 4096, 16384).unwrap();
        let comp = CompressionConfig::default();

        let chunks_a = chunk_bytes(&input, cfg).unwrap();
        let chunks_b = chunk_bytes(&input, cfg).unwrap();

        let stored_a: Vec<_> = chunks_a
            .iter()
            .map(|c| compress_object(&c.data, comp).unwrap())
            .collect();
        let ids_a: Vec<_> = stored_a.iter().map(|s| s.metadata.object_id).collect();
        let ids_b: Vec<_> = chunks_b.iter().map(|c| hash_bytes(&c.data)).collect();

        // Identical input always produces identical object identities.
        assert_eq!(ids_a, ids_b);

        // Lossless verified reconstruction across every chunk.
        let mut reconstructed = Vec::with_capacity(input.len());
        for item in &stored_a {
            let chunk_bytes =
                decompress_and_verify(&item.metadata, &item.payload, comp.max_decompressed_size)
                    .unwrap();
            reconstructed.extend_from_slice(&chunk_bytes);
        }
        assert_eq!(reconstructed, input);
        assert_eq!(hash_bytes(&reconstructed), hash_bytes(&input));
    }
}

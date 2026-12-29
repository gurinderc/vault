//! Zstandard compression and verified, size-bounded decompression.
//!
//! Object identity (`ObjectId`) is always calculated from the **uncompressed**
//! bytes before compression. Decompression enforces configured output limits,
//! checks the physical payload checksum, and verifies the reconstructed
//! uncompressed bytes against the logical [`ObjectId`].

use std::io::{Cursor, Read};
use std::time::{SystemTime, UNIX_EPOCH};

use vault_core::{
    CompressionType, ObjectMetadata, Result, VaultError, CURRENT_COMPRESSION_FORMAT_VERSION,
    CURRENT_OBJECT_FORMAT_VERSION,
};
use vault_hashing::{hash_bytes, verify_bytes};

/// Default Zstandard compression level balancing speed and ratio.
pub const DEFAULT_ZSTD_LEVEL: i32 = 3;

/// Default maximum decompressed object size (64 MiB).
pub const DEFAULT_MAX_DECOMPRESSED_SIZE: u64 = 64 * 1024 * 1024;

/// Configuration for object compression and decompression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressionConfig {
    /// Selected compression algorithm.
    pub algorithm: CompressionType,
    /// Zstandard compression level (ignored when `algorithm` is [`CompressionType::None`]).
    pub level: i32,
    /// Safety cap enforced during decompression to guard against malformed bombs.
    pub max_decompressed_size: u64,
}

impl CompressionConfig {
    /// Creates and validates a Zstandard compression configuration.
    pub fn zstd(level: i32, max_decompressed_size: u64) -> Result<Self> {
        let cfg = Self {
            algorithm: CompressionType::Zstd,
            level,
            max_decompressed_size,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Creates a configuration that stores raw uncompressed payloads.
    pub fn none(max_decompressed_size: u64) -> Result<Self> {
        let cfg = Self {
            algorithm: CompressionType::None,
            level: 0,
            max_decompressed_size,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Validates algorithm, compression level, and size limit invariants.
    pub fn validate(&self) -> Result<()> {
        if self.max_decompressed_size == 0 {
            return Err(VaultError::InvalidConfig(
                "max_decompressed_size must be greater than zero".into(),
            ));
        }
        if self.algorithm == CompressionType::Zstd && !(1..=22).contains(&self.level) {
            return Err(VaultError::InvalidConfig(format!(
                "zstd compression level must be in 1..=22, got {}",
                self.level
            )));
        }
        Ok(())
    }
}

impl Default for CompressionConfig {
    fn default() -> Self {
        Self {
            algorithm: CompressionType::Zstd,
            level: DEFAULT_ZSTD_LEVEL,
            max_decompressed_size: DEFAULT_MAX_DECOMPRESSED_SIZE,
        }
    }
}

/// Stored object payload paired with canonical [`ObjectMetadata`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressedObject {
    /// Canonical metadata preserving logical identity and physical checksum.
    pub metadata: ObjectMetadata,
    /// Physical bytes to persist (compressed if `compression_type == Zstd`).
    pub payload: Vec<u8>,
}

/// Compresses `raw` bytes according to `config` after computing the logical
/// BLAKE3-256 [`vault_core::ObjectId`] from the uncompressed input.
pub fn compress_object(raw: &[u8], config: CompressionConfig) -> Result<CompressedObject> {
    config.validate()?;

    let original_size = raw.len() as u64;
    if original_size > config.max_decompressed_size {
        return Err(VaultError::LimitExceeded(format!(
            "object size ({original_size}) exceeds configured limit ({})",
            config.max_decompressed_size
        )));
    }

    // Object identity is strictly based on uncompressed content.
    let object_id = hash_bytes(raw);

    let (payload, physical_checksum) = match config.algorithm {
        CompressionType::None => (raw.to_vec(), object_id),
        CompressionType::Zstd => {
            let compressed = zstd::bulk::compress(raw, config.level)
                .map_err(|err| VaultError::Compression(format!("zstd compress failed: {err}")))?;
            let checksum = hash_bytes(&compressed);
            (compressed, checksum)
        }
    };

    let created_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    let metadata = ObjectMetadata {
        object_id,
        original_size,
        stored_size: payload.len() as u64,
        compression_type: config.algorithm,
        compression_version: CURRENT_COMPRESSION_FORMAT_VERSION,
        format_version: CURRENT_OBJECT_FORMAT_VERSION,
        physical_checksum,
        created_at_unix_ms,
    };
    metadata.validate()?;

    Ok(CompressedObject { metadata, payload })
}

/// Decompresses `stored` bytes using `metadata` and verifies both physical
/// integrity and the logical BLAKE3-256 [`vault_core::ObjectId`].
pub fn decompress_and_verify(
    metadata: &ObjectMetadata,
    stored: &[u8],
    max_decompressed_size: u64,
) -> Result<Vec<u8>> {
    metadata.validate()?;

    if max_decompressed_size == 0 {
        return Err(VaultError::InvalidConfig(
            "max_decompressed_size must be greater than zero".into(),
        ));
    }
    if stored.len() as u64 != metadata.stored_size {
        return Err(VaultError::InvalidConfig(format!(
            "stored payload length ({}) does not match metadata stored_size ({})",
            stored.len(),
            metadata.stored_size
        )));
    }
    if metadata.original_size > max_decompressed_size {
        return Err(VaultError::LimitExceeded(format!(
            "declared original_size ({}) exceeds decompression limit ({max_decompressed_size})",
            metadata.original_size
        )));
    }

    // Verify physical payload integrity before attempting decompression.
    verify_bytes(metadata.physical_checksum, stored)?;

    let decoded = match metadata.compression_type {
        CompressionType::None => stored.to_vec(),
        CompressionType::Zstd => {
            let mut decoder =
                zstd::stream::read::Decoder::new(Cursor::new(stored)).map_err(|err| {
                    VaultError::Compression(format!("zstd decoder init failed: {err}"))
                })?;
            let read_cap = max_decompressed_size.saturating_add(1);
            let mut out = Vec::new();
            decoder
                .by_ref()
                .take(read_cap)
                .read_to_end(&mut out)
                .map_err(|err| VaultError::Compression(format!("zstd decompress failed: {err}")))?;

            if out.len() as u64 > max_decompressed_size {
                return Err(VaultError::LimitExceeded(format!(
                    "decompressed payload exceeded limit ({max_decompressed_size} bytes)"
                )));
            }
            out
        }
    };

    if decoded.len() as u64 != metadata.original_size {
        return Err(VaultError::Compression(format!(
            "decompressed length ({}) does not match metadata original_size ({})",
            decoded.len(),
            metadata.original_size
        )));
    }

    // Verify logical content identity on the uncompressed output.
    verify_bytes(metadata.object_id, &decoded)?;
    Ok(decoded)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use vault_core::ErrorCode;

    use super::*;

    #[test]
    fn identity_is_independent_of_compression_algorithm_and_level() {
        let data = b"Vault deduplicates identical uncompressed content regardless of compression."
            .repeat(500);
        let expected_id = hash_bytes(&data);

        let raw_obj =
            compress_object(&data, CompressionConfig::none(1024 * 1024).unwrap()).unwrap();
        let fast_zstd =
            compress_object(&data, CompressionConfig::zstd(1, 1024 * 1024).unwrap()).unwrap();
        let high_zstd =
            compress_object(&data, CompressionConfig::zstd(9, 1024 * 1024).unwrap()).unwrap();

        assert_eq!(raw_obj.metadata.object_id, expected_id);
        assert_eq!(fast_zstd.metadata.object_id, expected_id);
        assert_eq!(high_zstd.metadata.object_id, expected_id);
        assert!(fast_zstd.payload.len() < raw_obj.payload.len());

        assert_eq!(
            decompress_and_verify(&raw_obj.metadata, &raw_obj.payload, 1024 * 1024).unwrap(),
            data
        );
        assert_eq!(
            decompress_and_verify(&fast_zstd.metadata, &fast_zstd.payload, 1024 * 1024).unwrap(),
            data
        );
        assert_eq!(
            decompress_and_verify(&high_zstd.metadata, &high_zstd.payload, 1024 * 1024).unwrap(),
            data
        );
    }

    #[test]
    fn empty_payload_roundtrips_with_zstd_and_none() {
        for cfg in [
            CompressionConfig::none(1024).unwrap(),
            CompressionConfig::zstd(3, 1024).unwrap(),
        ] {
            let compressed = compress_object(b"", cfg).unwrap();
            assert_eq!(compressed.metadata.original_size, 0);
            let decoded =
                decompress_and_verify(&compressed.metadata, &compressed.payload, 1024).unwrap();
            assert!(decoded.is_empty());
        }
    }

    #[test]
    fn rejects_invalid_compression_config() {
        assert!(CompressionConfig::zstd(0, 1024).is_err());
        assert!(CompressionConfig::zstd(23, 1024).is_err());
        assert!(CompressionConfig::none(0).is_err());
    }

    #[test]
    fn rejects_corrupted_physical_payload() {
        let data = b"integrity protected data".repeat(50);
        let mut obj = compress_object(&data, CompressionConfig::default()).unwrap();
        let last = obj.payload.len() - 1;
        obj.payload[last] ^= 0xff;

        let err = decompress_and_verify(&obj.metadata, &obj.payload, DEFAULT_MAX_DECOMPRESSED_SIZE)
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::IntegrityMismatch);
    }

    #[test]
    fn rejects_malformed_zstd_frame_even_with_matching_physical_checksum() {
        let malformed = b"this is definitely not a valid zstd frame".to_vec();
        let checksum = hash_bytes(&malformed);
        let metadata = ObjectMetadata {
            object_id: hash_bytes(b"expected"),
            original_size: 8,
            stored_size: malformed.len() as u64,
            compression_type: CompressionType::Zstd,
            compression_version: CURRENT_COMPRESSION_FORMAT_VERSION,
            format_version: CURRENT_OBJECT_FORMAT_VERSION,
            physical_checksum: checksum,
            created_at_unix_ms: 0,
        };

        let err = decompress_and_verify(&metadata, &malformed, 1024).unwrap_err();
        assert_eq!(err.code(), ErrorCode::Internal);
    }

    #[test]
    fn enforces_decompression_size_limit_against_metadata_and_expansion() {
        let data = vec![b'A'; 4096];
        let obj = compress_object(&data, CompressionConfig::zstd(3, 8192).unwrap()).unwrap();
        // Confirm compressed size is much smaller than the limit.
        assert!(obj.payload.len() < 256);

        let err = decompress_and_verify(&obj.metadata, &obj.payload, 1024).unwrap_err();
        assert_eq!(err.code(), ErrorCode::LimitExceeded);

        // Even if metadata lies about original_size, actual expansion cap catches it.
        let mut lying_meta = obj.metadata.clone();
        lying_meta.original_size = 100;
        let err = decompress_and_verify(&lying_meta, &obj.payload, 1024).unwrap_err();
        assert_eq!(err.code(), ErrorCode::LimitExceeded);
    }

    #[test]
    fn rejects_logical_hash_mismatch_after_valid_decompression() {
        let data = b"real content".repeat(20);
        let mut obj = compress_object(&data, CompressionConfig::default()).unwrap();
        obj.metadata.object_id = hash_bytes(b"wrong expected content");

        let err = decompress_and_verify(&obj.metadata, &obj.payload, DEFAULT_MAX_DECOMPRESSED_SIZE)
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::IntegrityMismatch);
    }
}

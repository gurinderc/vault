//! Cryptographic content hashing and verification using BLAKE3-256.
//!
//! All logical object identities in Vault are 32-byte BLAKE3 digests computed
//! over the original **uncompressed** content bytes.

use std::io::Read;

use vault_core::{ObjectId, Result, VaultError};

/// Size of the streaming buffer used when hashing from a [`Read`] source.
const STREAM_BUFFER_SIZE: usize = 64 * 1024;

/// Incremental BLAKE3-256 hasher producing a Vault [`ObjectId`].
#[derive(Debug, Clone)]
pub struct ObjectHasher {
    inner: blake3::Hasher,
}

impl ObjectHasher {
    /// Creates a new incremental object hasher.
    pub fn new() -> Self {
        Self {
            inner: blake3::Hasher::new(),
        }
    }

    /// Creates a domain-separated incremental hasher for typed structures
    /// (e.g., `"vault:chunk:v1"`, `"vault:file:v1"`).
    pub fn new_with_domain(domain: &str) -> Self {
        let mut inner = blake3::Hasher::new();
        inner.update(domain.as_bytes());
        Self { inner }
    }

    /// Absorbs additional uncompressed content bytes into the hash state.
    pub fn update(&mut self, bytes: &[u8]) {
        self.inner.update(bytes);
    }

    /// Finalizes the digest and returns the resulting [`ObjectId`].
    pub fn finalize(self) -> ObjectId {
        let digest = self.inner.finalize();
        ObjectId::from_bytes(*digest.as_bytes())
    }
}

impl Default for ObjectHasher {
    fn default() -> Self {
        Self::new()
    }
}

/// Computes the BLAKE3-256 [`ObjectId`] of an in-memory byte slice.
pub fn hash_bytes(bytes: &[u8]) -> ObjectId {
    let digest = blake3::hash(bytes);
    ObjectId::from_bytes(*digest.as_bytes())
}

/// Computes a domain-separated BLAKE3-256 digest over `domain || bytes`.
pub fn hash_with_domain(domain: &str, bytes: &[u8]) -> ObjectId {
    let mut hasher = ObjectHasher::new_with_domain(domain);
    hasher.update(bytes);
    hasher.finalize()
}

/// Streams bytes from `reader`, returning the computed [`ObjectId`] and total
/// number of bytes read without buffering the entire input in memory.
pub fn hash_reader<R: Read>(mut reader: R) -> Result<(ObjectId, u64)> {
    let mut hasher = ObjectHasher::new();
    let mut buf = [0u8; STREAM_BUFFER_SIZE];
    let mut total = 0u64;

    loop {
        let read = reader.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
        total = total
            .checked_add(read as u64)
            .ok_or_else(|| VaultError::LimitExceeded("hashed byte count overflowed u64".into()))?;
    }

    Ok((hasher.finalize(), total))
}

/// Verifies that `bytes` match the expected [`ObjectId`].
pub fn verify_bytes(expected: ObjectId, bytes: &[u8]) -> Result<()> {
    let actual = hash_bytes(bytes);
    if actual != expected {
        return Err(VaultError::IntegrityMismatch {
            expected: expected.to_hex(),
            actual: actual.to_hex(),
        });
    }
    Ok(())
}

/// Streams bytes from `reader` and verifies that their digest matches `expected`.
/// Returns the total byte count verified on success.
pub fn verify_reader<R: Read>(expected: ObjectId, reader: R) -> Result<u64> {
    let (actual, len) = hash_reader(reader)?;
    if actual != expected {
        return Err(VaultError::IntegrityMismatch {
            expected: expected.to_hex(),
            actual: actual.to_hex(),
        });
    }
    Ok(len)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn empty_input_matches_known_blake3_vector() {
        let id = hash_bytes(b"");
        assert_eq!(
            id.to_hex(),
            "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
        );
    }

    #[test]
    fn hashing_is_deterministic_across_memory_incremental_and_streaming() {
        let data = b"vault content-addressable storage".repeat(5_000);
        let from_bytes = hash_bytes(&data);

        let mut inc = ObjectHasher::new();
        for chunk in data.chunks(1024) {
            inc.update(chunk);
        }
        let from_inc = inc.finalize();

        let (from_reader, len) = hash_reader(Cursor::new(&data)).unwrap();

        assert_eq!(from_bytes, from_inc);
        assert_eq!(from_bytes, from_reader);
        assert_eq!(len, data.len() as u64);
    }

    #[test]
    fn verify_accepts_matching_and_rejects_corrupted_data() {
        let data = b"immutable payload";
        let expected = hash_bytes(data);
        assert!(verify_bytes(expected, data).is_ok());
        assert_eq!(
            verify_reader(expected, Cursor::new(data)).unwrap(),
            data.len() as u64
        );

        let err = verify_bytes(expected, b"tampered! payload").unwrap_err();
        assert_eq!(err.code(), vault_core::ErrorCode::IntegrityMismatch);

        let err = verify_reader(expected, Cursor::new(b"tampered! payload")).unwrap_err();
        assert_eq!(err.code(), vault_core::ErrorCode::IntegrityMismatch);
    }

    #[test]
    fn domain_separation_prevents_cross_type_collisions() {
        let payload = b"same bytes";
        assert_ne!(
            hash_with_domain("vault:chunk:v1", payload),
            hash_with_domain("vault:file:v1", payload)
        );
        assert_ne!(
            hash_with_domain("vault:chunk:v1", payload),
            hash_bytes(payload)
        );
    }
}

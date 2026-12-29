//! Canonical content-addressable object types, metadata, and lifecycle states.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Result, VaultError};

/// Exact byte length of a BLAKE3-256 object identifier.
pub const OBJECT_ID_LEN: usize = 32;

/// Current canonical object metadata format version.
pub const CURRENT_OBJECT_FORMAT_VERSION: u16 = 1;

/// Current compression envelope format version.
pub const CURRENT_COMPRESSION_FORMAT_VERSION: u16 = 1;

/// Immutable 256-bit (32-byte) content-addressable object identifier.
///
/// Object identifiers are always derived from the **uncompressed** content
/// bytes using BLAKE3-256.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId([u8; OBJECT_ID_LEN]);

impl ObjectId {
    /// Constructs an [`ObjectId`] from its raw 32-byte digest.
    pub const fn from_bytes(bytes: [u8; OBJECT_ID_LEN]) -> Self {
        Self(bytes)
    }

    /// Parses an [`ObjectId`] from a byte slice, verifying exact 32-byte length.
    pub fn try_from_slice(slice: &[u8]) -> Result<Self> {
        let bytes: [u8; OBJECT_ID_LEN] = slice.try_into().map_err(|_| {
            VaultError::InvalidConfig(format!(
                "object ID must be exactly {OBJECT_ID_LEN} bytes, got {}",
                slice.len()
            ))
        })?;
        Ok(Self(bytes))
    }

    /// Returns the raw 32-byte digest.
    pub const fn as_bytes(&self) -> &[u8; OBJECT_ID_LEN] {
        &self.0
    }

    /// Encodes this identifier as a canonical 64-character lowercase hex string.
    pub fn to_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(OBJECT_ID_LEN * 2);
        for &byte in &self.0 {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
        out
    }

    /// Decodes a canonical 64-character lowercase hex string into an [`ObjectId`].
    pub fn from_hex(hex: &str) -> Result<Self> {
        if hex.len() != OBJECT_ID_LEN * 2 {
            return Err(VaultError::InvalidConfig(format!(
                "object ID hex must be {} characters, got {}",
                OBJECT_ID_LEN * 2,
                hex.len()
            )));
        }

        let raw = hex.as_bytes();
        let mut out = [0u8; OBJECT_ID_LEN];
        for (i, slot) in out.iter_mut().enumerate() {
            let hi = decode_lower_hex_nibble(raw[i * 2], hex)?;
            let lo = decode_lower_hex_nibble(raw[i * 2 + 1], hex)?;
            *slot = (hi << 4) | lo;
        }
        Ok(Self(out))
    }

    /// Returns the two-character shard prefix used for directory sharding (e.g. `"ab"`).
    pub fn shard_prefix(&self) -> String {
        let hex = self.to_hex();
        hex[..2].to_owned()
    }
}

fn decode_lower_hex_nibble(byte: u8, original: &str) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(VaultError::InvalidConfig(format!(
            "object ID hex '{original}' contains non-canonical character '{}'",
            byte as char
        ))),
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ObjectId({})", self.to_hex())
    }
}

impl FromStr for ObjectId {
    type Err = VaultError;

    fn from_str(s: &str) -> Result<Self> {
        Self::from_hex(s)
    }
}

impl Serialize for ObjectId {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for ObjectId {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Self::from_hex(&s).map_err(serde::de::Error::custom)
    }
}

/// Supported payload compression algorithms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompressionType {
    /// Uncompressed raw payload bytes.
    None,
    /// Zstandard compressed payload bytes.
    Zstd,
}

impl CompressionType {
    /// Returns the stable binary tag used in on-disk record formats.
    pub const fn tag(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Zstd => 1,
        }
    }

    /// Parses a binary tag into a [`CompressionType`].
    pub fn from_tag(tag: u8) -> Result<Self> {
        match tag {
            0 => Ok(Self::None),
            1 => Ok(Self::Zstd),
            other => Err(VaultError::InvalidConfig(format!(
                "unknown compression algorithm tag {other}"
            ))),
        }
    }
}

impl fmt::Display for CompressionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("none"),
            Self::Zstd => f.write_str("zstd"),
        }
    }
}

/// Canonical metadata describing an immutable stored object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectMetadata {
    /// Logical content identifier (BLAKE3-256 of uncompressed content).
    pub object_id: ObjectId,
    /// Size of the original uncompressed content in bytes.
    pub original_size: u64,
    /// Size of the stored (possibly compressed) payload in bytes.
    pub stored_size: u64,
    /// Compression algorithm applied to the stored payload.
    pub compression_type: CompressionType,
    /// Version of the compression payload format.
    pub compression_version: u16,
    /// Version of the logical object format.
    pub format_version: u16,
    /// BLAKE3-256 checksum of the stored (physical) payload bytes.
    pub physical_checksum: ObjectId,
    /// Creation timestamp as Unix epoch milliseconds.
    pub created_at_unix_ms: u64,
}

impl ObjectMetadata {
    /// Validates structural and format invariants on this metadata record.
    pub fn validate(&self) -> Result<()> {
        if self.format_version == 0 || self.format_version > CURRENT_OBJECT_FORMAT_VERSION {
            return Err(VaultError::InvalidConfig(format!(
                "unsupported object format version {}",
                self.format_version
            )));
        }
        if self.compression_version == 0
            || self.compression_version > CURRENT_COMPRESSION_FORMAT_VERSION
        {
            return Err(VaultError::InvalidConfig(format!(
                "unsupported compression format version {}",
                self.compression_version
            )));
        }
        if self.compression_type == CompressionType::None {
            if self.stored_size != self.original_size {
                return Err(VaultError::InvalidConfig(format!(
                    "uncompressed object stored_size ({}) must equal original_size ({})",
                    self.stored_size, self.original_size
                )));
            }
            if self.physical_checksum != self.object_id {
                return Err(VaultError::InvalidConfig(
                    "uncompressed object physical_checksum must equal object_id".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Logical lifecycle state of an object in Vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectLifecycle {
    /// Object bytes are currently being received.
    Receiving,
    /// Complete payload has been staged locally prior to replication.
    Staged,
    /// Replication across target nodes is in progress.
    Replicating,
    /// Durability threshold (>= 2 distinct durable replicas) has been met.
    Durable,
    /// Object is referenced by at least one committed snapshot.
    Referenced,
}

impl ObjectLifecycle {
    /// Returns whether transitioning from `self` to `next` is valid.
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Receiving, Self::Staged)
                | (Self::Staged, Self::Replicating)
                | (Self::Replicating, Self::Durable)
                | (Self::Durable, Self::Referenced)
                | (Self::Referenced, Self::Durable)
        )
    }

    /// Validates and performs a lifecycle state transition.
    pub fn transition_to(self, next: Self) -> Result<Self> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(VaultError::InvalidTransition {
                from: self.as_str().to_owned(),
                to: next.as_str().to_owned(),
            })
        }
    }

    /// Returns the canonical uppercase state label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Receiving => "RECEIVING",
            Self::Staged => "STAGED",
            Self::Replicating => "REPLICATING",
            Self::Durable => "DURABLE",
            Self::Referenced => "REFERENCED",
        }
    }
}

/// Physical state of an individual object replica on a storage node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReplicaState {
    /// Placement selected, transfer not yet started.
    Pending,
    /// Replica bytes are currently being streamed.
    Receiving,
    /// Replica bytes have been written locally prior to publication.
    Staged,
    /// Replica is durably stored and synchronized.
    Durable,
    /// Replica is undergoing cryptographic integrity verification.
    Verifying,
    /// Replica failed integrity verification.
    Corrupt,
    /// Expected replica was not found on physical storage.
    Missing,
    /// Replica is scheduled for fenced deletion.
    Deleting,
    /// Replica has been physically deleted.
    Deleted,
}

/// Monotonically increasing fencing token protecting destructive operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FencingToken(pub u64);

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn object_id_hex_roundtrip_and_shard() {
        let mut bytes = [0u8; OBJECT_ID_LEN];
        bytes[0] = 0xab;
        bytes[31] = 0x0f;
        let id = ObjectId::from_bytes(bytes);

        let hex = id.to_hex();
        assert_eq!(hex.len(), 64);
        assert!(hex.starts_with("ab"));
        assert!(hex.ends_with("0f"));
        assert_eq!(id.shard_prefix(), "ab");
        assert_eq!(ObjectId::from_hex(&hex).unwrap(), id);
        assert_eq!(id.to_string().parse::<ObjectId>().unwrap(), id);
    }

    #[test]
    fn object_id_rejects_invalid_inputs() {
        assert!(ObjectId::try_from_slice(&[0u8; 31]).is_err());
        assert!(ObjectId::from_hex("abcd").is_err());
        // Uppercase hex is rejected to preserve canonical lowercase encoding.
        assert!(ObjectId::from_hex(&"A".repeat(64)).is_err());
        assert!(ObjectId::from_hex(&"z".repeat(64)).is_err());
    }

    #[test]
    fn object_id_serde_uses_hex() {
        let id = ObjectId::from_bytes([0x42; OBJECT_ID_LEN]);
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{}\"", "42".repeat(32)));
        let decoded: ObjectId = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, id);
    }

    #[test]
    fn compression_type_tag_roundtrip() {
        assert_eq!(
            CompressionType::from_tag(CompressionType::None.tag()).unwrap(),
            CompressionType::None
        );
        assert_eq!(
            CompressionType::from_tag(CompressionType::Zstd.tag()).unwrap(),
            CompressionType::Zstd
        );
        assert!(CompressionType::from_tag(99).is_err());
    }

    #[test]
    fn object_metadata_validation_enforces_invariants() {
        let id = ObjectId::from_bytes([1u8; OBJECT_ID_LEN]);
        let mut meta = ObjectMetadata {
            object_id: id,
            original_size: 128,
            stored_size: 128,
            compression_type: CompressionType::None,
            compression_version: CURRENT_COMPRESSION_FORMAT_VERSION,
            format_version: CURRENT_OBJECT_FORMAT_VERSION,
            physical_checksum: id,
            created_at_unix_ms: 1_700_000_000_000,
        };
        assert!(meta.validate().is_ok());

        meta.stored_size = 64;
        assert!(meta.validate().is_err());

        meta.stored_size = 128;
        meta.physical_checksum = ObjectId::from_bytes([2u8; OBJECT_ID_LEN]);
        assert!(meta.validate().is_err());

        meta.physical_checksum = id;
        meta.format_version = 0;
        assert!(meta.validate().is_err());

        meta.format_version = CURRENT_OBJECT_FORMAT_VERSION;
        meta.compression_type = CompressionType::Zstd;
        meta.stored_size = 64;
        meta.physical_checksum = ObjectId::from_bytes([3u8; OBJECT_ID_LEN]);
        assert!(meta.validate().is_ok());
    }

    #[test]
    fn lifecycle_transitions_follow_state_machine() {
        let state = ObjectLifecycle::Receiving
            .transition_to(ObjectLifecycle::Staged)
            .unwrap()
            .transition_to(ObjectLifecycle::Replicating)
            .unwrap()
            .transition_to(ObjectLifecycle::Durable)
            .unwrap()
            .transition_to(ObjectLifecycle::Referenced)
            .unwrap();
        assert_eq!(state, ObjectLifecycle::Referenced);
        assert!(state.transition_to(ObjectLifecycle::Durable).is_ok());
        assert!(ObjectLifecycle::Receiving
            .transition_to(ObjectLifecycle::Durable)
            .is_err());
        assert!(ObjectLifecycle::Staged
            .transition_to(ObjectLifecycle::Referenced)
            .is_err());
    }
}

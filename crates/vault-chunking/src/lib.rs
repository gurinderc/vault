//! Deterministic streaming FastCDC content-defined chunking.
//!
//! Default parameters match Vault's architecture baseline:
//! - Minimum chunk size: 256 KiB
//! - Target (average) chunk size: 1 MiB
//! - Maximum chunk size: 4 MiB

use std::io::{Cursor, Read};

use fastcdc::v2020::StreamCDC;
use vault_core::{Result, VaultError};

/// Default minimum chunk size (256 KiB).
pub const DEFAULT_MIN_CHUNK_SIZE: u32 = 256 * 1024;
/// Default target average chunk size (1 MiB).
pub const DEFAULT_AVG_CHUNK_SIZE: u32 = 1024 * 1024;
/// Default maximum chunk size (4 MiB).
pub const DEFAULT_MAX_CHUNK_SIZE: u32 = 4 * 1024 * 1024;

/// Configuration parameters for FastCDC content-defined chunking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkerConfig {
    /// Minimum chunk size in bytes (except for the final chunk of a stream).
    pub min_size: u32,
    /// Target average chunk size in bytes.
    pub avg_size: u32,
    /// Maximum chunk size in bytes.
    pub max_size: u32,
}

impl ChunkerConfig {
    /// Creates and validates a custom [`ChunkerConfig`].
    pub fn new(min_size: u32, avg_size: u32, max_size: u32) -> Result<Self> {
        let config = Self {
            min_size,
            avg_size,
            max_size,
        };
        config.validate()?;
        Ok(config)
    }

    /// Validates FastCDC chunk size ordering and lower bounds.
    pub fn validate(&self) -> Result<()> {
        if self.min_size < 64 {
            return Err(VaultError::InvalidConfig(format!(
                "min_size must be at least 64 bytes, got {}",
                self.min_size
            )));
        }
        if self.min_size > self.avg_size {
            return Err(VaultError::InvalidConfig(format!(
                "min_size ({}) must not exceed avg_size ({})",
                self.min_size, self.avg_size
            )));
        }
        if self.avg_size > self.max_size {
            return Err(VaultError::InvalidConfig(format!(
                "avg_size ({}) must not exceed max_size ({})",
                self.avg_size, self.max_size
            )));
        }
        Ok(())
    }
}

impl Default for ChunkerConfig {
    fn default() -> Self {
        Self {
            min_size: DEFAULT_MIN_CHUNK_SIZE,
            avg_size: DEFAULT_AVG_CHUNK_SIZE,
            max_size: DEFAULT_MAX_CHUNK_SIZE,
        }
    }
}

/// A single content-defined chunk emitted by [`FastCdcStream`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// Byte offset of this chunk within the original input stream.
    pub offset: u64,
    /// Length of this chunk in bytes.
    pub length: usize,
    /// Uncompressed chunk bytes.
    pub data: Vec<u8>,
}

/// Streaming FastCDC chunker implementing `Iterator<Item = Result<Chunk>>`.
pub struct FastCdcStream<R: Read> {
    inner: StreamCDC<R>,
}

impl<R: Read> FastCdcStream<R> {
    /// Creates a new streaming chunker from `reader` and validated `config`.
    pub fn new(reader: R, config: ChunkerConfig) -> Result<Self> {
        config.validate()?;
        let min_size = usize::try_from(config.min_size)
            .map_err(|_| VaultError::InvalidConfig("min_size does not fit in usize".into()))?;
        let avg_size = usize::try_from(config.avg_size)
            .map_err(|_| VaultError::InvalidConfig("avg_size does not fit in usize".into()))?;
        let max_size = usize::try_from(config.max_size)
            .map_err(|_| VaultError::InvalidConfig("max_size does not fit in usize".into()))?;
        Ok(Self {
            inner: StreamCDC::new(reader, min_size, avg_size, max_size),
        })
    }
}

impl<R: Read> Iterator for FastCdcStream<R> {
    type Item = Result<Chunk>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.inner.next()? {
            Ok(chunk) => Some(Ok(Chunk {
                offset: chunk.offset,
                length: chunk.length,
                data: chunk.data,
            })),
            Err(err) => Some(Err(VaultError::Internal(format!(
                "fastcdc chunking error: {err}"
            )))),
        }
    }
}

/// Chunks all bytes from `reader` using `config`.
pub fn chunk_reader<R: Read>(reader: R, config: ChunkerConfig) -> Result<Vec<Chunk>> {
    FastCdcStream::new(reader, config)?.collect()
}

/// Chunks an in-memory slice using `config`.
pub fn chunk_bytes(bytes: &[u8], config: ChunkerConfig) -> Result<Vec<Chunk>> {
    chunk_reader(Cursor::new(bytes), config)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn synthetic_data(len: usize) -> Vec<u8> {
        // Deterministic pseudo-random byte sequence (xorshift32).
        let mut state: u32 = 0x9e37_79b9;
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            out.push((state & 0xff) as u8);
        }
        out
    }

    #[test]
    fn default_config_matches_architecture_baseline() {
        let cfg = ChunkerConfig::default();
        assert_eq!(cfg.min_size, 256 * 1024);
        assert_eq!(cfg.avg_size, 1024 * 1024);
        assert_eq!(cfg.max_size, 4 * 1024 * 1024);
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn rejects_invalid_configs() {
        assert!(ChunkerConfig::new(16, 1024, 4096).is_err());
        assert!(ChunkerConfig::new(4096, 1024, 8192).is_err());
        assert!(ChunkerConfig::new(1024, 8192, 4096).is_err());
    }

    #[test]
    fn empty_input_produces_no_chunks() {
        let chunks = chunk_bytes(b"", ChunkerConfig::default()).unwrap();
        assert!(chunks.is_empty());
    }

    #[test]
    fn small_input_produces_single_exact_chunk() {
        let data = b"small payload".to_vec();
        let chunks = chunk_bytes(&data, ChunkerConfig::default()).unwrap();
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].offset, 0);
        assert_eq!(chunks[0].length, data.len());
        assert_eq!(chunks[0].data, data);
    }

    #[test]
    fn chunking_is_deterministic_bounded_and_lossless() {
        let cfg = ChunkerConfig::new(1024, 4096, 16384).unwrap();
        let data = synthetic_data(128 * 1024);

        let first = chunk_bytes(&data, cfg).unwrap();
        let second = chunk_bytes(&data, cfg).unwrap();
        assert_eq!(first, second);
        assert!(first.len() > 1);

        let mut reconstructed = Vec::new();
        let mut expected_offset = 0u64;
        for (idx, chunk) in first.iter().enumerate() {
            assert_eq!(chunk.offset, expected_offset);
            assert_eq!(chunk.length, chunk.data.len());
            assert!(chunk.length <= cfg.max_size as usize);
            if idx + 1 < first.len() {
                assert!(chunk.length >= cfg.min_size as usize);
            }
            reconstructed.extend_from_slice(&chunk.data);
            expected_offset += chunk.length as u64;
        }
        assert_eq!(reconstructed, data);
    }

    #[test]
    fn prepending_bytes_preserves_most_downstream_chunks() {
        let cfg = ChunkerConfig::new(1024, 4096, 16384).unwrap();
        let original = synthetic_data(192 * 1024);
        let mut shifted = b"inserted-prefix-bytes-for-cdc-test".to_vec();
        shifted.extend_from_slice(&original);

        let orig_chunks = chunk_bytes(&original, cfg).unwrap();
        let shifted_chunks = chunk_bytes(&shifted, cfg).unwrap();

        let orig_set: HashSet<&[u8]> = orig_chunks.iter().map(|c| c.data.as_slice()).collect();
        let reused = shifted_chunks
            .iter()
            .filter(|c| orig_set.contains(c.data.as_slice()))
            .count();

        assert!(
            reused >= orig_chunks.len() / 2,
            "expected CDC to reuse most chunks after prefix insert (reused {reused}/{})",
            orig_chunks.len()
        );
    }
}

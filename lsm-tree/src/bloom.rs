//! Bloom filter implementation for SSTable read optimization.

use xxhash_rust::xxh3::{xxh3_64, xxh3_64_with_seed};

/// A space-efficient probabilistic data structure for set membership.
#[derive(Clone, Debug)]
pub struct BloomFilter {
    bits: Vec<u64>,
    num_bits: usize,
    num_hashes: usize,
}

impl BloomFilter {
    /// Creates a new bloom filter optimized for the given parameters.
    pub fn new(expected_items: usize, false_positive_rate: f64) -> Self {
        let expected_items = expected_items.max(1);
        
        // Optimal parameters
        let ln2_squared = std::f64::consts::LN_2 * std::f64::consts::LN_2;
        let num_bits = (-(expected_items as f64) * false_positive_rate.ln() / ln2_squared)
            .ceil() as usize;
        let num_bits = num_bits.max(64);
        
        let num_hashes = ((num_bits as f64 / expected_items as f64) * std::f64::consts::LN_2)
            .ceil() as usize;
        let num_hashes = num_hashes.clamp(1, 30);

        let num_words = (num_bits + 63) / 64;

        BloomFilter {
            bits: vec![0u64; num_words],
            num_bits,
            num_hashes,
        }
    }

    /// Creates a bloom filter from raw data (for loading from SSTable).
    pub fn from_bytes(data: &[u8], num_bits: usize, num_hashes: usize) -> Self {
        let mut bits = vec![0u64; (num_bits + 63) / 64];
        for (i, chunk) in data.chunks(8).enumerate() {
            if i < bits.len() {
                let mut bytes = [0u8; 8];
                bytes[..chunk.len()].copy_from_slice(chunk);
                bits[i] = u64::from_le_bytes(bytes);
            }
        }
        BloomFilter {
            bits,
            num_bits,
            num_hashes,
        }
    }

    /// Returns the raw bytes of the filter.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.bits
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect()
    }

    /// Returns the number of bits.
    pub fn num_bits(&self) -> usize {
        self.num_bits
    }

    /// Returns the number of hash functions.
    pub fn num_hashes(&self) -> usize {
        self.num_hashes
    }

    /// Adds a key to the filter.
    pub fn add(&mut self, key: &[u8]) {
        let (h1, h2) = self.hash_pair(key);
        
        for i in 0..self.num_hashes {
            let idx = self.get_index(h1, h2, i);
            let word_idx = idx / 64;
            let bit_idx = idx % 64;
            self.bits[word_idx] |= 1u64 << bit_idx;
        }
    }

    /// Checks if a key might be in the set.
    pub fn may_contain(&self, key: &[u8]) -> bool {
        let (h1, h2) = self.hash_pair(key);
        
        for i in 0..self.num_hashes {
            let idx = self.get_index(h1, h2, i);
            let word_idx = idx / 64;
            let bit_idx = idx % 64;
            if (self.bits[word_idx] >> bit_idx) & 1 == 0 {
                return false;
            }
        }
        
        true
    }

    fn hash_pair(&self, key: &[u8]) -> (u64, u64) {
        let h1 = xxh3_64(key);
        let h2 = xxh3_64_with_seed(key, 0x9E3779B97F4A7C15);
        (h1, h2)
    }

    #[inline]
    fn get_index(&self, h1: u64, h2: u64, i: usize) -> usize {
        let hash = h1.wrapping_add((i as u64).wrapping_mul(h2));
        (hash as usize) % self.num_bits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic() {
        let mut bloom = BloomFilter::new(100, 0.01);
        
        bloom.add(b"hello");
        bloom.add(b"world");
        
        assert!(bloom.may_contain(b"hello"));
        assert!(bloom.may_contain(b"world"));
    }

    #[test]
    fn test_serialization() {
        let mut bloom = BloomFilter::new(100, 0.01);
        bloom.add(b"test");
        
        let bytes = bloom.to_bytes();
        let restored = BloomFilter::from_bytes(&bytes, bloom.num_bits(), bloom.num_hashes());
        
        assert!(restored.may_contain(b"test"));
    }
}

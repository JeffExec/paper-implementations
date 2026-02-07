//! # Bloom Filter
//!
//! A space-efficient probabilistic data structure for set membership testing.
//!
//! Based on Burton H. Bloom's 1970 paper:
//! "Space/Time Trade-offs in Hash Coding with Allowable Errors"
//!
//! ## Properties
//! - No false negatives: if an element was inserted, it will always be found
//! - Possible false positives: may report element exists when it doesn't
//! - Space efficient: uses ~10 bits per element for 1% false positive rate
//! - Fast: O(k) operations where k is typically 3-10

use std::hash::Hash;
use xxhash_rust::xxh3::{xxh3_64, xxh3_64_with_seed};

/// A Bloom filter for probabilistic set membership testing.
///
/// # Example
/// ```
/// use bloom_filter::BloomFilter;
///
/// let mut bloom = BloomFilter::new(1000, 0.01);
/// bloom.insert("hello");
/// assert!(bloom.contains("hello"));
/// ```
pub struct BloomFilter {
    /// Bit vector storing the filter state
    bits: Vec<u64>,
    /// Number of bits in the filter
    num_bits: usize,
    /// Number of hash functions to use
    num_hashes: usize,
    /// Count of inserted elements (approximate)
    count: usize,
}

impl BloomFilter {
    /// Creates a new Bloom filter optimized for the given parameters.
    ///
    /// # Arguments
    /// * `expected_items` - Expected number of items to insert
    /// * `false_positive_rate` - Desired false positive probability (0.0 to 1.0)
    ///
    /// # Panics
    /// Panics if `expected_items` is 0 or `false_positive_rate` is not in (0, 1).
    ///
    /// # Example
    /// ```
    /// use bloom_filter::BloomFilter;
    /// let bloom = BloomFilter::new(10_000, 0.01); // 1% false positive rate
    /// ```
    pub fn new(expected_items: usize, false_positive_rate: f64) -> Self {
        assert!(expected_items > 0, "expected_items must be positive");
        assert!(
            false_positive_rate > 0.0 && false_positive_rate < 1.0,
            "false_positive_rate must be between 0 and 1"
        );

        // Optimal number of bits: m = -n * ln(p) / (ln(2)^2)
        let ln2_squared = std::f64::consts::LN_2 * std::f64::consts::LN_2;
        let num_bits = (-(expected_items as f64) * false_positive_rate.ln() / ln2_squared).ceil() as usize;
        
        // Optimal number of hash functions: k = (m/n) * ln(2)
        let num_hashes = ((num_bits as f64 / expected_items as f64) * std::f64::consts::LN_2).ceil() as usize;
        let num_hashes = num_hashes.max(1); // At least 1 hash function

        Self::with_params(num_bits, num_hashes)
    }

    /// Creates a Bloom filter with explicit parameters.
    ///
    /// Use this when you need precise control over memory usage and hash count.
    pub fn with_params(num_bits: usize, num_hashes: usize) -> Self {
        assert!(num_bits > 0, "num_bits must be positive");
        assert!(num_hashes > 0, "num_hashes must be positive");

        // Round up to nearest u64 boundary
        let num_words = (num_bits + 63) / 64;
        
        BloomFilter {
            bits: vec![0u64; num_words],
            num_bits,
            num_hashes,
            count: 0,
        }
    }

    /// Inserts an item into the Bloom filter.
    ///
    /// After insertion, `contains()` will always return `true` for this item.
    pub fn insert<T: Hash + ?Sized>(&mut self, item: &T) {
        let (h1, h2) = self.hash_pair(item);
        
        for i in 0..self.num_hashes {
            let idx = self.get_index(h1, h2, i);
            self.set_bit(idx);
        }
        
        self.count += 1;
    }

    /// Checks if an item might be in the set.
    ///
    /// # Returns
    /// - `false`: Item is definitely NOT in the set
    /// - `true`: Item is PROBABLY in the set (may be false positive)
    pub fn contains<T: Hash + ?Sized>(&self, item: &T) -> bool {
        let (h1, h2) = self.hash_pair(item);
        
        for i in 0..self.num_hashes {
            let idx = self.get_index(h1, h2, i);
            if !self.get_bit(idx) {
                return false;
            }
        }
        
        true
    }

    /// Returns the number of items inserted.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Returns the size of the bit array in bits.
    pub fn size_bits(&self) -> usize {
        self.num_bits
    }

    /// Returns the number of hash functions used.
    pub fn num_hashes(&self) -> usize {
        self.num_hashes
    }

    /// Returns the approximate memory usage in bytes.
    pub fn memory_usage(&self) -> usize {
        self.bits.len() * 8 + std::mem::size_of::<Self>()
    }

    /// Estimates the current false positive rate based on fill ratio.
    ///
    /// Formula: (1 - e^(-kn/m))^k
    /// where k = num_hashes, n = count, m = num_bits
    pub fn estimated_false_positive_rate(&self) -> f64 {
        if self.count == 0 {
            return 0.0;
        }
        
        let k = self.num_hashes as f64;
        let n = self.count as f64;
        let m = self.num_bits as f64;
        
        let fill_ratio = 1.0 - (-k * n / m).exp();
        fill_ratio.powf(k)
    }

    /// Clears all bits, resetting the filter to empty state.
    pub fn clear(&mut self) {
        self.bits.fill(0);
        self.count = 0;
    }

    /// Computes two hash values for the Kirsch-Mitzenmacher optimization.
    /// 
    /// Instead of k independent hash functions, we use:
    /// g_i(x) = h1(x) + i * h2(x)
    /// 
    /// This has been proven to have the same false positive guarantees.
    fn hash_pair<T: Hash + ?Sized>(&self, item: &T) -> (u64, u64) {
        use std::hash::Hasher;
        
        // Build the byte representation
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        item.hash(&mut hasher);
        let key = hasher.finish().to_le_bytes();
        
        // Two different hashes using xxHash3
        let h1 = xxh3_64(&key);
        let h2 = xxh3_64_with_seed(&key, 0x9E3779B97F4A7C15); // Golden ratio constant
        
        (h1, h2)
    }

    /// Computes the bit index for the i-th hash function.
    #[inline]
    fn get_index(&self, h1: u64, h2: u64, i: usize) -> usize {
        // g_i(x) = h1 + i * h2
        let hash = h1.wrapping_add((i as u64).wrapping_mul(h2));
        (hash as usize) % self.num_bits
    }

    /// Sets a bit at the given index.
    #[inline]
    fn set_bit(&mut self, idx: usize) {
        let word_idx = idx / 64;
        let bit_idx = idx % 64;
        self.bits[word_idx] |= 1u64 << bit_idx;
    }

    /// Gets the bit value at the given index.
    #[inline]
    fn get_bit(&self, idx: usize) -> bool {
        let word_idx = idx / 64;
        let bit_idx = idx % 64;
        (self.bits[word_idx] >> bit_idx) & 1 == 1
    }
}

/// Calculates the optimal Bloom filter parameters.
///
/// # Arguments
/// * `n` - Expected number of elements
/// * `p` - Desired false positive probability
///
/// # Returns
/// Tuple of (optimal_bits, optimal_hashes)
pub fn optimal_params(n: usize, p: f64) -> (usize, usize) {
    let ln2_squared = std::f64::consts::LN_2 * std::f64::consts::LN_2;
    let m = (-(n as f64) * p.ln() / ln2_squared).ceil() as usize;
    let k = ((m as f64 / n as f64) * std::f64::consts::LN_2).ceil() as usize;
    (m, k.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_operations() {
        let mut bloom = BloomFilter::new(100, 0.01);
        
        // Insert items
        bloom.insert("apple");
        bloom.insert("banana");
        bloom.insert("cherry");
        
        // Should find inserted items
        assert!(bloom.contains("apple"));
        assert!(bloom.contains("banana"));
        assert!(bloom.contains("cherry"));
        
        // Very unlikely to find non-inserted items (not impossible though)
        // We test multiple to reduce flakiness
        let false_positives = ["grape", "orange", "mango", "kiwi", "pear"]
            .iter()
            .filter(|item| bloom.contains(*item))
            .count();
        
        // With 1% FP rate and 5 items, expecting ~0 false positives
        assert!(false_positives < 3, "Too many false positives");
    }

    #[test]
    fn test_no_false_negatives() {
        let mut bloom = BloomFilter::new(1000, 0.01);
        
        // Insert many items
        for i in 0..1000 {
            bloom.insert(&i);
        }
        
        // MUST find all inserted items - no false negatives allowed
        for i in 0..1000 {
            assert!(bloom.contains(&i), "False negative for {}", i);
        }
    }

    #[test]
    fn test_false_positive_rate() {
        let n = 10_000;
        let target_fpr = 0.01;
        let mut bloom = BloomFilter::new(n, target_fpr);
        
        // Insert n items
        for i in 0..n {
            bloom.insert(&i);
        }
        
        // Test with items that were NOT inserted
        let test_size = 10_000;
        let mut false_positives = 0;
        
        for i in n..(n + test_size) {
            if bloom.contains(&i) {
                false_positives += 1;
            }
        }
        
        let actual_fpr = false_positives as f64 / test_size as f64;
        
        // Allow some margin (2x target rate) due to statistical variation
        assert!(
            actual_fpr < target_fpr * 2.0,
            "False positive rate {} exceeds 2x target {}",
            actual_fpr,
            target_fpr
        );
    }

    #[test]
    fn test_different_types() {
        let mut bloom = BloomFilter::new(100, 0.01);
        
        // Test with different types
        bloom.insert(&42i32);
        bloom.insert(&42i64);
        bloom.insert("string slice");
        bloom.insert(&vec![1, 2, 3]);
        
        assert!(bloom.contains(&42i32));
        assert!(bloom.contains(&42i64));
        assert!(bloom.contains("string slice"));
        assert!(bloom.contains(&vec![1, 2, 3]));
    }

    #[test]
    fn test_clear() {
        let mut bloom = BloomFilter::new(100, 0.01);
        
        bloom.insert("test");
        assert!(bloom.contains("test"));
        
        bloom.clear();
        
        // After clear, should not contain anything
        // (technically could still false positive, but very unlikely for single item)
        assert_eq!(bloom.count(), 0);
    }

    #[test]
    fn test_optimal_params() {
        let (bits, hashes) = optimal_params(1_000_000, 0.01);
        
        // For 1M elements at 1% FPR:
        // m ≈ 9.6M bits, k ≈ 7 hashes
        assert!(bits > 9_000_000 && bits < 10_000_000);
        assert!(hashes >= 6 && hashes <= 8);
    }

    #[test]
    fn test_memory_efficiency() {
        let bloom = BloomFilter::new(1_000_000, 0.01);
        
        // Should use roughly 1.2 MB (9.6M bits ≈ 1.2 MB)
        let memory_mb = bloom.memory_usage() as f64 / (1024.0 * 1024.0);
        assert!(memory_mb < 2.0, "Memory usage {} MB exceeds expected", memory_mb);
    }

    #[test]
    fn test_estimated_fpr() {
        let mut bloom = BloomFilter::new(1000, 0.01);
        
        assert_eq!(bloom.estimated_false_positive_rate(), 0.0);
        
        for i in 0..1000 {
            bloom.insert(&i);
        }
        
        let estimated = bloom.estimated_false_positive_rate();
        assert!(estimated > 0.005 && estimated < 0.05);
    }

    #[test]
    fn test_with_params() {
        // Manual parameter specification
        let bloom = BloomFilter::with_params(1000, 5);
        
        assert_eq!(bloom.size_bits(), 1000);
        assert_eq!(bloom.num_hashes(), 5);
    }

    #[test]
    #[should_panic]
    fn test_invalid_expected_items() {
        BloomFilter::new(0, 0.01);
    }

    #[test]
    #[should_panic]
    fn test_invalid_fpr_zero() {
        BloomFilter::new(100, 0.0);
    }

    #[test]
    #[should_panic]
    fn test_invalid_fpr_one() {
        BloomFilter::new(100, 1.0);
    }
}

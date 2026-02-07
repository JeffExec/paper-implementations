//! # Count-Min Sketch
//!
//! A probabilistic data structure for frequency estimation in data streams.
//!
//! Based on Cormode & Muthukrishnan's 2005 paper:
//! "An Improved Data Stream Summary: The Count-Min Sketch and its Applications"
//!
//! ## Properties
//! - Space efficient: O(1/ε * log(1/δ))
//! - Never underestimates frequency
//! - Estimate ≤ true_count + εN with probability ≥ 1-δ

use std::hash::Hash;
use xxhash_rust::xxh3::xxh3_64_with_seed;

/// A Count-Min Sketch for approximate frequency counting.
///
/// # Example
/// ```
/// use count_min_sketch::CountMinSketch;
///
/// let mut cms = CountMinSketch::new(0.01, 0.01);
/// cms.add("hello");
/// cms.add("hello");
/// cms.add("world");
///
/// assert!(cms.estimate("hello") >= 2);
/// assert!(cms.estimate("world") >= 1);
/// ```
pub struct CountMinSketch {
    /// 2D array of counters [depth][width]
    counters: Vec<Vec<u32>>,
    /// Width of each row (number of columns)
    width: usize,
    /// Depth (number of hash functions/rows)
    depth: usize,
    /// Total count of all additions
    total_count: u64,
    /// Whether to use conservative update
    conservative_update: bool,
}

impl CountMinSketch {
    /// Creates a new Count-Min Sketch with the given error bounds.
    ///
    /// # Arguments
    /// * `epsilon` - Maximum error as a fraction of total count (e.g., 0.01 for 1%)
    /// * `delta` - Probability of exceeding the error bound (e.g., 0.01 for 99% confidence)
    ///
    /// # Panics
    /// Panics if epsilon or delta are not in (0, 1).
    pub fn new(epsilon: f64, delta: f64) -> Self {
        assert!(
            epsilon > 0.0 && epsilon < 1.0,
            "epsilon must be in (0, 1)"
        );
        assert!(delta > 0.0 && delta < 1.0, "delta must be in (0, 1)");

        // Optimal width: w = ceil(e/epsilon) where e = 2.718...
        let width = (std::f64::consts::E / epsilon).ceil() as usize;

        // Optimal depth: d = ceil(ln(1/delta))
        let depth = (1.0 / delta).ln().ceil() as usize;

        Self::with_dimensions(width, depth)
    }

    /// Creates a Count-Min Sketch with explicit dimensions.
    ///
    /// Use this when you need precise control over memory usage.
    pub fn with_dimensions(width: usize, depth: usize) -> Self {
        assert!(width > 0, "width must be positive");
        assert!(depth > 0, "depth must be positive");

        CountMinSketch {
            counters: vec![vec![0u32; width]; depth],
            width,
            depth,
            total_count: 0,
            conservative_update: false,
        }
    }

    /// Enables conservative update mode.
    ///
    /// Conservative update only increments counters to the current minimum,
    /// which reduces overestimation at the cost of slightly slower updates.
    pub fn with_conservative_update(mut self) -> Self {
        self.conservative_update = true;
        self
    }

    /// Adds an item to the sketch (increment count by 1).
    pub fn add<T: Hash + ?Sized>(&mut self, item: &T) {
        self.add_count(item, 1);
    }

    /// Adds an item with a specific count.
    pub fn add_count<T: Hash + ?Sized>(&mut self, item: &T, count: u32) {
        if self.conservative_update {
            self.add_conservative(item, count);
        } else {
            self.add_standard(item, count);
        }
        self.total_count += count as u64;
    }

    /// Standard update: increment all hash positions
    fn add_standard<T: Hash + ?Sized>(&mut self, item: &T, count: u32) {
        let hash = self.hash_item(item);

        for row in 0..self.depth {
            let col = self.get_index(hash, row);
            self.counters[row][col] = self.counters[row][col].saturating_add(count);
        }
    }

    /// Conservative update: only increment to the current minimum
    fn add_conservative<T: Hash + ?Sized>(&mut self, item: &T, count: u32) {
        let hash = self.hash_item(item);

        // First, find the current minimum
        let current_min = self.estimate_with_hash(hash);

        // Then, only increment counters that are at the minimum
        let target = current_min.saturating_add(count);

        for row in 0..self.depth {
            let col = self.get_index(hash, row);
            if self.counters[row][col] < target {
                self.counters[row][col] = target;
            }
        }
    }

    /// Estimates the frequency of an item.
    ///
    /// The estimate is guaranteed to be >= true count.
    /// With high probability, estimate <= true_count + epsilon * total_count.
    pub fn estimate<T: Hash + ?Sized>(&self, item: &T) -> u32 {
        let hash = self.hash_item(item);
        self.estimate_with_hash(hash)
    }

    fn estimate_with_hash(&self, hash: u64) -> u32 {
        let mut min_count = u32::MAX;

        for row in 0..self.depth {
            let col = self.get_index(hash, row);
            min_count = min_count.min(self.counters[row][col]);
        }

        min_count
    }

    /// Returns the total count of all additions.
    pub fn total_count(&self) -> u64 {
        self.total_count
    }

    /// Returns the width (number of columns) of the sketch.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Returns the depth (number of rows/hash functions) of the sketch.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Returns the memory usage in bytes.
    pub fn memory_usage(&self) -> usize {
        self.width * self.depth * std::mem::size_of::<u32>()
            + std::mem::size_of::<Self>()
    }

    /// Merges another sketch into this one.
    ///
    /// Both sketches must have the same dimensions.
    pub fn merge(&mut self, other: &CountMinSketch) {
        assert_eq!(self.width, other.width, "width mismatch");
        assert_eq!(self.depth, other.depth, "depth mismatch");

        for row in 0..self.depth {
            for col in 0..self.width {
                self.counters[row][col] =
                    self.counters[row][col].saturating_add(other.counters[row][col]);
            }
        }
        self.total_count += other.total_count;
    }

    /// Clears all counters, resetting the sketch.
    pub fn clear(&mut self) {
        for row in &mut self.counters {
            row.fill(0);
        }
        self.total_count = 0;
    }

    /// Computes the inner product (dot product) with another sketch.
    ///
    /// This estimates the join size: sum of f(x) * g(x) for all x.
    pub fn inner_product(&self, other: &CountMinSketch) -> u64 {
        assert_eq!(self.width, other.width, "width mismatch");
        assert_eq!(self.depth, other.depth, "depth mismatch");

        let mut min_product = u64::MAX;

        for row in 0..self.depth {
            let product: u64 = self.counters[row]
                .iter()
                .zip(&other.counters[row])
                .map(|(&a, &b)| a as u64 * b as u64)
                .sum();

            min_product = min_product.min(product);
        }

        min_product
    }

    /// Hashes an item using the standard hasher.
    fn hash_item<T: Hash + ?Sized>(&self, item: &T) -> u64 {
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        item.hash(&mut hasher);
        let key = hasher.finish().to_le_bytes();
        xxh3_64_with_seed(&key, 0)
    }

    /// Gets the column index for a given hash and row.
    #[inline]
    fn get_index(&self, hash: u64, row: usize) -> usize {
        // Use different seeds per row for independent hash functions
        let row_hash = hash.wrapping_add((row as u64).wrapping_mul(0x9E3779B97F4A7C15));
        (row_hash as usize) % self.width
    }
}

/// Finds heavy hitters (frequent items) using a Count-Min Sketch.
///
/// Returns items that appear more than `threshold` fraction of the total.
pub struct HeavyHitters<T> {
    sketch: CountMinSketch,
    candidates: std::collections::HashMap<T, u32>,
    threshold: f64,
}

impl<T: Hash + Eq + Clone> HeavyHitters<T> {
    /// Creates a new heavy hitters tracker.
    ///
    /// # Arguments
    /// * `threshold` - Minimum fraction of total count (e.g., 0.01 for 1%)
    /// * `epsilon` - Error bound for the sketch
    pub fn new(threshold: f64, epsilon: f64) -> Self {
        assert!(threshold > 0.0 && threshold < 1.0);
        assert!(epsilon > 0.0 && epsilon < threshold);

        HeavyHitters {
            sketch: CountMinSketch::new(epsilon, 0.01),
            candidates: std::collections::HashMap::new(),
            threshold,
        }
    }

    /// Adds an item to the tracker.
    pub fn add(&mut self, item: T) {
        self.sketch.add(&item);

        // Track as candidate if potentially heavy
        let count = self.sketch.estimate(&item);
        let min_count = (self.threshold * self.sketch.total_count() as f64) as u32;

        if count >= min_count {
            self.candidates.insert(item, count);
        }
    }

    /// Returns items that are likely heavy hitters.
    pub fn get_heavy_hitters(&self) -> Vec<(&T, u32)> {
        let min_count = (self.threshold * self.sketch.total_count() as f64) as u32;

        self.candidates
            .iter()
            .filter_map(|(item, _)| {
                let count = self.sketch.estimate(item);
                if count >= min_count {
                    Some((item, count))
                } else {
                    None
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_operations() {
        let mut cms = CountMinSketch::new(0.01, 0.01);

        cms.add("apple");
        cms.add("banana");
        cms.add("apple");
        cms.add("apple");

        // Should never underestimate
        assert!(cms.estimate("apple") >= 3);
        assert!(cms.estimate("banana") >= 1);
        assert!(cms.estimate("cherry") >= 0);

        assert_eq!(cms.total_count(), 4);
    }

    #[test]
    fn test_add_count() {
        let mut cms = CountMinSketch::new(0.01, 0.01);

        cms.add_count("item", 100);
        assert!(cms.estimate("item") >= 100);
        assert_eq!(cms.total_count(), 100);
    }

    #[test]
    fn test_no_underestimate() {
        let mut cms = CountMinSketch::new(0.001, 0.001);

        // Add many items
        for i in 0..10000 {
            cms.add(&i);
        }

        // Check all items are not underestimated
        for i in 0..10000 {
            let estimate = cms.estimate(&i);
            assert!(
                estimate >= 1,
                "Item {} was underestimated: {}",
                i,
                estimate
            );
        }
    }

    #[test]
    fn test_error_bound() {
        let epsilon = 0.01;
        let delta = 0.01;
        let mut cms = CountMinSketch::new(epsilon, delta);

        let n = 100_000;

        // Add items with known frequencies
        for i in 0..n {
            cms.add(&(i % 1000)); // 1000 unique items, each appearing 100 times
        }

        // Check error bounds (most should be within epsilon * n of true count)
        let mut violations = 0;
        let true_count = 100u32;

        for i in 0..1000 {
            let estimate = cms.estimate(&i);
            let error = estimate.saturating_sub(true_count);
            let max_error = (epsilon * n as f64) as u32;

            if error > max_error {
                violations += 1;
            }
        }

        // Violations should be rare (< delta * 1000)
        let max_violations = (delta * 1000.0) as i32 + 10; // Some margin
        assert!(
            violations < max_violations,
            "Too many violations: {} (max {})",
            violations,
            max_violations
        );
    }

    #[test]
    fn test_merge() {
        let mut cms1 = CountMinSketch::with_dimensions(100, 5);
        let mut cms2 = CountMinSketch::with_dimensions(100, 5);

        cms1.add("apple");
        cms1.add("apple");
        cms2.add("apple");
        cms2.add("banana");

        cms1.merge(&cms2);

        assert!(cms1.estimate("apple") >= 3);
        assert!(cms1.estimate("banana") >= 1);
        assert_eq!(cms1.total_count(), 4);
    }

    #[test]
    fn test_conservative_update() {
        let mut standard = CountMinSketch::new(0.01, 0.01);
        let mut conservative = CountMinSketch::new(0.01, 0.01).with_conservative_update();

        // Add the same items to both
        for i in 0..10000 {
            standard.add(&i);
            conservative.add(&i);
        }

        // Conservative update should have lower or equal overestimation
        let mut standard_total_error = 0u64;
        let mut conservative_total_error = 0u64;

        for i in 0..10000 {
            standard_total_error += (standard.estimate(&i) - 1) as u64;
            conservative_total_error += (conservative.estimate(&i) - 1) as u64;
        }

        assert!(
            conservative_total_error <= standard_total_error,
            "Conservative {} should be <= standard {}",
            conservative_total_error,
            standard_total_error
        );
    }

    #[test]
    fn test_clear() {
        let mut cms = CountMinSketch::new(0.01, 0.01);

        cms.add("test");
        cms.add("test");

        cms.clear();

        assert_eq!(cms.total_count(), 0);
        // Note: estimate might still be > 0 due to array not being checked
    }

    #[test]
    fn test_dimensions() {
        let cms = CountMinSketch::new(0.01, 0.01);

        // For epsilon=0.01, width should be ~272 (e/0.01)
        assert!(cms.width() > 200 && cms.width() < 400);

        // For delta=0.01, depth should be ~5 (ln(100))
        assert!(cms.depth() >= 4 && cms.depth() <= 6);
    }

    #[test]
    fn test_inner_product() {
        let mut cms1 = CountMinSketch::with_dimensions(100, 5);
        let mut cms2 = CountMinSketch::with_dimensions(100, 5);

        // Add same items to both
        for i in 0..10 {
            cms1.add(&i);
            cms2.add(&i);
        }

        // Inner product should be approximately 10 (1*1 for each item)
        let product = cms1.inner_product(&cms2);
        assert!(product >= 10);
    }

    #[test]
    fn test_memory_usage() {
        let cms = CountMinSketch::new(0.01, 0.01);
        let memory = cms.memory_usage();

        // Should be reasonable (< 100KB for these parameters)
        assert!(memory < 100 * 1024);
    }

    #[test]
    fn test_different_types() {
        let mut cms = CountMinSketch::new(0.01, 0.01);

        cms.add(&42i32);
        cms.add(&42i64);
        cms.add("string");
        cms.add(&vec![1, 2, 3]);

        assert!(cms.estimate(&42i32) >= 1);
        assert!(cms.estimate(&42i64) >= 1);
        assert!(cms.estimate("string") >= 1);
        assert!(cms.estimate(&vec![1, 2, 3]) >= 1);
    }

    #[test]
    fn test_heavy_hitters() {
        let mut hh = HeavyHitters::new(0.05, 0.01);

        // Add items with different frequencies
        for _ in 0..1000 {
            hh.add("common");
        }
        for _ in 0..100 {
            hh.add("medium");
        }
        for _ in 0..10 {
            hh.add("rare");
        }

        let heavy = hh.get_heavy_hitters();

        // "common" should definitely be a heavy hitter (>5% of 1110)
        let common_found = heavy.iter().any(|(item, _)| **item == "common");
        assert!(common_found, "Should find 'common' as heavy hitter");
    }

    #[test]
    #[should_panic]
    fn test_invalid_epsilon() {
        CountMinSketch::new(0.0, 0.01);
    }

    #[test]
    #[should_panic]
    fn test_invalid_delta() {
        CountMinSketch::new(0.01, 1.0);
    }

    #[test]
    #[should_panic]
    fn test_merge_dimension_mismatch() {
        let mut cms1 = CountMinSketch::with_dimensions(100, 5);
        let cms2 = CountMinSketch::with_dimensions(200, 5);
        cms1.merge(&cms2);
    }
}

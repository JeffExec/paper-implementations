# Bloom Filter

Implementation of the probabilistic data structure described in Burton H. Bloom's 1970 paper:
**"Space/Time Trade-offs in Hash Coding with Allowable Errors"**

## What is a Bloom Filter?

A Bloom filter is a space-efficient probabilistic data structure for testing set membership. It can tell you:
- **Definitely not in set** (100% accurate)
- **Probably in set** (may have false positives)

It **never** has false negatives - if an element was added, it will always be found.

## How It Works

1. **Bit Array**: A fixed-size array of bits, all initially 0
2. **Hash Functions**: k independent hash functions, each mapping to a bit position
3. **Insert**: Hash the element k times, set those k bits to 1
4. **Query**: Hash the element k times, return true only if ALL k bits are 1

## Optimal Parameters

Given:
- `n` = expected number of elements
- `p` = desired false positive probability

Optimal values:
- **Bit array size**: `m = -n * ln(p) / (ln(2)^2)`
- **Number of hash functions**: `k = (m/n) * ln(2)`

For example:
- 1 million elements, 1% false positive rate → ~9.6 MB, 7 hash functions
- 1 million elements, 0.1% false positive rate → ~14.4 MB, 10 hash functions

## Implementation Choices

### Hash Function Strategy
We use the Kirsch-Mitzenmacher optimization: instead of k independent hash functions,
we compute two base hashes (h1, h2) and derive k hashes as:
```
gi(x) = h1(x) + i * h2(x) mod m
```
This provides the same theoretical guarantees with better performance.

### xxHash3
We use xxHash3 for hashing - it's extremely fast and has excellent distribution properties.

## Complexity

| Operation | Time | Space |
|-----------|------|-------|
| Insert    | O(k) | O(1)  |
| Query     | O(k) | O(1)  |
| Space     | -    | O(m)  |

Where k is the number of hash functions (typically 3-10).

## Usage

```rust
use bloom_filter::BloomFilter;

// Create with expected size and false positive rate
let mut bloom = BloomFilter::new(10_000, 0.01);

bloom.insert("hello");
bloom.insert("world");

assert!(bloom.contains("hello"));  // true
assert!(bloom.contains("world"));  // true
assert!(!bloom.contains("foo"));   // probably false (might be true)
```

## Benchmarks

Run `cargo bench` to see performance comparisons against HashSet.

The Bloom filter trades accuracy for:
- **Memory efficiency**: ~10 bits per element vs ~40+ bytes for HashSet
- **Speed**: Faster lookups due to cache-friendly bit operations
- **No storage of actual elements**: Privacy-preserving

## References

- Bloom, B. H. (1970). "Space/Time Trade-offs in Hash Coding with Allowable Errors"
- Kirsch, A. & Mitzenmacher, M. (2006). "Less Hashing, Same Performance"

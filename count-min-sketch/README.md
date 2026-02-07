# Count-Min Sketch

Implementation of the probabilistic data structure described in Cormode & Muthukrishnan's 2005 paper:
**"An Improved Data Stream Summary: The Count-Min Sketch and its Applications"**

## What is a Count-Min Sketch?

A Count-Min Sketch (CMS) is a probabilistic data structure for frequency estimation in data streams. Given a stream of elements, it can approximately answer:
- How many times has element X appeared?

## Properties

- **Space efficient**: Uses O(ε⁻¹ log(δ⁻¹)) space regardless of stream size
- **One-sided error**: Never underestimates, only overestimates
- **Error bound**: Estimate ≤ true_count + εN with probability ≥ 1-δ
  - ε = error factor
  - δ = failure probability
  - N = total count of all elements

## How It Works

The CMS uses a 2D array of counters with `d` rows and `w` columns:
- Each row has its own hash function
- To increment: hash the item to get column index for each row, increment those counters
- To query: hash the item, take the **minimum** of all row values

```
Hash1 → [ 0 | 3 | 0 | 1 | 0 | 2 | 0 | 0 ]
Hash2 → [ 1 | 0 | 0 | 5 | 0 | 0 | 1 | 0 ]
Hash3 → [ 0 | 2 | 0 | 0 | 3 | 0 | 0 | 1 ]
Hash4 → [ 0 | 0 | 1 | 2 | 0 | 0 | 0 | 3 ]

Query("item") → min(3, 5, 2, 2) = 2
```

## Why Take the Minimum?

- Hash collisions only **increase** counter values
- The true count is never overwritten, only added to
- Taking minimum reduces the impact of collisions

## Optimal Parameters

Given error requirements:
- `ε` = maximum error as fraction of total count
- `δ` = probability of exceeding error bound

Optimal dimensions:
- **Width (w)**: `⌈e/ε⌉` where e ≈ 2.718
- **Depth (d)**: `⌈ln(1/δ)⌉`

Example (ε=0.01, δ=0.01):
- w = 272 columns
- d = 5 rows
- Total: 1360 counters (~5KB for u32 counters)

## Complexity

| Operation | Time | Space |
|-----------|------|-------|
| Add       | O(d) | O(1)  |
| Query     | O(d) | O(1)  |
| Merge     | O(w*d) | O(1) |
| Total     | -    | O(w*d) |

Where d = depth (number of hash functions), typically 4-10.

## Implementation Details

### Hash Functions
We use xxHash3 with different seeds for each row, following the Kirsch-Mitzenmacher optimization.

### Counter Type
Using u32 counters (4 bytes each). For very high-frequency streams, u64 can be used.

### Conservative Update
We implement optional "conservative update" which only increments counters to the current minimum. This reduces overestimation.

## Usage

```rust
use count_min_sketch::CountMinSketch;

// Create with error bounds
let mut cms = CountMinSketch::new(0.01, 0.01); // 1% error, 99% confidence

// Process stream
cms.add("apple");
cms.add("banana");
cms.add("apple");
cms.add("apple");

// Query frequencies
assert!(cms.estimate("apple") >= 3);  // May overestimate
assert!(cms.estimate("banana") >= 1);
assert!(cms.estimate("cherry") >= 0);  // Never seen, but might overestimate
```

## Real-World Applications

- **Network traffic analysis**: Counting packet frequencies
- **Database query optimization**: Estimating join sizes
- **Click stream analysis**: Finding popular pages
- **Natural language processing**: Word frequency counting
- **Anomaly detection**: Finding heavy hitters

## Comparison to HashMap

| Aspect | Count-Min Sketch | HashMap |
|--------|------------------|---------|
| Space | O(1/ε * log(1/δ)) | O(n) |
| Exact counts | No | Yes |
| Deletions | With Count-Min-Log | Yes |
| Merge | O(w*d) | O(n) |
| Streaming | Excellent | Poor |

For 1 million distinct elements:
- HashMap: ~48MB
- CMS (1% error): ~5KB

## Variants

- **Count-Min-Log**: Logarithmic counters for very high counts
- **Count-Min-Cu**: Conservative update for better accuracy
- **Heavy Hitters**: Finding top-k frequent elements

## References

- Cormode, G. & Muthukrishnan, S. (2005). "An Improved Data Stream Summary"
- Cormode, G. & Hadjieleftheriou, M. (2008). "Finding Frequent Items in Data Streams"

# Skip List

Implementation of the probabilistic data structure described in William Pugh's 1990 paper:
**"Skip Lists: A Probabilistic Alternative to Balanced Trees"**

## What is a Skip List?

A skip list is a probabilistic data structure that allows O(log n) search, insertion, and deletion operations. It provides the same asymptotic complexity as balanced trees (AVL, Red-Black) but with a simpler implementation.

## How It Works

A skip list is built from multiple levels of linked lists:
- **Level 0**: Contains all elements in sorted order
- **Level 1, 2, ...**: Contains a random subset of elements from the level below
- Each higher level acts as an "express lane" for faster searching

```
Level 3: HEAD ---------------------------------> 50 -> NIL
Level 2: HEAD --------> 20 -------------------> 50 -> NIL
Level 1: HEAD -> 10 --> 20 --------> 40 ------> 50 -> NIL
Level 0: HEAD -> 10 --> 20 -> 30 -> 40 -> 45 -> 50 -> NIL
```

### Search Algorithm
1. Start at the highest level
2. Move forward while the next element is less than target
3. Drop down one level
4. Repeat until found or reached level 0

### Insertion
1. Search to find insertion position, recording "update" pointers
2. Randomly determine the level for the new node (coin flips)
3. Insert the node at all levels up to its chosen level

### Level Selection
For each new node, repeatedly "flip a coin":
- With probability p (typically 0.5 or 0.25), go up one level
- Stop when flip fails or max level reached

## Complexity Analysis

| Operation | Average | Worst Case |
|-----------|---------|------------|
| Search    | O(log n) | O(n)      |
| Insert    | O(log n) | O(n)      |
| Delete    | O(log n) | O(n)      |
| Space     | O(n)     | O(n log n)|

The worst case is extremely unlikely (requires adversarial random choices).

## Comparison to Balanced BST

| Aspect | Skip List | Red-Black Tree |
|--------|-----------|----------------|
| Implementation | Simple | Complex |
| Rebalancing | None needed | Required |
| Concurrency | Easier to lock-free | Harder |
| Cache locality | Good (forward links) | Poor (random) |
| Ordered iteration | O(n) | O(n) |
| Range queries | Excellent | Good |

## Implementation Choices

### Probability (p = 0.5)
We use p = 0.5 for level generation, meaning each level has half the nodes of the level below. This provides optimal expected search time.

### Max Level
We cap at 32 levels, which is sufficient for 2^32 elements. The formula is:
`max_level = log_{1/p}(n)`

### Index-Based Access
Unlike many implementations, we maintain a length count for O(1) `len()` operations.

## Usage

```rust
use skip_list::SkipList;

let mut list = SkipList::new();

// Insert elements
list.insert(5);
list.insert(3);
list.insert(8);

// Search
assert!(list.contains(&5));
assert!(!list.contains(&10));

// Remove
list.remove(&3);

// Iterate (in sorted order)
for val in list.iter() {
    println!("{}", val);
}
```

## Real-World Usage

- **Redis**: Uses skip lists for sorted sets (ZSET)
- **LevelDB/RocksDB**: MemTable implementation
- **MemSQL**: In-memory indexes

## References

- Pugh, W. (1990). "Skip Lists: A Probabilistic Alternative to Balanced Trees"
- Redis source code: `t_zset.c`

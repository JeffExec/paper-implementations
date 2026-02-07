# LSM Tree (Log-Structured Merge Tree)

Implementation based on the design from LevelDB and RocksDB, originally described in O'Neil et al.'s 1996 paper:
**"The Log-Structured Merge-Tree (LSM-Tree)"**

## What is an LSM Tree?

An LSM tree is a data structure optimized for write-heavy workloads. Instead of updating data in place (like B-trees), it batches writes in memory and periodically flushes them to disk as sorted files.

## Key Components

### 1. Memtable
- In-memory sorted data structure (we use a skip list)
- Handles all writes first
- When full, becomes immutable and is flushed to disk

### 2. Write-Ahead Log (WAL)
- Durability for in-memory data
- Replayed on crash recovery

### 3. SSTable (Sorted String Table)
- Immutable on-disk file with sorted key-value pairs
- Contains: data blocks, index block, bloom filter, footer

### 4. Levels
- L0: Direct flushes from memtable (may overlap)
- L1+: Non-overlapping, sorted runs
- Each level is ~10x larger than the previous

### 5. Compaction
- Merges SSTables to reduce read amplification
- Moves data from higher to lower levels
- Removes deleted/overwritten keys

## Write Path

```
PUT(key, value)
    │
    ▼
┌─────────┐
│   WAL   │ ← Append for durability
└────┬────┘
     │
     ▼
┌──────────┐
│ Memtable │ ← Insert into sorted structure
└────┬─────┘
     │ (when full)
     ▼
┌──────────┐
│ SSTable  │ ← Flush to disk
│   (L0)   │
└────┬─────┘
     │ (compaction)
     ▼
┌──────────┐
│  L1, L2  │ ← Merge into lower levels
│   ...    │
└──────────┘
```

## Read Path

```
GET(key)
    │
    ├─1─► Memtable (memory)
    │
    ├─2─► Immutable Memtable (memory)
    │
    ├─3─► L0 SSTables (check bloom filter first)
    │
    ├─4─► L1 SSTables (binary search, bloom filter)
    │
    └─5─► L2+ SSTables ...
```

## Bloom Filters

Each SSTable has a bloom filter for its keys:
- Quickly reject keys that don't exist
- Avoids unnecessary disk reads
- ~10 bits per key, <1% false positive rate

## Complexity

| Operation | Time |
|-----------|------|
| Write (amortized) | O(1) |
| Read (worst case) | O(levels × log n) |
| Range scan | O(log n + k) |

Write amplification: O(levels × level_ratio)
Space amplification: ~10-20%

## Implementation Details

### Memtable
We use a skip list for O(log n) ordered operations. When the memtable reaches the size threshold, it becomes immutable and a new one is created.

### SSTable Format
```
┌────────────────┐
│  Data Block 1  │
├────────────────┤
│  Data Block 2  │
├────────────────┤
│      ...       │
├────────────────┤
│  Index Block   │
├────────────────┤
│  Bloom Filter  │
├────────────────┤
│     Footer     │
└────────────────┘
```

### Compaction Strategy
We implement leveled compaction (like LevelDB):
- L0 → L1: Merge all overlapping L1 files
- Ln → Ln+1: Pick one file, merge with overlapping files in next level

## Usage

```rust
use lsm_tree::LsmTree;

let mut tree = LsmTree::open("./mydb")?;

// Write
tree.put(b"name", b"Alice")?;
tree.put(b"age", b"30")?;

// Read
let value = tree.get(b"name")?;
assert_eq!(value, Some(b"Alice".to_vec()));

// Delete
tree.delete(b"age")?;

// Range scan
for (key, value) in tree.range(b"a"..b"z") {
    println!("{:?} = {:?}", key, value);
}
```

## Configuration

| Parameter | Default | Description |
|-----------|---------|-------------|
| memtable_size | 4 MB | Flush threshold |
| level0_files | 4 | Trigger L0→L1 compaction |
| level_ratio | 10 | Size ratio between levels |
| block_size | 4 KB | SSTable block size |

## Real-World Usage

- **LevelDB**: Google's key-value store
- **RocksDB**: Facebook's fork, widely used
- **Cassandra**: Distributed database
- **HBase**: Hadoop database
- **InfluxDB**: Time-series database

## Trade-offs

### Pros
- Very fast writes (sequential I/O)
- Space efficient (dead data removed via compaction)
- Good for SSDs (no random writes)

### Cons
- Write amplification during compaction
- Read amplification (multiple levels to check)
- Background compaction can cause latency spikes

## References

- O'Neil, P., et al. (1996). "The Log-Structured Merge-Tree (LSM-Tree)"
- LevelDB documentation and source code
- RocksDB documentation and source code

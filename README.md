# Paper Implementations

Rust implementations of foundational computer science data structures and algorithms from seminal papers.

## Data Structures

| Structure | Paper/Reference | Status |
|-----------|-----------------|--------|
| [Bloom Filter](./bloom-filter/) | Bloom (1970) "Space/Time Trade-offs in Hash Coding with Allowable Errors" | ✅ |
| [Skip List](./skip-list/) | Pugh (1990) "Skip Lists: A Probabilistic Alternative to Balanced Trees" | ✅ |
| [Consistent Hashing](./consistent-hashing/) | Karger et al. (1997) "Consistent Hashing and Random Trees" | ✅ |
| [Count-Min Sketch](./count-min-sketch/) | Cormode & Muthukrishnan (2005) "An Improved Data Stream Summary" | ✅ |
| [LSM Tree](./lsm-tree/) | O'Neil et al. (1996) "The Log-Structured Merge-Tree" | ✅ |

## Building

```bash
cargo build --release
```

## Testing

```bash
cargo test
```

## Benchmarks

```bash
cargo bench
```

## Structure

Each implementation includes:
- Clean, commented source code
- Comprehensive unit tests
- README explaining the paper and implementation choices
- Benchmarks comparing against naive alternatives

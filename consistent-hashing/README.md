# Consistent Hashing

Implementation based on Karger et al.'s 1997 paper:
**"Consistent Hashing and Random Trees: Distributed Caching Protocols for Relieving Hot Spots on the World Wide Web"**

## What is Consistent Hashing?

Consistent hashing is a distributed hashing scheme that minimizes key remapping when the number of servers changes. Unlike simple modular hashing (`hash(key) % n`), only K/n keys need to be remapped when adding/removing a server (where K is total keys, n is servers).

## The Problem

Traditional hashing:
```
server = hash(key) % num_servers
```

When `num_servers` changes (server added/removed), **almost all keys** need to be remapped. This causes:
- Cache storms
- Database overload
- Temporary unavailability

## The Solution: The Hash Ring

1. **Hash Ring**: Imagine a circle from 0 to 2^64-1
2. **Server Positions**: Hash each server name to get its position on the ring
3. **Key Assignment**: Hash each key and walk clockwise to find the first server

```
                    0
                    |
          Server A--+--Server B
              /           \
             /             \
    Key X -->               Server C
             \             /
              \           /
                +---------+
                    |
                  2^64
```

**Key X** is assigned to Server B (first server clockwise from its position).

## Virtual Nodes

Problem: With few servers, load distribution can be uneven.

Solution: Each physical server has many "virtual nodes" spread across the ring:
- `ServerA-1`, `ServerA-2`, ..., `ServerA-150`
- Each virtual node maps to the same physical server

Benefits:
- More uniform distribution
- Smoother rebalancing when servers are added/removed
- Handles heterogeneous server capacity (more vnodes = more capacity)

## Complexity

| Operation | Time |
|-----------|------|
| Lookup key | O(log n) |
| Add server | O(v log n) |
| Remove server | O(v log n) |

Where n = number of virtual nodes total, v = virtual nodes per server.

## Implementation Details

### Hash Function
We use xxHash3 for consistent, fast hashing with excellent distribution.

### Binary Search
Virtual nodes are stored in a sorted vector. Key lookup uses binary search.

### Virtual Node Count
Default is 150 virtual nodes per server (same as Cassandra). This provides good balance between memory usage and load distribution.

## Usage

```rust
use consistent_hashing::HashRing;

let mut ring = HashRing::new();

// Add servers
ring.add_node("server1");
ring.add_node("server2");
ring.add_node("server3");

// Get server for a key
let server = ring.get_node("user:12345");
println!("Key maps to: {:?}", server); // Some("server1")

// Remove a server - only 1/3 of keys are remapped
ring.remove_node("server2");
```

## Real-World Usage

- **Amazon Dynamo**: Key-value store
- **Apache Cassandra**: Distributed database
- **Memcached**: Distributed caching (ketama algorithm)
- **Riak**: Distributed database
- **CDNs**: Content distribution

## Analysis

With 100 virtual nodes per server and 3 servers:
- Expected keys per server: 33.3%
- Standard deviation: ~5%

With simple modular hashing and adding a 4th server:
- 75% of keys would be remapped

With consistent hashing and adding a 4th server:
- Only 25% of keys are remapped (1/4 = expected for new server)

## References

- Karger, D., et al. (1997). "Consistent Hashing and Random Trees"
- DeCandia, G., et al. (2007). "Dynamo: Amazon's Highly Available Key-value Store"

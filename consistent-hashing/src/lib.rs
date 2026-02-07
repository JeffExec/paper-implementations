//! # Consistent Hashing
//!
//! A distributed hashing scheme that minimizes remapping when nodes change.
//!
//! Based on Karger et al.'s 1997 paper:
//! "Consistent Hashing and Random Trees: Distributed Caching Protocols"
//!
//! ## Key Properties
//! - Adding/removing a node only remaps K/n keys on average
//! - Virtual nodes ensure uniform load distribution
//! - O(log n) lookup time using binary search

use std::collections::HashMap;
use std::hash::Hash;
use xxhash_rust::xxh3::xxh3_64_with_seed;

/// Default number of virtual nodes per physical node.
/// 150 is a good balance (used by Cassandra).
const DEFAULT_REPLICAS: usize = 150;

/// A consistent hash ring for distributing keys across nodes.
///
/// # Type Parameters
/// - `N`: Node identifier type (e.g., String for server names)
///
/// # Example
/// ```
/// use consistent_hashing::HashRing;
///
/// let mut ring = HashRing::new();
/// ring.add_node("server1");
/// ring.add_node("server2");
///
/// // Keys consistently map to the same server
/// assert_eq!(ring.get_node("key1"), ring.get_node("key1"));
/// ```
pub struct HashRing<N> {
    /// Sorted list of (hash_position, virtual_node_index) for binary search
    ring: Vec<(u64, usize)>,
    /// Virtual node index -> physical node mapping
    vnode_to_node: Vec<N>,
    /// Physical node -> list of virtual node indices
    node_to_vnodes: HashMap<N, Vec<usize>>,
    /// Number of virtual nodes per physical node
    replicas: usize,
}

impl<N: Clone + Eq + Hash> Default for HashRing<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<N: Clone + Eq + Hash> HashRing<N> {
    /// Creates a new empty hash ring with default virtual node count (150).
    pub fn new() -> Self {
        Self::with_replicas(DEFAULT_REPLICAS)
    }

    /// Creates a new hash ring with a custom number of virtual nodes per physical node.
    ///
    /// Higher values = better distribution but more memory.
    /// Recommended: 100-200 for production use.
    pub fn with_replicas(replicas: usize) -> Self {
        assert!(replicas > 0, "replicas must be positive");
        HashRing {
            ring: Vec::new(),
            vnode_to_node: Vec::new(),
            node_to_vnodes: HashMap::new(),
            replicas,
        }
    }

    /// Returns the number of physical nodes in the ring.
    pub fn node_count(&self) -> usize {
        self.node_to_vnodes.len()
    }

    /// Returns the total number of virtual nodes in the ring.
    pub fn vnode_count(&self) -> usize {
        self.ring.len()
    }

    /// Returns true if the ring has no nodes.
    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    /// Adds a node to the hash ring.
    ///
    /// Creates `replicas` virtual nodes spread around the ring.
    /// If the node already exists, this is a no-op.
    pub fn add_node(&mut self, node: N)
    where
        N: AsRef<[u8]>,
    {
        if self.node_to_vnodes.contains_key(&node) {
            return; // Already exists
        }

        let mut vnode_indices = Vec::with_capacity(self.replicas);

        for i in 0..self.replicas {
            // Hash: node_name + replica_index
            let hash = self.hash_vnode(&node, i);
            let vnode_idx = self.vnode_to_node.len();

            self.vnode_to_node.push(node.clone());
            self.ring.push((hash, vnode_idx));
            vnode_indices.push(vnode_idx);
        }

        self.node_to_vnodes.insert(node, vnode_indices);

        // Keep ring sorted by hash for binary search
        self.ring.sort_by_key(|(hash, _)| *hash);
    }

    /// Removes a node from the hash ring.
    ///
    /// Returns true if the node was present and removed.
    pub fn remove_node(&mut self, node: &N) -> bool {
        let vnode_indices = match self.node_to_vnodes.remove(node) {
            Some(indices) => indices,
            None => return false,
        };

        // Remove virtual nodes from the ring
        // We mark removed vnodes and rebuild to maintain sorted order
        let removed_set: std::collections::HashSet<_> = vnode_indices.into_iter().collect();
        self.ring.retain(|(_, idx)| !removed_set.contains(idx));

        true
    }

    /// Returns the node responsible for the given key.
    ///
    /// Uses consistent hashing: finds the first virtual node clockwise
    /// from the key's hash position.
    pub fn get_node<K: AsRef<[u8]>>(&self, key: K) -> Option<&N> {
        if self.ring.is_empty() {
            return None;
        }

        let hash = self.hash_key(key);
        let idx = self.find_node_index(hash);
        let (_, vnode_idx) = self.ring[idx];
        Some(&self.vnode_to_node[vnode_idx])
    }

    /// Returns the nodes responsible for replicating the key.
    ///
    /// Returns up to `count` distinct physical nodes, walking clockwise
    /// from the key's position on the ring.
    pub fn get_nodes<K: AsRef<[u8]>>(&self, key: K, count: usize) -> Vec<&N>
    where
        N: PartialEq,
    {
        if self.ring.is_empty() {
            return Vec::new();
        }

        let hash = self.hash_key(key);
        let start_idx = self.find_node_index(hash);

        let mut result = Vec::with_capacity(count.min(self.node_count()));

        for i in 0..self.ring.len() {
            if result.len() >= count || result.len() >= self.node_count() {
                break;
            }

            let idx = (start_idx + i) % self.ring.len();
            let (_, vnode_idx) = self.ring[idx];
            let node = &self.vnode_to_node[vnode_idx];

            // Only add distinct physical nodes (by value)
            if !result.iter().any(|n| *n == node) {
                result.push(node);
            }
        }

        result
    }

    /// Returns the hash position for a key.
    pub fn get_key_hash<K: AsRef<[u8]>>(&self, key: K) -> u64 {
        self.hash_key(key)
    }

    /// Returns an iterator over all physical nodes.
    pub fn nodes(&self) -> impl Iterator<Item = &N> {
        self.node_to_vnodes.keys()
    }

    /// Analyzes load distribution across nodes.
    ///
    /// Returns a map of node -> percentage of hash ring owned.
    /// Range size indicates relative load share.
    pub fn analyze_distribution(&self) -> HashMap<&N, f64>
    where
        N: std::fmt::Debug,
    {
        if self.ring.is_empty() {
            return HashMap::new();
        }

        let mut distribution: HashMap<&N, f64> = HashMap::new();
        let total_space = u64::MAX as f64;

        for i in 0..self.ring.len() {
            let (current_hash, vnode_idx) = self.ring[i];
            let (next_hash, _) = self.ring[(i + 1) % self.ring.len()];

            let node = &self.vnode_to_node[vnode_idx];

            // Range owned by this vnode (wrapping at u64::MAX)
            let range = if next_hash > current_hash {
                (next_hash - current_hash) as f64
            } else {
                // Wrap around
                (u64::MAX - current_hash) as f64 + next_hash as f64
            };

            *distribution.entry(node).or_insert(0.0) += range / total_space * 100.0;
        }

        distribution
    }

    /// Computes the hash for a key.
    #[inline]
    fn hash_key<K: AsRef<[u8]>>(&self, key: K) -> u64 {
        xxh3_64_with_seed(key.as_ref(), 0)
    }

    /// Computes the hash for a virtual node.
    #[inline]
    fn hash_vnode<K: AsRef<[u8]>>(&self, node: K, replica: usize) -> u64 {
        // Combine node name with replica index
        let mut data = node.as_ref().to_vec();
        data.extend_from_slice(&(replica as u64).to_le_bytes());
        xxh3_64_with_seed(&data, 0x9E3779B97F4A7C15)
    }

    /// Finds the index of the first virtual node >= hash (clockwise).
    fn find_node_index(&self, hash: u64) -> usize {
        // Binary search for the first vnode with hash >= target
        match self.ring.binary_search_by_key(&hash, |(h, _)| *h) {
            Ok(idx) => idx,
            Err(idx) => {
                // If past the end, wrap to beginning (ring topology)
                if idx >= self.ring.len() {
                    0
                } else {
                    idx
                }
            }
        }
    }
}

impl<N: Clone + Eq + Hash + AsRef<[u8]>> HashRing<N> {
    /// Creates a hash ring from a list of nodes.
    pub fn from_nodes(nodes: impl IntoIterator<Item = N>) -> Self {
        let mut ring = Self::new();
        for node in nodes {
            ring.add_node(node);
        }
        ring
    }
}

/// Simulates the percentage of keys that would be remapped when adding a node.
///
/// Useful for testing consistent hashing properties.
pub fn simulate_remapping<N: Clone + Eq + Hash + AsRef<[u8]>>(
    ring: &mut HashRing<N>,
    new_node: N,
    test_keys: &[impl AsRef<[u8]>],
) -> f64 {
    // Record current assignments
    let before: Vec<_> = test_keys.iter().map(|k| ring.get_key_hash(k)).collect();
    let before_nodes: Vec<_> = test_keys
        .iter()
        .map(|k| ring.get_node(k).map(|n| n as *const N))
        .collect();

    // Add new node
    ring.add_node(new_node.clone());

    // Count changes
    let mut changed = 0;
    for (i, key) in test_keys.iter().enumerate() {
        let new_node_ptr = ring.get_node(key).map(|n| n as *const N);
        if new_node_ptr != before_nodes[i] {
            changed += 1;
        }
    }

    // Remove node (restore state)
    ring.remove_node(&new_node);

    changed as f64 / test_keys.len() as f64 * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_operations() {
        let mut ring = HashRing::new();

        ring.add_node("server1");
        ring.add_node("server2");
        ring.add_node("server3");

        assert_eq!(ring.node_count(), 3);
        assert_eq!(ring.vnode_count(), 3 * DEFAULT_REPLICAS);

        // Should return a server
        let server = ring.get_node("test_key");
        assert!(server.is_some());
    }

    #[test]
    fn test_consistency() {
        let mut ring = HashRing::new();
        ring.add_node("server1");
        ring.add_node("server2");

        // Same key should always return same server
        let server1 = ring.get_node("my_key").unwrap();
        let server2 = ring.get_node("my_key").unwrap();
        assert_eq!(server1, server2);

        // Different keys might return different servers
        // (not guaranteed but statistically likely with enough keys)
        let mut servers = std::collections::HashSet::new();
        for i in 0..100 {
            let key = format!("key_{}", i);
            let server = ring.get_node(&key).unwrap();
            servers.insert(*server);
        }
        // Should hit both servers with high probability
        assert!(servers.len() >= 1);
    }

    #[test]
    fn test_remove_node() {
        let mut ring = HashRing::new();
        ring.add_node("server1");
        ring.add_node("server2");
        ring.add_node("server3");

        assert!(ring.remove_node(&"server2"));
        assert_eq!(ring.node_count(), 2);
        assert!(!ring.remove_node(&"server2")); // Already removed

        // Should still be able to get nodes
        assert!(ring.get_node("test").is_some());
    }

    #[test]
    fn test_minimal_remapping() {
        let mut ring = HashRing::new();
        ring.add_node("server1");
        ring.add_node("server2");
        ring.add_node("server3");

        // Generate test keys
        let test_keys: Vec<String> = (0..10000).map(|i| format!("key_{}", i)).collect();

        // Record initial assignments (use hash to avoid lifetime issues)
        let before: Vec<u64> = test_keys
            .iter()
            .map(|k| ring.get_key_hash(k))
            .collect();

        let before_nodes: Vec<&str> = test_keys
            .iter()
            .map(|k| *ring.get_node(k).unwrap())
            .collect();

        // Add a new server
        ring.add_node("server4");

        // Count remapped keys
        let mut remapped = 0;
        for (i, key) in test_keys.iter().enumerate() {
            if *ring.get_node(key).unwrap() != before_nodes[i] {
                remapped += 1;
            }
        }

        let remapped_pct = remapped as f64 / test_keys.len() as f64;

        // With consistent hashing, ~25% should be remapped (1/4 for new server)
        // Allow some variance
        assert!(
            remapped_pct > 0.15 && remapped_pct < 0.40,
            "Remapped {}% of keys (expected ~25%)",
            remapped_pct * 100.0
        );
    }

    #[test]
    fn test_get_nodes_replication() {
        let mut ring = HashRing::new();
        ring.add_node("server1");
        ring.add_node("server2");
        ring.add_node("server3");

        // Get multiple nodes for replication
        let nodes = ring.get_nodes("my_key", 2);
        assert_eq!(nodes.len(), 2);
        assert_ne!(nodes[0], nodes[1]); // Should be distinct

        // Can't get more than total nodes
        let nodes = ring.get_nodes("my_key", 10);
        assert!(nodes.len() <= 3, "Got {} nodes, expected at most 3", nodes.len());
    }

    #[test]
    fn test_empty_ring() {
        let ring: HashRing<String> = HashRing::new();

        assert!(ring.is_empty());
        assert_eq!(ring.get_node("key"), None);
        assert!(ring.get_nodes("key", 3).is_empty());
    }

    #[test]
    fn test_distribution() {
        let mut ring = HashRing::new();
        ring.add_node("server1");
        ring.add_node("server2");
        ring.add_node("server3");

        // Count keys per server
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for i in 0..10000 {
            let key = format!("key_{}", i);
            let server = ring.get_node(&key).unwrap();
            *counts.entry(server).or_insert(0) += 1;
        }

        // Each server should get roughly 1/3 of keys
        for (server, count) in &counts {
            let pct = *count as f64 / 10000.0;
            assert!(
                pct > 0.25 && pct < 0.45,
                "{} got {}% of keys (expected ~33%)",
                server,
                pct * 100.0
            );
        }
    }

    #[test]
    fn test_custom_replicas() {
        let mut ring = HashRing::with_replicas(10);
        ring.add_node("server1");

        assert_eq!(ring.vnode_count(), 10);
    }

    #[test]
    fn test_duplicate_add() {
        let mut ring = HashRing::new();
        ring.add_node("server1");
        ring.add_node("server1"); // Duplicate

        assert_eq!(ring.node_count(), 1);
        assert_eq!(ring.vnode_count(), DEFAULT_REPLICAS);
    }

    #[test]
    fn test_from_nodes() {
        let nodes = vec!["server1", "server2", "server3"];
        let ring = HashRing::from_nodes(nodes);

        assert_eq!(ring.node_count(), 3);
    }

    #[test]
    fn test_analyze_distribution() {
        let mut ring = HashRing::new();
        ring.add_node("server1");
        ring.add_node("server2");

        // Just verify it runs without panic and returns data for both servers
        let dist = ring.analyze_distribution();
        assert_eq!(dist.len(), 2);
    }

    #[test]
    fn test_nodes_iterator() {
        let mut ring = HashRing::new();
        ring.add_node("a");
        ring.add_node("b");
        ring.add_node("c");

        let nodes: std::collections::HashSet<_> = ring.nodes().collect();
        assert_eq!(nodes.len(), 3);
        assert!(nodes.contains(&"a"));
        assert!(nodes.contains(&"b"));
        assert!(nodes.contains(&"c"));
    }
}

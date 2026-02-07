//! # Skip List
//!
//! A probabilistic data structure for O(log n) search, insertion, and deletion.
//!
//! Based on William Pugh's 1990 paper:
//! "Skip Lists: A Probabilistic Alternative to Balanced Trees"
//!
//! ## Features
//! - O(log n) average time for search, insert, delete
//! - Simpler than balanced trees
//! - Good cache locality
//! - Easy to implement lock-free versions

use rand::Rng;
use std::cmp::Ordering;
use std::fmt;
use std::ptr::NonNull;

/// Maximum number of levels in the skip list.
/// 32 levels can handle up to 2^32 elements efficiently.
const MAX_LEVEL: usize = 32;

/// Probability for promoting a node to the next level.
/// p = 0.5 gives optimal expected search time.
const P: f64 = 0.5;

/// A node in the skip list.
struct Node<K, V> {
    key: Option<K>,  // None for head node
    value: Option<V>,  // None for head node
    /// Forward pointers for each level
    forward: Vec<Option<NonNull<Node<K, V>>>>,
}

impl<K, V> Node<K, V> {
    fn new(key: K, value: V, level: usize) -> Self {
        Node {
            key: Some(key),
            value: Some(value),
            forward: vec![None; level],
        }
    }
    
    fn head(level: usize) -> Self {
        Node {
            key: None,
            value: None,
            forward: vec![None; level],
        }
    }
}

/// A skip list map from keys to values.
///
/// Keys must be `Ord` for comparison-based operations.
pub struct SkipList<K, V> {
    /// Sentinel head node (doesn't store real data)
    head: NonNull<Node<K, V>>,
    /// Current maximum level in use
    level: usize,
    /// Number of elements
    len: usize,
    /// Random number generator for level selection
    rng: rand::rngs::ThreadRng,
}

impl<K: Ord, V> Default for SkipList<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Ord, V> SkipList<K, V> {
    /// Creates a new empty skip list.
    pub fn new() -> Self {
        // Create a dummy head node
        let head = Box::new(Node::head(MAX_LEVEL));

        SkipList {
            head: NonNull::new(Box::into_raw(head)).unwrap(),
            level: 1,
            len: 0,
            rng: rand::thread_rng(),
        }
    }

    /// Returns the number of elements in the skip list.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns true if the skip list is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Generates a random level for a new node.
    ///
    /// Uses geometric distribution: P(level = k) = p^(k-1) * (1-p)
    fn random_level(&mut self) -> usize {
        let mut lvl = 1;
        while self.rng.gen::<f64>() < P && lvl < MAX_LEVEL {
            lvl += 1;
        }
        lvl
    }

    /// Inserts a key-value pair into the skip list.
    ///
    /// If the key already exists, the value is updated and the old value is returned.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        // Track nodes that need their forward pointers updated
        let mut update: [Option<NonNull<Node<K, V>>>; MAX_LEVEL] = [None; MAX_LEVEL];
        
        // Search for insertion position
        let mut current = self.head;
        
        for i in (0..self.level).rev() {
            loop {
                let current_ref = unsafe { current.as_ref() };
                match current_ref.forward[i] {
                    Some(next) => {
                        let next_ref = unsafe { next.as_ref() };
                        if next_ref.key.as_ref().unwrap() < &key {
                            current = next;
                        } else {
                            break;
                        }
                    }
                    None => break,
                }
            }
            update[i] = Some(current);
        }

        // Check if key already exists
        let current_ref = unsafe { current.as_ref() };
        if let Some(next) = current_ref.forward[0] {
            let next_ref = unsafe { next.as_ref() };
            if next_ref.key.as_ref().unwrap() == &key {
                // Update existing value
                let old_value = unsafe {
                    let next_mut = &mut *next.as_ptr();
                    std::mem::replace(&mut next_mut.value, Some(value))
                };
                return old_value;
            }
        }

        // Generate random level for new node
        let new_level = self.random_level();

        // If new level exceeds current, update head pointers
        if new_level > self.level {
            for i in self.level..new_level {
                update[i] = Some(self.head);
            }
            self.level = new_level;
        }

        // Create and insert new node
        let new_node = Box::new(Node::new(key, value, new_level));
        let new_node_ptr = NonNull::new(Box::into_raw(new_node)).unwrap();

        // Update forward pointers
        for i in 0..new_level {
            let update_node = unsafe { update[i].unwrap().as_mut() };
            let new_node_ref = unsafe { new_node_ptr.as_ptr().as_mut().unwrap() };
            new_node_ref.forward[i] = update_node.forward[i];
            update_node.forward[i] = Some(new_node_ptr);
        }

        self.len += 1;
        None
    }

    /// Returns a reference to the value for the given key.
    pub fn get(&self, key: &K) -> Option<&V> {
        let mut current = self.head;

        for i in (0..self.level).rev() {
            loop {
                let current_ref = unsafe { current.as_ref() };
                match current_ref.forward[i] {
                    Some(next) => {
                        let next_ref = unsafe { next.as_ref() };
                        match next_ref.key.as_ref().unwrap().cmp(key) {
                            Ordering::Less => current = next,
                            Ordering::Equal => return next_ref.value.as_ref(),
                            Ordering::Greater => break,
                        }
                    }
                    None => break,
                }
            }
        }

        None
    }

    /// Returns a mutable reference to the value for the given key.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let mut current = self.head;

        for i in (0..self.level).rev() {
            loop {
                let current_ref = unsafe { current.as_ref() };
                match current_ref.forward[i] {
                    Some(next) => {
                        let next_ref = unsafe { next.as_ref() };
                        match next_ref.key.as_ref().unwrap().cmp(key) {
                            Ordering::Less => current = next,
                            Ordering::Equal => {
                                return unsafe { (*next.as_ptr()).value.as_mut() };
                            }
                            Ordering::Greater => break,
                        }
                    }
                    None => break,
                }
            }
        }

        None
    }

    /// Checks if the skip list contains the given key.
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    /// Removes a key from the skip list, returning the value if it existed.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let mut update: [Option<NonNull<Node<K, V>>>; MAX_LEVEL] = [None; MAX_LEVEL];
        let mut current = self.head;

        for i in (0..self.level).rev() {
            loop {
                let current_ref = unsafe { current.as_ref() };
                match current_ref.forward[i] {
                    Some(next) => {
                        let next_ref = unsafe { next.as_ref() };
                        if next_ref.key.as_ref().unwrap() < key {
                            current = next;
                        } else {
                            break;
                        }
                    }
                    None => break,
                }
            }
            update[i] = Some(current);
        }

        // Check if key exists
        let current_ref = unsafe { current.as_ref() };
        let to_remove = current_ref.forward[0]?;
        let to_remove_ref = unsafe { to_remove.as_ref() };

        if to_remove_ref.key.as_ref().unwrap() != key {
            return None;
        }

        // Update forward pointers
        for i in 0..self.level {
            let update_node = unsafe { update[i].unwrap().as_mut() };
            if update_node.forward[i] == Some(to_remove) {
                update_node.forward[i] = to_remove_ref.forward.get(i).copied().flatten();
            }
        }

        // Reduce level if necessary
        while self.level > 1 {
            let head_ref = unsafe { self.head.as_ref() };
            if head_ref.forward[self.level - 1].is_none() {
                self.level -= 1;
            } else {
                break;
            }
        }

        // Free the node and return its value
        let removed_box = unsafe { Box::from_raw(to_remove.as_ptr()) };
        self.len -= 1;
        removed_box.value
    }

    /// Clears the skip list, removing all elements.
    pub fn clear(&mut self) {
        // Free all nodes
        let head_ref = unsafe { self.head.as_ref() };
        let mut current = head_ref.forward[0];

        while let Some(node) = current {
            let node_ref = unsafe { node.as_ref() };
            current = node_ref.forward[0];
            unsafe {
                let _ = Box::from_raw(node.as_ptr());
            }
        }

        // Reset head
        let head_mut = unsafe { self.head.as_mut() };
        for i in 0..MAX_LEVEL {
            head_mut.forward[i] = None;
        }

        self.level = 1;
        self.len = 0;
    }

    /// Returns an iterator over the key-value pairs in sorted order.
    pub fn iter(&self) -> Iter<'_, K, V> {
        let head_ref = unsafe { self.head.as_ref() };
        Iter {
            current: head_ref.forward[0],
            _marker: std::marker::PhantomData,
        }
    }

    /// Returns the first (minimum) key-value pair.
    pub fn first(&self) -> Option<(&K, &V)> {
        let head_ref = unsafe { self.head.as_ref() };
        head_ref.forward[0].and_then(|node| {
            let node_ref = unsafe { node.as_ref() };
            Some((node_ref.key.as_ref()?, node_ref.value.as_ref()?))
        })
    }

    /// Returns the last (maximum) key-value pair.
    pub fn last(&self) -> Option<(&K, &V)> {
        if self.is_empty() {
            return None;
        }

        let mut current = self.head;
        for i in (0..self.level).rev() {
            loop {
                let current_ref = unsafe { current.as_ref() };
                match current_ref.forward[i] {
                    Some(next) => current = next,
                    None => break,
                }
            }
        }

        // current is now at head if empty, or last node
        if current == self.head {
            None
        } else {
            let current_ref = unsafe { current.as_ref() };
            Some((current_ref.key.as_ref()?, current_ref.value.as_ref()?))
        }
    }

    /// Returns an iterator over keys in the given range.
    pub fn range<'a>(&'a self, start: &K, end: &'a K) -> impl Iterator<Item = (&'a K, &'a V)> {
        let mut current = self.head;

        // Find the first node >= start
        for i in (0..self.level).rev() {
            loop {
                let current_ref = unsafe { current.as_ref() };
                match current_ref.forward[i] {
                    Some(next) => {
                        let next_ref = unsafe { next.as_ref() };
                        if next_ref.key.as_ref().unwrap() < start {
                            current = next;
                        } else {
                            break;
                        }
                    }
                    None => break,
                }
            }
        }

        let current_ref = unsafe { current.as_ref() };
        let start_node = current_ref.forward[0];

        RangeIter {
            current: start_node,
            end,
            _marker: std::marker::PhantomData,
        }
    }
}

impl<K, V> Drop for SkipList<K, V> {
    fn drop(&mut self) {
        // Free all nodes except head
        let head_ref = unsafe { self.head.as_ref() };
        let mut current = head_ref.forward[0];

        while let Some(node) = current {
            let node_ref = unsafe { node.as_ref() };
            current = node_ref.forward[0];
            unsafe {
                let _ = Box::from_raw(node.as_ptr());
            }
        }

        // Free head
        unsafe {
            let _ = Box::from_raw(self.head.as_ptr());
        }
    }
}

// Safety: SkipList can be sent between threads if K and V are Send
unsafe impl<K: Send, V: Send> Send for SkipList<K, V> {}

/// Iterator over skip list entries.
pub struct Iter<'a, K, V> {
    current: Option<NonNull<Node<K, V>>>,
    _marker: std::marker::PhantomData<&'a (K, V)>,
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        self.current.and_then(|node| {
            let node_ref = unsafe { node.as_ref() };
            self.current = node_ref.forward[0];
            Some((node_ref.key.as_ref()?, node_ref.value.as_ref()?))
        })
    }
}

/// Range iterator over skip list entries.
struct RangeIter<'a, K, V> {
    current: Option<NonNull<Node<K, V>>>,
    end: &'a K,
    _marker: std::marker::PhantomData<&'a (K, V)>,
}

impl<'a, K: Ord, V> Iterator for RangeIter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        self.current.and_then(|node| {
            let node_ref = unsafe { node.as_ref() };
            let key = node_ref.key.as_ref()?;
            if key >= self.end {
                return None;
            }
            self.current = node_ref.forward[0];
            Some((key, node_ref.value.as_ref()?))
        })
    }
}

impl<K: Ord + fmt::Debug, V: fmt::Debug> fmt::Debug for SkipList<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let entries: Vec<_> = self.iter().collect();
        f.debug_map().entries(entries.into_iter()).finish()
    }
}

// Convenience type alias for a skip list set (value is ())
pub type SkipSet<K> = SkipList<K, ()>;

impl<K: Ord> SkipSet<K> {
    /// Inserts a key into the set.
    pub fn insert_key(&mut self, key: K) -> bool {
        self.insert(key, ()).is_none()
    }

    /// Checks if the set contains the key.
    pub fn contains(&self, key: &K) -> bool {
        self.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_operations() {
        let mut list = SkipList::new();

        // Insert
        list.insert(3, "three");
        list.insert(1, "one");
        list.insert(2, "two");

        assert_eq!(list.len(), 3);

        // Get
        assert_eq!(list.get(&1), Some(&"one"));
        assert_eq!(list.get(&2), Some(&"two"));
        assert_eq!(list.get(&3), Some(&"three"));
        assert_eq!(list.get(&4), None);

        // Contains
        assert!(list.contains_key(&1));
        assert!(!list.contains_key(&4));
    }

    #[test]
    fn test_update_existing() {
        let mut list = SkipList::new();

        list.insert(1, "one");
        assert_eq!(list.insert(1, "ONE"), Some("one"));
        assert_eq!(list.get(&1), Some(&"ONE"));
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn test_remove() {
        let mut list = SkipList::new();

        list.insert(1, "one");
        list.insert(2, "two");
        list.insert(3, "three");

        assert_eq!(list.remove(&2), Some("two"));
        assert_eq!(list.len(), 2);
        assert!(!list.contains_key(&2));
        assert!(list.contains_key(&1));
        assert!(list.contains_key(&3));

        assert_eq!(list.remove(&2), None);
    }

    #[test]
    fn test_iteration_order() {
        let mut list = SkipList::new();

        // Insert in random order
        for i in [5, 2, 8, 1, 9, 3, 7, 4, 6] {
            list.insert(i, i * 10);
        }

        // Should iterate in sorted order
        let keys: Vec<_> = list.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }

    #[test]
    fn test_first_last() {
        let mut list = SkipList::new();

        assert!(list.first().is_none());
        assert!(list.last().is_none());

        list.insert(5, "five");
        list.insert(1, "one");
        list.insert(9, "nine");

        assert_eq!(list.first(), Some((&1, &"one")));
        assert_eq!(list.last(), Some((&9, &"nine")));
    }

    #[test]
    fn test_range() {
        let mut list = SkipList::new();

        for i in 0..10 {
            list.insert(i, i);
        }

        let range: Vec<_> = list.range(&3, &7).map(|(k, _)| *k).collect();
        assert_eq!(range, vec![3, 4, 5, 6]);
    }

    #[test]
    fn test_clear() {
        let mut list = SkipList::new();

        for i in 0..100 {
            list.insert(i, i);
        }

        list.clear();
        assert!(list.is_empty());
        assert_eq!(list.len(), 0);
        assert!(list.get(&50).is_none());
    }

    #[test]
    fn test_large_scale() {
        let mut list = SkipList::new();
        let n = 10_000;

        // Insert
        for i in 0..n {
            list.insert(i, i);
        }
        assert_eq!(list.len(), n);

        // Find all
        for i in 0..n {
            assert_eq!(list.get(&i), Some(&i));
        }

        // Remove half
        for i in (0..n).step_by(2) {
            assert!(list.remove(&i).is_some());
        }
        assert_eq!(list.len(), n / 2);

        // Check remaining
        for i in 0..n {
            if i % 2 == 0 {
                assert!(list.get(&i).is_none());
            } else {
                assert_eq!(list.get(&i), Some(&i));
            }
        }
    }

    #[test]
    fn test_skip_set() {
        let mut set = SkipSet::new();

        assert!(set.insert_key(1));
        assert!(set.insert_key(2));
        assert!(!set.insert_key(1)); // Already exists

        assert!(set.contains(&1));
        assert!(set.contains(&2));
        assert!(!set.contains(&3));
    }

    #[test]
    fn test_get_mut() {
        let mut list = SkipList::new();
        list.insert(1, 10);

        if let Some(value) = list.get_mut(&1) {
            *value = 100;
        }

        assert_eq!(list.get(&1), Some(&100));
    }

    #[test]
    fn test_string_keys() {
        let mut list = SkipList::new();

        list.insert("banana".to_string(), 2);
        list.insert("apple".to_string(), 1);
        list.insert("cherry".to_string(), 3);

        let keys: Vec<_> = list.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["apple", "banana", "cherry"]);
    }
}

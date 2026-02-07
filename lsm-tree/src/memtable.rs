//! In-memory sorted table using a skip list.

use std::collections::BTreeMap;

/// An in-memory sorted key-value table.
///
/// Uses a BTreeMap for simplicity (could use skip list for better performance).
pub struct MemTable {
    data: BTreeMap<Vec<u8>, Vec<u8>>,
    size: usize,
}

impl MemTable {
    /// Creates a new empty memtable.
    pub fn new() -> Self {
        MemTable {
            data: BTreeMap::new(),
            size: 0,
        }
    }

    /// Inserts a key-value pair.
    pub fn put(&mut self, key: Vec<u8>, value: Vec<u8>) {
        let key_len = key.len();
        let value_len = value.len();
        
        // Update size estimate
        if let Some(old_value) = self.data.get(&key) {
            self.size -= old_value.len();
        } else {
            self.size += key_len;
        }
        self.size += value_len;
        
        self.data.insert(key, value);
    }

    /// Gets the value for a key.
    pub fn get(&self, key: &[u8]) -> Option<&Vec<u8>> {
        self.data.get(key)
    }

    /// Returns true if the memtable is empty.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Returns the number of entries.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Returns an approximate size in bytes.
    pub fn approximate_size(&self) -> usize {
        self.size
    }

    /// Returns an iterator over all entries in sorted order.
    pub fn iter(&self) -> impl Iterator<Item = (&Vec<u8>, &Vec<u8>)> {
        self.data.iter()
    }
}

impl Default for MemTable {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic() {
        let mut mem = MemTable::new();
        
        mem.put(b"b".to_vec(), b"2".to_vec());
        mem.put(b"a".to_vec(), b"1".to_vec());
        mem.put(b"c".to_vec(), b"3".to_vec());
        
        assert_eq!(mem.get(b"a"), Some(&b"1".to_vec()));
        assert_eq!(mem.get(b"b"), Some(&b"2".to_vec()));
        assert_eq!(mem.get(b"c"), Some(&b"3".to_vec()));
        assert_eq!(mem.get(b"d"), None);
    }

    #[test]
    fn test_iteration_order() {
        let mut mem = MemTable::new();
        
        mem.put(b"c".to_vec(), b"3".to_vec());
        mem.put(b"a".to_vec(), b"1".to_vec());
        mem.put(b"b".to_vec(), b"2".to_vec());
        
        let keys: Vec<_> = mem.iter().map(|(k, _)| k.clone()).collect();
        assert_eq!(keys, vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()]);
    }

    #[test]
    fn test_update() {
        let mut mem = MemTable::new();
        
        mem.put(b"key".to_vec(), b"value1".to_vec());
        assert_eq!(mem.get(b"key"), Some(&b"value1".to_vec()));
        
        mem.put(b"key".to_vec(), b"value2".to_vec());
        assert_eq!(mem.get(b"key"), Some(&b"value2".to_vec()));
    }
}

//! # LSM Tree (Log-Structured Merge Tree)
//!
//! A key-value store optimized for write-heavy workloads.
//!
//! Based on LevelDB/RocksDB design and O'Neil et al.'s 1996 paper.
//!
//! ## Architecture
//! - Memtable: In-memory skip list for recent writes
//! - SSTables: Immutable sorted files on disk
//! - Levels: Tiered storage with compaction
//! - Bloom filters: Fast negative lookups

mod bloom;
mod memtable;
mod sstable;

pub use bloom::BloomFilter;
pub use memtable::MemTable;
pub use sstable::{SSTable, SSTableBuilder};

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Default memtable size threshold (4 MB)
const DEFAULT_MEMTABLE_SIZE: usize = 4 * 1024 * 1024;

/// Default L0 file count before compaction
const DEFAULT_L0_COMPACTION_TRIGGER: usize = 4;

/// Configuration for the LSM tree.
#[derive(Clone, Debug)]
pub struct Config {
    /// Maximum memtable size in bytes before flushing
    pub memtable_size: usize,
    /// Number of L0 files before triggering compaction
    pub l0_compaction_trigger: usize,
    /// Size ratio between adjacent levels
    pub level_ratio: usize,
    /// Block size for SSTables
    pub block_size: usize,
    /// False positive rate for bloom filters
    pub bloom_fp_rate: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            memtable_size: DEFAULT_MEMTABLE_SIZE,
            l0_compaction_trigger: DEFAULT_L0_COMPACTION_TRIGGER,
            level_ratio: 10,
            block_size: 4096,
            bloom_fp_rate: 0.01,
        }
    }
}

/// An LSM tree key-value store.
///
/// # Example
/// ```no_run
/// use lsm_tree::LsmTree;
///
/// let mut tree = LsmTree::open("./mydb").unwrap();
/// tree.put(b"hello", b"world").unwrap();
/// assert_eq!(tree.get(b"hello").unwrap(), Some(b"world".to_vec()));
/// ```
pub struct LsmTree {
    /// Directory for storing data
    path: PathBuf,
    /// Active memtable for writes
    memtable: MemTable,
    /// Immutable memtables waiting to be flushed
    immutable_memtables: Vec<MemTable>,
    /// SSTables organized by level
    levels: Vec<Vec<SSTableMeta>>,
    /// Configuration
    config: Config,
    /// Next SSTable sequence number
    next_seq: AtomicU64,
    /// Write-ahead log
    wal: Option<BufWriter<File>>,
}

/// Metadata for an SSTable file.
#[derive(Clone, Debug)]
struct SSTableMeta {
    /// File path
    path: PathBuf,
    /// Smallest key in the table
    min_key: Vec<u8>,
    /// Largest key in the table
    max_key: Vec<u8>,
    /// Bloom filter for fast lookups
    bloom: BloomFilter,
    /// File size in bytes
    size: u64,
}

impl LsmTree {
    /// Opens or creates an LSM tree at the given path.
    pub fn open<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        Self::open_with_config(path, Config::default())
    }

    /// Opens or creates an LSM tree with custom configuration.
    pub fn open_with_config<P: AsRef<Path>>(path: P, config: Config) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        fs::create_dir_all(&path)?;

        // Create subdirectories for each level
        for level in 0..7 {
            fs::create_dir_all(path.join(format!("L{}", level)))?;
        }

        // Load existing SSTables
        let mut levels = vec![Vec::new(); 7];
        let mut max_seq = 0u64;

        for level in 0..7 {
            let level_dir = path.join(format!("L{}", level));
            if level_dir.exists() {
                for entry in fs::read_dir(&level_dir)? {
                    let entry = entry?;
                    let file_path = entry.path();
                    
                    if file_path.extension().map_or(false, |e| e == "sst") {
                        if let Ok(meta) = Self::load_sstable_meta(&file_path) {
                            // Extract sequence number from filename
                            if let Some(name) = file_path.file_stem() {
                                if let Ok(seq) = name.to_string_lossy().parse::<u64>() {
                                    max_seq = max_seq.max(seq);
                                }
                            }
                            levels[level].push(meta);
                        }
                    }
                }
            }
        }

        // Sort L0 by sequence (newest first), others by key range
        levels[0].sort_by(|a, b| b.path.cmp(&a.path));
        for level in &mut levels[1..] {
            level.sort_by(|a, b| a.min_key.cmp(&b.min_key));
        }

        // Open WAL
        let wal_path = path.join("wal.log");
        let wal = BufWriter::new(
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&wal_path)?,
        );

        // Recover from WAL if it exists and has data
        let mut memtable = MemTable::new();
        if let Ok(recovered) = Self::recover_wal(&wal_path) {
            memtable = recovered;
        }

        Ok(LsmTree {
            path,
            memtable,
            immutable_memtables: Vec::new(),
            levels,
            config,
            next_seq: AtomicU64::new(max_seq + 1),
            wal: Some(wal),
        })
    }

    /// Puts a key-value pair into the tree.
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> io::Result<()> {
        // Write to WAL first
        self.write_wal(key, Some(value))?;

        // Insert into memtable
        self.memtable.put(key.to_vec(), value.to_vec());

        // Check if memtable needs to be flushed
        if self.memtable.approximate_size() >= self.config.memtable_size {
            self.rotate_memtable()?;
        }

        Ok(())
    }

    /// Gets the value for a key.
    pub fn get(&self, key: &[u8]) -> io::Result<Option<Vec<u8>>> {
        // Check active memtable
        if let Some(value) = self.memtable.get(key) {
            return Ok(if value.is_empty() { None } else { Some(value.clone()) });
        }

        // Check immutable memtables (newest first)
        for imm in self.immutable_memtables.iter().rev() {
            if let Some(value) = imm.get(key) {
                return Ok(if value.is_empty() { None } else { Some(value.clone()) });
            }
        }

        // Check SSTables level by level
        for (level_idx, level) in self.levels.iter().enumerate() {
            if level_idx == 0 {
                // L0: Check all tables (may overlap)
                for meta in level.iter().rev() {
                    if let Some(value) = self.search_sstable(meta, key)? {
                        return Ok(if value.is_empty() { None } else { Some(value) });
                    }
                }
            } else {
                // L1+: Binary search for the right table
                if let Some(meta) = self.find_sstable_for_key(level, key) {
                    if let Some(value) = self.search_sstable(meta, key)? {
                        return Ok(if value.is_empty() { None } else { Some(value) });
                    }
                }
            }
        }

        Ok(None)
    }

    /// Deletes a key from the tree.
    pub fn delete(&mut self, key: &[u8]) -> io::Result<()> {
        // Write tombstone (empty value)
        self.write_wal(key, None)?;
        self.memtable.put(key.to_vec(), Vec::new());

        if self.memtable.approximate_size() >= self.config.memtable_size {
            self.rotate_memtable()?;
        }

        Ok(())
    }

    /// Returns an iterator over all key-value pairs in sorted order.
    pub fn iter(&self) -> impl Iterator<Item = (Vec<u8>, Vec<u8>)> + '_ {
        // For simplicity, collect all data into a BTreeMap
        // A production implementation would use a merge iterator
        let mut merged = BTreeMap::new();

        // Add from SSTables (oldest first so newer overwrites)
        for level in self.levels.iter().rev() {
            for meta in level {
                if let Ok(table) = SSTable::open(&meta.path) {
                    for (k, v) in table.iter() {
                        merged.insert(k, v);
                    }
                }
            }
        }

        // Add from immutable memtables
        for imm in &self.immutable_memtables {
            for (k, v) in imm.iter() {
                merged.insert(k.clone(), v.clone());
            }
        }

        // Add from active memtable (newest)
        for (k, v) in self.memtable.iter() {
            merged.insert(k.clone(), v.clone());
        }

        // Filter out tombstones
        merged.into_iter().filter(|(_, v)| !v.is_empty())
    }

    /// Forces a flush of the memtable to disk.
    pub fn flush(&mut self) -> io::Result<()> {
        if !self.memtable.is_empty() {
            self.rotate_memtable()?;
        }

        // Flush all immutable memtables
        while let Some(imm) = self.immutable_memtables.pop() {
            self.flush_memtable(&imm)?;
        }

        Ok(())
    }

    /// Triggers compaction of L0 to L1.
    pub fn compact(&mut self) -> io::Result<()> {
        if self.levels[0].len() >= self.config.l0_compaction_trigger {
            self.compact_l0()?;
        }
        Ok(())
    }

    // Internal methods

    fn write_wal(&mut self, key: &[u8], value: Option<&[u8]>) -> io::Result<()> {
        if let Some(ref mut wal) = self.wal {
            // Simple format: [key_len:4][key][value_len:4][value]
            // value_len = 0 means tombstone
            wal.write_all(&(key.len() as u32).to_le_bytes())?;
            wal.write_all(key)?;

            match value {
                Some(v) => {
                    wal.write_all(&(v.len() as u32).to_le_bytes())?;
                    wal.write_all(v)?;
                }
                None => {
                    wal.write_all(&0u32.to_le_bytes())?;
                }
            }
            wal.flush()?;
        }
        Ok(())
    }

    fn recover_wal(wal_path: &Path) -> io::Result<MemTable> {
        let mut memtable = MemTable::new();

        if !wal_path.exists() {
            return Ok(memtable);
        }

        let file = File::open(wal_path)?;
        let mut reader = BufReader::new(file);

        loop {
            // Read key length
            let mut len_buf = [0u8; 4];
            if reader.read_exact(&mut len_buf).is_err() {
                break;
            }
            let key_len = u32::from_le_bytes(len_buf) as usize;

            // Read key
            let mut key = vec![0u8; key_len];
            reader.read_exact(&mut key)?;

            // Read value length
            reader.read_exact(&mut len_buf)?;
            let value_len = u32::from_le_bytes(len_buf) as usize;

            // Read value
            let value = if value_len > 0 {
                let mut v = vec![0u8; value_len];
                reader.read_exact(&mut v)?;
                v
            } else {
                Vec::new()
            };

            memtable.put(key, value);
        }

        Ok(memtable)
    }

    fn rotate_memtable(&mut self) -> io::Result<()> {
        // Move current memtable to immutable list
        let old = std::mem::replace(&mut self.memtable, MemTable::new());
        self.immutable_memtables.push(old);

        // Clear WAL
        if let Some(ref mut wal) = self.wal {
            // Truncate by reopening
            let wal_path = self.path.join("wal.log");
            *wal = BufWriter::new(
                fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&wal_path)?,
            );
        }

        // Flush oldest immutable memtable
        if !self.immutable_memtables.is_empty() {
            let imm = self.immutable_memtables.remove(0);
            self.flush_memtable(&imm)?;
        }

        // Trigger compaction if needed
        self.compact()?;

        Ok(())
    }

    fn flush_memtable(&mut self, memtable: &MemTable) -> io::Result<()> {
        if memtable.is_empty() {
            return Ok(());
        }

        let seq = self.next_seq.fetch_add(1, Ordering::SeqCst);
        let path = self.path.join(format!("L0/{}.sst", seq));

        // Build SSTable
        let mut builder = SSTableBuilder::new(&path, self.config.bloom_fp_rate)?;
        
        for (key, value) in memtable.iter() {
            builder.add(key, value)?;
        }

        let meta = builder.finish()?;
        self.levels[0].push(meta);

        Ok(())
    }

    fn load_sstable_meta(path: &Path) -> io::Result<SSTableMeta> {
        let table = SSTable::open(path)?;
        Ok(SSTableMeta {
            path: path.to_path_buf(),
            min_key: table.min_key().to_vec(),
            max_key: table.max_key().to_vec(),
            bloom: table.bloom().clone(),
            size: fs::metadata(path)?.len(),
        })
    }

    fn search_sstable(&self, meta: &SSTableMeta, key: &[u8]) -> io::Result<Option<Vec<u8>>> {
        // Check bloom filter first
        if !meta.bloom.may_contain(key) {
            return Ok(None);
        }

        // Check key range
        if key < &meta.min_key[..] || key > &meta.max_key[..] {
            return Ok(None);
        }

        // Search the table
        let table = SSTable::open(&meta.path)?;
        Ok(table.get(key))
    }

    fn find_sstable_for_key<'a>(&self, level: &'a [SSTableMeta], key: &[u8]) -> Option<&'a SSTableMeta> {
        // Binary search for the table that might contain the key
        let idx = level.partition_point(|meta| meta.max_key.as_slice() < key);
        
        if idx < level.len() && key >= level[idx].min_key.as_slice() {
            Some(&level[idx])
        } else {
            None
        }
    }

    fn compact_l0(&mut self) -> io::Result<()> {
        if self.levels[0].is_empty() {
            return Ok(());
        }

        // Find key range of all L0 files
        let mut min_key = self.levels[0][0].min_key.clone();
        let mut max_key = self.levels[0][0].max_key.clone();

        for meta in &self.levels[0] {
            if meta.min_key < min_key {
                min_key = meta.min_key.clone();
            }
            if meta.max_key > max_key {
                max_key = meta.max_key.clone();
            }
        }

        // Find overlapping L1 files
        let l1_overlapping: Vec<_> = self.levels[1]
            .iter()
            .filter(|meta| !(meta.max_key < min_key || meta.min_key > max_key))
            .cloned()
            .collect();

        // Merge all data
        let mut merged = BTreeMap::new();

        // Add L1 data first (will be overwritten by newer L0 data)
        for meta in &l1_overlapping {
            if let Ok(table) = SSTable::open(&meta.path) {
                for (k, v) in table.iter() {
                    merged.insert(k, v);
                }
            }
        }

        // Add L0 data (newest last)
        for meta in self.levels[0].iter().rev() {
            if let Ok(table) = SSTable::open(&meta.path) {
                for (k, v) in table.iter() {
                    merged.insert(k, v);
                }
            }
        }

        // Write new L1 files
        let seq = self.next_seq.fetch_add(1, Ordering::SeqCst);
        let new_path = self.path.join(format!("L1/{}.sst", seq));
        let mut builder = SSTableBuilder::new(&new_path, self.config.bloom_fp_rate)?;

        for (key, value) in &merged {
            builder.add(key, value)?;
        }

        let new_meta = builder.finish()?;

        // Remove old files
        for meta in &self.levels[0] {
            let _ = fs::remove_file(&meta.path);
        }
        for meta in &l1_overlapping {
            let _ = fs::remove_file(&meta.path);
            self.levels[1].retain(|m| m.path != meta.path);
        }

        // Update metadata
        self.levels[0].clear();
        self.levels[1].push(new_meta);
        self.levels[1].sort_by(|a, b| a.min_key.cmp(&b.min_key));

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn test_tree() -> (LsmTree, TempDir) {
        let dir = TempDir::new().unwrap();
        let tree = LsmTree::open_with_config(
            dir.path(),
            Config {
                memtable_size: 1024, // Small for testing
                l0_compaction_trigger: 2,
                ..Default::default()
            },
        )
        .unwrap();
        (tree, dir)
    }

    #[test]
    fn test_basic_operations() {
        let (mut tree, _dir) = test_tree();

        // Put and get
        tree.put(b"key1", b"value1").unwrap();
        tree.put(b"key2", b"value2").unwrap();

        assert_eq!(tree.get(b"key1").unwrap(), Some(b"value1".to_vec()));
        assert_eq!(tree.get(b"key2").unwrap(), Some(b"value2".to_vec()));
        assert_eq!(tree.get(b"key3").unwrap(), None);
    }

    #[test]
    fn test_update() {
        let (mut tree, _dir) = test_tree();

        tree.put(b"key", b"value1").unwrap();
        assert_eq!(tree.get(b"key").unwrap(), Some(b"value1".to_vec()));

        tree.put(b"key", b"value2").unwrap();
        assert_eq!(tree.get(b"key").unwrap(), Some(b"value2".to_vec()));
    }

    #[test]
    fn test_delete() {
        let (mut tree, _dir) = test_tree();

        tree.put(b"key", b"value").unwrap();
        assert_eq!(tree.get(b"key").unwrap(), Some(b"value".to_vec()));

        tree.delete(b"key").unwrap();
        assert_eq!(tree.get(b"key").unwrap(), None);
    }

    #[test]
    fn test_flush_and_read() {
        let (mut tree, _dir) = test_tree();

        tree.put(b"key1", b"value1").unwrap();
        tree.put(b"key2", b"value2").unwrap();

        tree.flush().unwrap();

        assert_eq!(tree.get(b"key1").unwrap(), Some(b"value1".to_vec()));
        assert_eq!(tree.get(b"key2").unwrap(), Some(b"value2".to_vec()));
    }

    #[test]
    fn test_iteration() {
        let (mut tree, _dir) = test_tree();

        tree.put(b"c", b"3").unwrap();
        tree.put(b"a", b"1").unwrap();
        tree.put(b"b", b"2").unwrap();

        let items: Vec<_> = tree.iter().collect();

        assert_eq!(items.len(), 3);
        assert_eq!(items[0], (b"a".to_vec(), b"1".to_vec()));
        assert_eq!(items[1], (b"b".to_vec(), b"2".to_vec()));
        assert_eq!(items[2], (b"c".to_vec(), b"3".to_vec()));
    }

    #[test]
    fn test_compaction() {
        let (mut tree, _dir) = test_tree();

        // Insert enough data to trigger multiple flushes and compaction
        for i in 0..100 {
            let key = format!("key{:03}", i);
            let value = format!("value{:03}", i);
            tree.put(key.as_bytes(), value.as_bytes()).unwrap();
        }

        tree.flush().unwrap();
        tree.compact().unwrap();

        // Verify all data is still accessible
        for i in 0..100 {
            let key = format!("key{:03}", i);
            let expected = format!("value{:03}", i);
            assert_eq!(
                tree.get(key.as_bytes()).unwrap(),
                Some(expected.into_bytes())
            );
        }
    }

    #[test]
    fn test_persistence() {
        let dir = TempDir::new().unwrap();

        // Write data
        {
            let mut tree = LsmTree::open(dir.path()).unwrap();
            tree.put(b"persistent", b"data").unwrap();
            tree.flush().unwrap();
        }

        // Reopen and verify
        {
            let tree = LsmTree::open(dir.path()).unwrap();
            assert_eq!(tree.get(b"persistent").unwrap(), Some(b"data".to_vec()));
        }
    }

    #[test]
    fn test_wal_recovery() {
        let dir = TempDir::new().unwrap();

        // Write without explicit flush
        {
            let mut tree = LsmTree::open(dir.path()).unwrap();
            tree.put(b"wal_test", b"recovered").unwrap();
            // Don't flush - data only in WAL
        }

        // Reopen and verify WAL recovery
        {
            let tree = LsmTree::open(dir.path()).unwrap();
            assert_eq!(tree.get(b"wal_test").unwrap(), Some(b"recovered".to_vec()));
        }
    }

    #[test]
    fn test_many_keys() {
        let (mut tree, _dir) = test_tree();

        let n = 1000;
        for i in 0..n {
            let key = format!("{:08}", i);
            tree.put(key.as_bytes(), key.as_bytes()).unwrap();
        }

        tree.flush().unwrap();

        for i in 0..n {
            let key = format!("{:08}", i);
            assert_eq!(
                tree.get(key.as_bytes()).unwrap(),
                Some(key.into_bytes()),
                "Failed for key {}",
                i
            );
        }
    }
}

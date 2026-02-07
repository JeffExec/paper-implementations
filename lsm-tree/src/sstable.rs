//! SSTable (Sorted String Table) implementation.
//!
//! Format:
//! ```text
//! ┌────────────────┐
//! │  Data Entries  │  Key-value pairs
//! ├────────────────┤
//! │     Index      │  Key -> offset mapping
//! ├────────────────┤
//! │  Bloom Filter  │  Fast negative lookups
//! ├────────────────┤
//! │     Footer     │  Metadata
//! └────────────────┘
//! ```

use crate::bloom::BloomFilter;
use crate::SSTableMeta;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Footer size in bytes
const FOOTER_SIZE: usize = 32;

/// Magic number for SSTable files
const MAGIC: u64 = 0x4C534D5353543031; // "LSMSST01"

/// An immutable sorted string table on disk.
pub struct SSTable {
    path: PathBuf,
    min_key: Vec<u8>,
    max_key: Vec<u8>,
    index: Vec<(Vec<u8>, u64)>, // key -> file offset
    bloom: BloomFilter,
    data_end: u64,
}

impl SSTable {
    /// Opens an existing SSTable file.
    pub fn open<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        let file_len = file.metadata()?.len();
        let mut reader = BufReader::new(file);

        // Read footer
        reader.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
        let mut footer = [0u8; FOOTER_SIZE];
        reader.read_exact(&mut footer)?;

        let magic = u64::from_le_bytes(footer[24..32].try_into().unwrap());
        if magic != MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid SSTable magic"));
        }

        let index_offset = u64::from_le_bytes(footer[0..8].try_into().unwrap());
        let bloom_offset = u64::from_le_bytes(footer[8..16].try_into().unwrap());
        let bloom_num_bits = u32::from_le_bytes(footer[16..20].try_into().unwrap()) as usize;
        let bloom_num_hashes = u32::from_le_bytes(footer[20..24].try_into().unwrap()) as usize;

        // Read bloom filter
        reader.seek(SeekFrom::Start(bloom_offset))?;
        let bloom_len = (file_len - FOOTER_SIZE as u64) - bloom_offset;
        let mut bloom_data = vec![0u8; bloom_len as usize];
        reader.read_exact(&mut bloom_data)?;
        let bloom = BloomFilter::from_bytes(&bloom_data, bloom_num_bits, bloom_num_hashes);

        // Read index
        reader.seek(SeekFrom::Start(index_offset))?;
        let mut index = Vec::new();
        let mut min_key = Vec::new();
        let mut max_key = Vec::new();

        while reader.stream_position()? < bloom_offset {
            // Read key length
            let mut len_buf = [0u8; 4];
            if reader.read_exact(&mut len_buf).is_err() {
                break;
            }
            let key_len = u32::from_le_bytes(len_buf) as usize;

            // Read key
            let mut key = vec![0u8; key_len];
            reader.read_exact(&mut key)?;

            // Read offset
            let mut offset_buf = [0u8; 8];
            reader.read_exact(&mut offset_buf)?;
            let offset = u64::from_le_bytes(offset_buf);

            if min_key.is_empty() {
                min_key = key.clone();
            }
            max_key = key.clone();

            index.push((key, offset));
        }

        Ok(SSTable {
            path,
            min_key,
            max_key,
            index,
            bloom,
            data_end: index_offset,
        })
    }

    /// Gets the value for a key.
    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        // Check bloom filter
        if !self.bloom.may_contain(key) {
            return None;
        }

        // Binary search in index
        let idx = match self.index.binary_search_by(|(k, _)| k.as_slice().cmp(key)) {
            Ok(i) => i,
            Err(_) => return None, // Key not in index
        };

        let offset = self.index[idx].1;

        // Read from file
        let mut file = match File::open(&self.path) {
            Ok(f) => BufReader::new(f),
            Err(_) => return None,
        };

        if file.seek(SeekFrom::Start(offset)).is_err() {
            return None;
        }

        // Read key
        let mut len_buf = [0u8; 4];
        if file.read_exact(&mut len_buf).is_err() {
            return None;
        }
        let key_len = u32::from_le_bytes(len_buf) as usize;
        let mut stored_key = vec![0u8; key_len];
        if file.read_exact(&mut stored_key).is_err() {
            return None;
        }

        // Verify key matches
        if stored_key != key {
            return None;
        }

        // Read value
        if file.read_exact(&mut len_buf).is_err() {
            return None;
        }
        let value_len = u32::from_le_bytes(len_buf) as usize;
        let mut value = vec![0u8; value_len];
        if file.read_exact(&mut value).is_err() {
            return None;
        }

        Some(value)
    }

    /// Returns the minimum key in the table.
    pub fn min_key(&self) -> &[u8] {
        &self.min_key
    }

    /// Returns the maximum key in the table.
    pub fn max_key(&self) -> &[u8] {
        &self.max_key
    }

    /// Returns the bloom filter.
    pub fn bloom(&self) -> &BloomFilter {
        &self.bloom
    }

    /// Returns an iterator over all key-value pairs.
    pub fn iter(&self) -> SSTableIterator {
        SSTableIterator::new(&self.path, self.data_end)
    }
}

/// Iterator over SSTable entries.
pub struct SSTableIterator {
    reader: BufReader<File>,
    data_end: u64,
}

impl SSTableIterator {
    fn new(path: &Path, data_end: u64) -> Self {
        let file = File::open(path).expect("Failed to open SSTable for iteration");
        SSTableIterator {
            reader: BufReader::new(file),
            data_end,
        }
    }
}

impl Iterator for SSTableIterator {
    type Item = (Vec<u8>, Vec<u8>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.reader.stream_position().ok()? >= self.data_end {
            return None;
        }

        // Read key
        let mut len_buf = [0u8; 4];
        self.reader.read_exact(&mut len_buf).ok()?;
        let key_len = u32::from_le_bytes(len_buf) as usize;
        let mut key = vec![0u8; key_len];
        self.reader.read_exact(&mut key).ok()?;

        // Read value
        self.reader.read_exact(&mut len_buf).ok()?;
        let value_len = u32::from_le_bytes(len_buf) as usize;
        let mut value = vec![0u8; value_len];
        self.reader.read_exact(&mut value).ok()?;

        Some((key, value))
    }
}

/// Builder for creating SSTable files.
pub struct SSTableBuilder {
    path: PathBuf,
    writer: BufWriter<File>,
    index: Vec<(Vec<u8>, u64)>,
    bloom: BloomFilter,
    min_key: Vec<u8>,
    max_key: Vec<u8>,
    current_offset: u64,
}

impl SSTableBuilder {
    /// Creates a new SSTable builder.
    pub fn new<P: AsRef<Path>>(path: P, bloom_fp_rate: f64) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = File::create(&path)?;
        let writer = BufWriter::new(file);

        Ok(SSTableBuilder {
            path,
            writer,
            index: Vec::new(),
            bloom: BloomFilter::new(10000, bloom_fp_rate), // Will resize if needed
            min_key: Vec::new(),
            max_key: Vec::new(),
            current_offset: 0,
        })
    }

    /// Adds a key-value pair (must be in sorted order).
    pub fn add(&mut self, key: &[u8], value: &[u8]) -> io::Result<()> {
        // Track min/max keys
        if self.min_key.is_empty() {
            self.min_key = key.to_vec();
        }
        self.max_key = key.to_vec();

        // Add to bloom filter
        self.bloom.add(key);

        // Record index entry
        self.index.push((key.to_vec(), self.current_offset));

        // Write key
        self.writer.write_all(&(key.len() as u32).to_le_bytes())?;
        self.writer.write_all(key)?;

        // Write value
        self.writer.write_all(&(value.len() as u32).to_le_bytes())?;
        self.writer.write_all(value)?;

        // Update offset
        self.current_offset += 4 + key.len() as u64 + 4 + value.len() as u64;

        Ok(())
    }

    /// Finishes building the SSTable and returns its metadata.
    pub fn finish(mut self) -> io::Result<SSTableMeta> {
        let index_offset = self.current_offset;

        // Write index
        for (key, offset) in &self.index {
            self.writer.write_all(&(key.len() as u32).to_le_bytes())?;
            self.writer.write_all(key)?;
            self.writer.write_all(&offset.to_le_bytes())?;
        }

        let bloom_offset = self.writer.stream_position()?;

        // Write bloom filter
        let bloom_bytes = self.bloom.to_bytes();
        self.writer.write_all(&bloom_bytes)?;

        // Write footer
        let mut footer = [0u8; FOOTER_SIZE];
        footer[0..8].copy_from_slice(&index_offset.to_le_bytes());
        footer[8..16].copy_from_slice(&bloom_offset.to_le_bytes());
        footer[16..20].copy_from_slice(&(self.bloom.num_bits() as u32).to_le_bytes());
        footer[20..24].copy_from_slice(&(self.bloom.num_hashes() as u32).to_le_bytes());
        footer[24..32].copy_from_slice(&MAGIC.to_le_bytes());
        self.writer.write_all(&footer)?;

        self.writer.flush()?;

        let size = self.writer.stream_position()?;

        Ok(SSTableMeta {
            path: self.path,
            min_key: self.min_key,
            max_key: self.max_key,
            bloom: self.bloom,
            size,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_write_and_read() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.sst");

        // Write
        {
            let mut builder = SSTableBuilder::new(&path, 0.01).unwrap();
            builder.add(b"a", b"1").unwrap();
            builder.add(b"b", b"2").unwrap();
            builder.add(b"c", b"3").unwrap();
            builder.finish().unwrap();
        }

        // Read
        {
            let table = SSTable::open(&path).unwrap();
            assert_eq!(table.get(b"a"), Some(b"1".to_vec()));
            assert_eq!(table.get(b"b"), Some(b"2".to_vec()));
            assert_eq!(table.get(b"c"), Some(b"3".to_vec()));
            assert_eq!(table.get(b"d"), None);
        }
    }

    #[test]
    fn test_iteration() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.sst");

        {
            let mut builder = SSTableBuilder::new(&path, 0.01).unwrap();
            builder.add(b"x", b"1").unwrap();
            builder.add(b"y", b"2").unwrap();
            builder.add(b"z", b"3").unwrap();
            builder.finish().unwrap();
        }

        let table = SSTable::open(&path).unwrap();
        let items: Vec<_> = table.iter().collect();

        assert_eq!(items.len(), 3);
        assert_eq!(items[0], (b"x".to_vec(), b"1".to_vec()));
        assert_eq!(items[1], (b"y".to_vec(), b"2".to_vec()));
        assert_eq!(items[2], (b"z".to_vec(), b"3".to_vec()));
    }

    #[test]
    fn test_bloom_filter() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.sst");

        {
            let mut builder = SSTableBuilder::new(&path, 0.01).unwrap();
            builder.add(b"key1", b"value1").unwrap();
            builder.finish().unwrap();
        }

        let table = SSTable::open(&path).unwrap();

        // Should not find non-existent key (bloom filter rejects)
        assert_eq!(table.get(b"nonexistent"), None);
    }
}

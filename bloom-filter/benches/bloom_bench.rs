//! Benchmarks comparing Bloom filter to HashSet

use bloom_filter::BloomFilter;
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use std::collections::HashSet;

fn bench_insert(c: &mut Criterion) {
    let mut group = c.benchmark_group("insert");
    
    for size in [1_000, 10_000, 100_000] {
        group.bench_with_input(BenchmarkId::new("BloomFilter", size), &size, |b, &size| {
            b.iter(|| {
                let mut bloom = BloomFilter::new(size, 0.01);
                for i in 0..size {
                    bloom.insert(black_box(&i));
                }
                bloom
            })
        });
        
        group.bench_with_input(BenchmarkId::new("HashSet", size), &size, |b, &size| {
            b.iter(|| {
                let mut set = HashSet::with_capacity(size);
                for i in 0..size {
                    set.insert(black_box(i));
                }
                set
            })
        });
    }
    
    group.finish();
}

fn bench_contains(c: &mut Criterion) {
    let mut group = c.benchmark_group("contains");
    
    for size in [1_000, 10_000, 100_000] {
        // Pre-populate structures
        let mut bloom = BloomFilter::new(size, 0.01);
        let mut set = HashSet::with_capacity(size);
        
        for i in 0..size {
            bloom.insert(&i);
            set.insert(i);
        }
        
        group.bench_with_input(BenchmarkId::new("BloomFilter", size), &size, |b, &size| {
            b.iter(|| {
                let mut found = 0;
                for i in 0..size {
                    if bloom.contains(black_box(&i)) {
                        found += 1;
                    }
                }
                found
            })
        });
        
        group.bench_with_input(BenchmarkId::new("HashSet", size), &size, |b, &size| {
            b.iter(|| {
                let mut found = 0;
                for i in 0..size {
                    if set.contains(black_box(&i)) {
                        found += 1;
                    }
                }
                found
            })
        });
    }
    
    group.finish();
}

fn bench_memory(c: &mut Criterion) {
    let mut group = c.benchmark_group("memory_usage");
    
    // This isn't really a benchmark, more of a comparison printout
    for size in [10_000, 100_000, 1_000_000] {
        let bloom = BloomFilter::new(size, 0.01);
        let bloom_mem = bloom.memory_usage();
        
        // Estimate HashSet memory: ~48 bytes per entry (usize key + overhead)
        let hashset_mem = size * 48;
        
        println!(
            "\nSize: {} | BloomFilter: {} KB | HashSet (est): {} KB | Ratio: {:.1}x",
            size,
            bloom_mem / 1024,
            hashset_mem / 1024,
            hashset_mem as f64 / bloom_mem as f64
        );
        
        group.bench_with_input(BenchmarkId::new("BloomFilter", size), &size, |b, &size| {
            b.iter(|| BloomFilter::new(black_box(*size), 0.01))
        });
    }
    
    group.finish();
}

criterion_group!(benches, bench_insert, bench_contains, bench_memory);
criterion_main!(benches);

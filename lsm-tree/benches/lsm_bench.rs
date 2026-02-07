//! Benchmarks for LSM Tree

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use lsm_tree::{Config, LsmTree};
use std::collections::BTreeMap;
use tempfile::TempDir;

fn bench_writes(c: &mut Criterion) {
    let mut group = c.benchmark_group("write");

    for size in [1_000, 10_000] {
        group.bench_with_input(BenchmarkId::new("LsmTree", size), &size, |b, &size| {
            b.iter_batched(
                || {
                    let dir = TempDir::new().unwrap();
                    let tree = LsmTree::open_with_config(
                        dir.path(),
                        Config {
                            memtable_size: 1024 * 1024, // 1 MB
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    (tree, dir)
                },
                |(mut tree, _dir)| {
                    for i in 0..size {
                        let key = format!("{:08}", i);
                        tree.put(key.as_bytes(), key.as_bytes()).unwrap();
                    }
                },
                criterion::BatchSize::SmallInput,
            )
        });

        group.bench_with_input(BenchmarkId::new("BTreeMap", size), &size, |b, &size| {
            b.iter(|| {
                let mut map = BTreeMap::new();
                for i in 0..size {
                    let key = format!("{:08}", i);
                    map.insert(black_box(key.clone()), key);
                }
                map
            })
        });
    }

    group.finish();
}

fn bench_reads(c: &mut Criterion) {
    let mut group = c.benchmark_group("read");

    for size in [1_000, 10_000] {
        // Setup
        let dir = TempDir::new().unwrap();
        let mut tree = LsmTree::open_with_config(
            dir.path(),
            Config {
                memtable_size: 1024 * 1024,
                ..Default::default()
            },
        )
        .unwrap();

        let mut btree = BTreeMap::new();

        for i in 0..size {
            let key = format!("{:08}", i);
            tree.put(key.as_bytes(), key.as_bytes()).unwrap();
            btree.insert(key.clone(), key);
        }
        tree.flush().unwrap();

        let keys: Vec<String> = (0..size).map(|i| format!("{:08}", i)).collect();

        group.bench_with_input(BenchmarkId::new("LsmTree", size), &keys, |b, keys| {
            b.iter(|| {
                let mut found = 0;
                for key in keys {
                    if tree.get(black_box(key.as_bytes())).unwrap().is_some() {
                        found += 1;
                    }
                }
                found
            })
        });

        group.bench_with_input(BenchmarkId::new("BTreeMap", size), &keys, |b, keys| {
            b.iter(|| {
                let mut found = 0;
                for key in keys {
                    if btree.get(black_box(key)).is_some() {
                        found += 1;
                    }
                }
                found
            })
        });
    }

    group.finish();
}

fn bench_mixed_workload(c: &mut Criterion) {
    let mut group = c.benchmark_group("mixed_workload");

    // 80% reads, 20% writes
    let ops = 10_000;
    let write_ratio = 0.2;

    group.bench_function("LsmTree", |b| {
        b.iter_batched(
            || {
                let dir = TempDir::new().unwrap();
                let mut tree = LsmTree::open(dir.path()).unwrap();
                // Pre-populate
                for i in 0..1000 {
                    let key = format!("{:08}", i);
                    tree.put(key.as_bytes(), key.as_bytes()).unwrap();
                }
                (tree, dir)
            },
            |(mut tree, _dir)| {
                for i in 0..ops {
                    let key = format!("{:08}", i % 1000);
                    if (i as f64 / ops as f64) < write_ratio {
                        tree.put(key.as_bytes(), key.as_bytes()).unwrap();
                    } else {
                        black_box(tree.get(key.as_bytes()).unwrap());
                    }
                }
            },
            criterion::BatchSize::SmallInput,
        )
    });

    group.bench_function("BTreeMap", |b| {
        b.iter_batched(
            || {
                let mut map = BTreeMap::new();
                for i in 0..1000 {
                    let key = format!("{:08}", i);
                    map.insert(key.clone(), key);
                }
                map
            },
            |mut map| {
                for i in 0..ops {
                    let key = format!("{:08}", i % 1000);
                    if (i as f64 / ops as f64) < write_ratio {
                        map.insert(key.clone(), key);
                    } else {
                        black_box(map.get(&key));
                    }
                }
            },
            criterion::BatchSize::SmallInput,
        )
    });

    group.finish();
}

criterion_group!(benches, bench_writes, bench_reads, bench_mixed_workload);
criterion_main!(benches);

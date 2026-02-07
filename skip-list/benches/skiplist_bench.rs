//! Benchmarks comparing Skip List to BTreeMap

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use rand::prelude::*;
use skip_list::SkipList;
use std::collections::BTreeMap;

fn bench_insert(c: &mut Criterion) {
    let mut group = c.benchmark_group("insert");

    for size in [1_000, 10_000, 100_000] {
        // Generate random keys
        let mut rng = StdRng::seed_from_u64(42);
        let keys: Vec<u64> = (0..size).map(|_| rng.gen()).collect();

        group.bench_with_input(BenchmarkId::new("SkipList", size), &keys, |b, keys| {
            b.iter(|| {
                let mut list = SkipList::new();
                for &k in keys {
                    list.insert(black_box(k), k);
                }
                list
            })
        });

        group.bench_with_input(BenchmarkId::new("BTreeMap", size), &keys, |b, keys| {
            b.iter(|| {
                let mut map = BTreeMap::new();
                for &k in keys {
                    map.insert(black_box(k), k);
                }
                map
            })
        });
    }

    group.finish();
}

fn bench_lookup(c: &mut Criterion) {
    let mut group = c.benchmark_group("lookup");

    for size in [1_000, 10_000, 100_000] {
        let mut rng = StdRng::seed_from_u64(42);
        let keys: Vec<u64> = (0..size).map(|_| rng.gen()).collect();

        // Pre-populate
        let mut list = SkipList::new();
        let mut map = BTreeMap::new();
        for &k in &keys {
            list.insert(k, k);
            map.insert(k, k);
        }

        group.bench_with_input(BenchmarkId::new("SkipList", size), &keys, |b, keys| {
            b.iter(|| {
                let mut found = 0u64;
                for k in keys {
                    if list.get(black_box(k)).is_some() {
                        found += 1;
                    }
                }
                found
            })
        });

        group.bench_with_input(BenchmarkId::new("BTreeMap", size), &keys, |b, keys| {
            b.iter(|| {
                let mut found = 0u64;
                for k in keys {
                    if map.get(black_box(k)).is_some() {
                        found += 1;
                    }
                }
                found
            })
        });
    }

    group.finish();
}

fn bench_iteration(c: &mut Criterion) {
    let mut group = c.benchmark_group("iteration");

    for size in [1_000, 10_000, 100_000] {
        let mut rng = StdRng::seed_from_u64(42);
        let keys: Vec<u64> = (0..size).map(|_| rng.gen()).collect();

        let mut list = SkipList::new();
        let mut map = BTreeMap::new();
        for &k in &keys {
            list.insert(k, k);
            map.insert(k, k);
        }

        group.bench_with_input(BenchmarkId::new("SkipList", size), &size, |b, _| {
            b.iter(|| {
                let sum: u64 = list.iter().map(|(_, v)| v).sum();
                black_box(sum)
            })
        });

        group.bench_with_input(BenchmarkId::new("BTreeMap", size), &size, |b, _| {
            b.iter(|| {
                let sum: u64 = map.values().sum();
                black_box(sum)
            })
        });
    }

    group.finish();
}

fn bench_remove(c: &mut Criterion) {
    let mut group = c.benchmark_group("remove");

    for size in [1_000, 10_000] {
        let mut rng = StdRng::seed_from_u64(42);
        let keys: Vec<u64> = (0..size).map(|_| rng.gen()).collect();

        group.bench_with_input(BenchmarkId::new("SkipList", size), &keys, |b, keys| {
            b.iter_batched(
                || {
                    let mut list = SkipList::new();
                    for &k in keys {
                        list.insert(k, k);
                    }
                    list
                },
                |mut list| {
                    for k in keys {
                        list.remove(black_box(k));
                    }
                },
                criterion::BatchSize::SmallInput,
            )
        });

        group.bench_with_input(BenchmarkId::new("BTreeMap", size), &keys, |b, keys| {
            b.iter_batched(
                || {
                    let mut map = BTreeMap::new();
                    for &k in keys {
                        map.insert(k, k);
                    }
                    map
                },
                |mut map| {
                    for k in keys {
                        map.remove(black_box(k));
                    }
                },
                criterion::BatchSize::SmallInput,
            )
        });
    }

    group.finish();
}

criterion_group!(benches, bench_insert, bench_lookup, bench_iteration, bench_remove);
criterion_main!(benches);

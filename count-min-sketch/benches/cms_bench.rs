//! Benchmarks comparing Count-Min Sketch to HashMap

use count_min_sketch::CountMinSketch;
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use std::collections::HashMap;

fn bench_add(c: &mut Criterion) {
    let mut group = c.benchmark_group("add");

    for size in [10_000, 100_000, 1_000_000] {
        group.bench_with_input(
            BenchmarkId::new("CountMinSketch", size),
            &size,
            |b, &size| {
                b.iter(|| {
                    let mut cms = CountMinSketch::new(0.01, 0.01);
                    for i in 0..size {
                        cms.add(black_box(&i));
                    }
                    cms
                })
            },
        );

        group.bench_with_input(BenchmarkId::new("HashMap", size), &size, |b, &size| {
            b.iter(|| {
                let mut map: HashMap<i32, u32> = HashMap::new();
                for i in 0..size {
                    *map.entry(black_box(i)).or_insert(0) += 1;
                }
                map
            })
        });
    }

    group.finish();
}

fn bench_query(c: &mut Criterion) {
    let mut group = c.benchmark_group("query");

    for size in [10_000, 100_000] {
        // Pre-populate
        let mut cms = CountMinSketch::new(0.01, 0.01);
        let mut map: HashMap<i32, u32> = HashMap::new();

        for i in 0..size {
            cms.add(&i);
            *map.entry(i).or_insert(0) += 1;
        }

        group.bench_with_input(
            BenchmarkId::new("CountMinSketch", size),
            &size,
            |b, &size| {
                b.iter(|| {
                    let mut sum = 0u64;
                    for i in 0..size {
                        sum += cms.estimate(black_box(&i)) as u64;
                    }
                    sum
                })
            },
        );

        group.bench_with_input(BenchmarkId::new("HashMap", size), &size, |b, &size| {
            b.iter(|| {
                let mut sum = 0u64;
                for i in 0..size {
                    sum += *map.get(black_box(&i)).unwrap_or(&0) as u64;
                }
                sum
            })
        });
    }

    group.finish();
}

fn bench_memory(c: &mut Criterion) {
    println!("\n=== Memory Usage Comparison ===\n");

    for size in [10_000, 100_000, 1_000_000] {
        let cms = CountMinSketch::new(0.01, 0.01);
        let cms_mem = cms.memory_usage();

        // Estimate HashMap memory (very rough)
        // Each entry: key (4 bytes) + value (4 bytes) + overhead (~40 bytes)
        let hashmap_mem = size * 48;

        println!(
            "Items: {:>10} | CMS: {:>8} bytes | HashMap (est): {:>12} bytes | Ratio: {:>6.1}x",
            size,
            cms_mem,
            hashmap_mem,
            hashmap_mem as f64 / cms_mem as f64
        );
    }

    // Dummy benchmark
    let mut group = c.benchmark_group("memory_comparison");
    group.bench_function("see_stdout", |b| b.iter(|| black_box(1)));
    group.finish();
}

fn bench_accuracy(c: &mut Criterion) {
    println!("\n=== Accuracy Analysis ===\n");

    for epsilon in [0.1, 0.01, 0.001] {
        let mut cms = CountMinSketch::new(epsilon, 0.01);

        let n = 100_000;
        // Add items with Zipf-like distribution
        for i in 0..n {
            let item = (i as f64).sqrt() as i32; // Heavy on small numbers
            cms.add(&item);
        }

        // Measure error for top items
        let mut total_error = 0u64;
        let mut max_error = 0u32;
        let test_items = 1000;

        for i in 0..test_items {
            let true_count = (0..n).filter(|&j| (j as f64).sqrt() as i32 == i).count() as u32;
            let estimate = cms.estimate(&i);
            let error = estimate.saturating_sub(true_count);

            total_error += error as u64;
            max_error = max_error.max(error);
        }

        println!(
            "Epsilon: {:.3} | Avg Error: {:>6.1} | Max Error: {:>6} | Memory: {:>8} bytes",
            epsilon,
            total_error as f64 / test_items as f64,
            max_error,
            cms.memory_usage()
        );
    }

    // Dummy benchmark
    let mut group = c.benchmark_group("accuracy_analysis");
    group.bench_function("see_stdout", |b| b.iter(|| black_box(1)));
    group.finish();
}

fn bench_conservative_update(c: &mut Criterion) {
    let mut group = c.benchmark_group("conservative_vs_standard");

    let size = 100_000;

    group.bench_function("standard", |b| {
        b.iter(|| {
            let mut cms = CountMinSketch::new(0.01, 0.01);
            for i in 0..size {
                cms.add(black_box(&i));
            }
            cms
        })
    });

    group.bench_function("conservative", |b| {
        b.iter(|| {
            let mut cms = CountMinSketch::new(0.01, 0.01).with_conservative_update();
            for i in 0..size {
                cms.add(black_box(&i));
            }
            cms
        })
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_add,
    bench_query,
    bench_memory,
    bench_accuracy,
    bench_conservative_update
);
criterion_main!(benches);

//! Benchmarks comparing consistent hashing to modular hashing

use consistent_hashing::HashRing;
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Simple modular hashing for comparison
fn modular_hash(key: &str, num_servers: usize) -> usize {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    (hasher.finish() as usize) % num_servers
}

fn bench_lookup(c: &mut Criterion) {
    let mut group = c.benchmark_group("lookup");

    for num_servers in [3, 10, 100] {
        // Setup consistent hash ring
        let servers: Vec<String> = (0..num_servers).map(|i| format!("server{}", i)).collect();
        let ring = HashRing::from_nodes(servers.clone());

        // Generate test keys
        let keys: Vec<String> = (0..1000).map(|i| format!("key_{}", i)).collect();

        group.bench_with_input(
            BenchmarkId::new("ConsistentHash", num_servers),
            &keys,
            |b, keys| {
                b.iter(|| {
                    for key in keys {
                        black_box(ring.get_node(key));
                    }
                })
            },
        );

        group.bench_with_input(
            BenchmarkId::new("ModularHash", num_servers),
            &keys,
            |b, keys| {
                b.iter(|| {
                    for key in keys {
                        black_box(modular_hash(key, num_servers));
                    }
                })
            },
        );
    }

    group.finish();
}

fn bench_add_node(c: &mut Criterion) {
    let mut group = c.benchmark_group("add_node");

    for num_servers in [10, 50, 100] {
        group.bench_with_input(
            BenchmarkId::new("ConsistentHash", num_servers),
            &num_servers,
            |b, &num_servers| {
                b.iter(|| {
                    let mut ring = HashRing::new();
                    for i in 0..num_servers {
                        ring.add_node(format!("server{}", i));
                    }
                    ring
                })
            },
        );
    }

    group.finish();
}

fn bench_remapping_impact(c: &mut Criterion) {
    println!("\n=== Remapping Impact Analysis ===\n");

    for num_servers in [3, 10, 100] {
        // Consistent hashing
        let servers: Vec<String> = (0..num_servers).map(|i| format!("server{}", i)).collect();
        let mut ring = HashRing::from_nodes(servers);

        let test_keys: Vec<String> = (0..10000).map(|i| format!("key_{}", i)).collect();

        // Record before adding new server
        let before: Vec<_> = test_keys
            .iter()
            .filter_map(|k| ring.get_node(k).map(|s| s as *const String))
            .collect();

        ring.add_node(format!("server{}", num_servers));

        let mut ch_remapped = 0;
        for (i, key) in test_keys.iter().enumerate() {
            if let Some(s) = ring.get_node(key) {
                if (s as *const String) != before[i] {
                    ch_remapped += 1;
                }
            }
        }

        // Modular hashing
        let mut mod_remapped = 0;
        for key in &test_keys {
            let before = modular_hash(key, num_servers);
            let after = modular_hash(key, num_servers + 1);
            if before != after {
                mod_remapped += 1;
            }
        }

        println!(
            "Servers: {} -> {}\n  Consistent Hash: {:.1}% remapped\n  Modular Hash: {:.1}% remapped\n",
            num_servers,
            num_servers + 1,
            ch_remapped as f64 / test_keys.len() as f64 * 100.0,
            mod_remapped as f64 / test_keys.len() as f64 * 100.0
        );
    }

    // Dummy benchmark to show results
    let mut group = c.benchmark_group("remapping_analysis");
    group.bench_function("see_stdout_for_results", |b| b.iter(|| black_box(1)));
    group.finish();
}

fn bench_distribution_uniformity(c: &mut Criterion) {
    println!("\n=== Distribution Uniformity ===\n");

    for num_servers in [3, 10] {
        let servers: Vec<String> = (0..num_servers).map(|i| format!("server{}", i)).collect();
        let ring = HashRing::from_nodes(servers);

        let mut counts = vec![0usize; num_servers];
        for i in 0..10000 {
            let key = format!("key_{}", i);
            if let Some(server) = ring.get_node(&key) {
                let idx: usize = server[6..].parse().unwrap();
                counts[idx] += 1;
            }
        }

        let expected = 10000.0 / num_servers as f64;
        let variance: f64 = counts
            .iter()
            .map(|&c| (c as f64 - expected).powi(2))
            .sum::<f64>()
            / num_servers as f64;
        let std_dev = variance.sqrt();
        let cv = std_dev / expected * 100.0;

        println!(
            "Servers: {}\n  Expected per server: {:.0}\n  Std Dev: {:.1}\n  Coefficient of Variation: {:.1}%\n",
            num_servers, expected, std_dev, cv
        );
    }

    let mut group = c.benchmark_group("distribution_analysis");
    group.bench_function("see_stdout_for_results", |b| b.iter(|| black_box(1)));
    group.finish();
}

criterion_group!(
    benches,
    bench_lookup,
    bench_add_node,
    bench_remapping_impact,
    bench_distribution_uniformity
);
criterion_main!(benches);

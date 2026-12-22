use std::fs;

use criterion::{Criterion, criterion_group, criterion_main};
use plcpak_core::cancel::CancelToken;
use plcpak_core::config::CompressConfig;
use plcpak_core::samples::AdSamples;
use plcpak_core::scan::scan;
use plcpak_core::store::Store;

fn bench_scan(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let samples_dir = dir.path().join("AD-Samples");
    fs::create_dir_all(&samples_dir).unwrap();
    fs::write(samples_dir.join("广告.txt"), vec![1u8; 64 * 1024]).unwrap();
    let game = dir.path().join("game");
    for i in 0..3000 {
        let sub = game.join(format!("d{}", i % 50));
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join(format!("f{i}.dat")), [i as u8; 256]).unwrap();
        if i % 30 == 0 {
            fs::write(sub.join("广告.txt"), vec![1u8; 64 * 1024]).unwrap();
        }
    }
    let samples = AdSamples::load(&samples_dir, None).unwrap();
    let config = CompressConfig::default();
    let cancel = CancelToken::new();

    c.bench_function("scan_3000_no_cache", |b| {
        b.iter(|| scan(&game, Some(&samples), &config, None, &cancel).unwrap())
    });
    let mut store = Store::open_in_memory().unwrap();
    scan(&game, Some(&samples), &config, Some(&mut store), &cancel).unwrap();
    c.bench_function("scan_3000_warm_cache", |b| {
        b.iter(|| scan(&game, Some(&samples), &config, Some(&mut store), &cancel).unwrap())
    });
}

criterion_group!(benches, bench_scan);
criterion_main!(benches);

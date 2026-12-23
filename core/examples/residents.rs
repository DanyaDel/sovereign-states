use sovereign_core::{
    save::Save,
    sim::{Config, Sim},
    wire::{Presence, presence::Event},
};
use std::{path::Path, time::Instant};
fn memory(k: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find(|line| line.starts_with(k))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n = args[1].parse::<usize>().unwrap();
    let dir = Path::new(&args[2]);
    let mut save = Save::open(dir).unwrap();
    assert!(!save.exists());
    let mut s = Sim::new(
        Config {
            population: 0,
            towns: 0,
            nations: 0,
            ..Default::default()
        },
        "test".into(),
    )
    .unwrap();
    let mut v = Presence {
        dim: "minecraft:overworld".into(),
        health: 20.,
        job: "minecraft:farmer".into(),
        ..Default::default()
    };
    let t = Instant::now();
    for i in 0..n {
        v.uuid = format!("00000000-1111-2222-3333-{i:012x}");
        s.observe_person(&v).unwrap();
    }
    let gen_us = t.elapsed().as_micros();
    let t = Instant::now();
    v.event = Event::Unload.into();
    for i in 0..n {
        v.uuid = format!("00000000-1111-2222-3333-{i:012x}");
        assert_eq!(s.observe_person(&v).unwrap().0.lod, 2);
    }
    let unload_ns = t.elapsed().as_nanos() / n as u128;
    let mut times = vec![];
    for _ in 0..100 {
        let t = Instant::now();
        assert!(s.advance(20, 1, false).unwrap());
        times.push(t.elapsed().as_nanos());
    }
    times.sort_unstable();
    assert_eq!(s.registry.len(), n);
    let rss = memory("VmRSS");
    let t = Instant::now();
    let error = save.commit(&s).err();
    let save_ms = t.elapsed().as_millis();
    let bytes = dir
        .join("state")
        .metadata()
        .map(|m| m.len())
        .unwrap_or_default();
    drop(s);
    let t = Instant::now();
    if error.is_none() {
        let loaded = save.load().unwrap();
        assert_eq!(loaded.registry.len(), n);
    }
    let load_ms = t.elapsed().as_millis();
    println!(
        "{}",
        serde_json::json!({"n":n,"rss_kib":rss,"peak_kib":memory("VmHWM"),"step_ns":[times[49],times[94],times[98]],"generate_us":gen_us,"unload_ns":unload_ns,"bytes":bytes,"save_ms":save_ms,"load_ms":load_ms,"error":error})
    );
}

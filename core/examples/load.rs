use serde_json::json;
use sovereign_core::{
    save::Save,
    sim::{Config, Sim},
};
use std::{fs, path::Path, time::Instant};

fn mem(key: &str) -> u64 {
    fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find(|line| line.starts_with(key))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}
fn measure(s: &mut Sim, delta: u64, count: usize) -> [u128; 3] {
    let mut times = Vec::with_capacity(count);
    for _ in 0..count {
        let start = Instant::now();
        assert!(s.advance(delta, 128, false).unwrap());
        times.push(start.elapsed().as_nanos());
    }
    times.sort_unstable();
    [50, 95, 99].map(|p| times[(count * p).div_ceil(100) - 1])
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if matches!(args[1].as_str(), "years" | "soak") {
        let mut s = Sim::new(
            Config {
                period: if args[1] == "soak" { 20 } else { 24000 },
                ..Default::default()
            },
            "years".into(),
        )
        .unwrap();
        let start = Instant::now();
        for day in 1..=36500 {
            assert!(s.advance(24000, 2048, false).unwrap());
            if [365, 3650, 18250, 36500].contains(&day) {
                s.validate().unwrap();
                println!(
                    "{}",
                    json!({"years":day/365,"elapsed_ms":start.elapsed().as_millis(),"rss_kib":mem("VmRSS:"),"stats":s.stats()})
                );
            }
        }
        return;
    }
    let population = args[1].parse().unwrap();
    let path = Path::new(&args[2]);
    let mut save = Save::open(path).unwrap();
    assert!(!save.exists());
    let start = Instant::now();
    let mut s = Sim::new(
        Config {
            population,
            ..Default::default()
        },
        "load".into(),
    )
    .unwrap();
    let generate = start.elapsed().as_micros();
    s.validate().unwrap();
    assert!(s.advance(200, 128, false).unwrap());
    let single = measure(&mut s, 1, 2000);
    let active = measure(&mut s, 20, 500);
    let rss = mem("VmRSS:");
    let start = Instant::now();
    save.commit(&s).unwrap();
    let write = start.elapsed().as_micros();
    let expected = s.stats();
    let checksum = crc32fast::hash(&serde_json::to_vec(&s.snapshot()).unwrap());
    drop(s);
    let start = Instant::now();
    let s = save.load().unwrap();
    let load = start.elapsed().as_micros();
    assert_eq!(expected, s.stats());
    assert_eq!(
        checksum,
        crc32fast::hash(&serde_json::to_vec(&s.snapshot()).unwrap())
    );
    println!(
        "{}",
        json!({"n":population,"generate_us":generate,"single_ns":single,"period_ns":active,"rss_kib":rss,"peak_kib":mem("VmHWM:"),"save_us":write,"load_us":load,"bytes":path.join("state").metadata().unwrap().len(),"crc":checksum})
    );
}

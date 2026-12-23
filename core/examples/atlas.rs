use sovereign_core::territory::Atlas;
use std::time::Instant;

fn main() {
    let d = "minecraft:overworld";
    let mut a = Atlas::default();
    let mut previous = 0;
    for n in [1000, 10000, 100000, 1000000] {
        let start = Instant::now();
        for i in previous..n {
            a.edit(d, i / 1000, i % 1000).unwrap().terrain = 1;
        }
        let insert = start.elapsed().as_nanos() / (n - previous) as u128;
        previous = n;
        let start = Instant::now();
        for i in 0..n {
            let j = (i as i64 * 7919 % n as i64) as i32;
            assert_eq!(
                std::hint::black_box(a.cell(d, j / 1000, j % 1000))
                    .unwrap()
                    .terrain,
                1
            );
        }
        let lookup = start.elapsed().as_nanos() / n as u128;
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        println!(
            "{n} {insert} {lookup} {}",
            status.lines().find(|s| s.starts_with("VmRSS")).unwrap()
        );
    }
}

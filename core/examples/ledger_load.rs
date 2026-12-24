use sovereign_core::ledger::{Account::Citizen, Account::Issuer, Ledger, Order};
use std::time::Instant;
fn main() {
    let n: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let dir = std::env::temp_dir().join(format!("ledger-load-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut l = Ledger::default();
    let mut write = 0;
    let mut run = 0;
    for start in (0..n).step_by(50000) {
        let t = Instant::now();
        for i in start..(start + 50000).min(n) {
            let from = if i == 0 {
                Issuer
            } else {
                Citizen(1 + (i - 1) % 10000)
            };
            l.post(
                i,
                Order {
                    id: i + 1,
                    currency: 1,
                    from,
                    to: Citizen(1 + i % 10000),
                    amount: 1,
                    reason: "transfer".into(),
                },
            )
            .unwrap();
        }
        run += t.elapsed().as_micros();
        let t = Instant::now();
        l.archive(&dir).unwrap();
        write += t.elapsed().as_micros();
    }
    let t = Instant::now();
    let path = dir.join("ledger");
    let f = std::fs::File::create(&path).unwrap();
    let mut w = std::io::BufWriter::new(f);
    serde_json::to_writer(&mut w, &l).unwrap();
    w.into_inner().unwrap().sync_all().unwrap();
    write += t.elapsed().as_micros();
    drop(l);
    let t = Instant::now();
    let mut r: Ledger = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    r.restore(&dir).unwrap();
    r.audit(n).unwrap();
    assert_eq!(r.balance(Issuer), 1);
    assert_eq!(r.balance(Citizen(1 + (n - 1) % 10000)), 1);
    let load = t.elapsed().as_micros();
    let bytes: u64 = dir
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    println!(
        "{n} {run} {write} {load} {bytes} {}",
        status.lines().find(|s| s.starts_with("VmHWM")).unwrap()
    );
    if std::env::args().nth(2).as_deref() == Some("--zstd") {
        let mut files: Vec<_> = dir
            .read_dir()
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for level in ["-1", "-3", "-9"] {
            let (mut raw, mut compressed, mut encode, mut decode) = (0, 0, 0, 0);
            for file in &files {
                let out = file.with_extension("zst");
                let t = Instant::now();
                assert!(
                    std::process::Command::new("zstd")
                        .args(["-q", "-T1", level, "-o"])
                        .arg(&out)
                        .arg(file)
                        .status()
                        .unwrap()
                        .success()
                );
                encode += t.elapsed().as_micros();
                let t = Instant::now();
                let data = std::process::Command::new("zstd")
                    .arg("-dc")
                    .arg(&out)
                    .output()
                    .unwrap();
                decode += t.elapsed().as_micros();
                assert!(data.status.success());
                assert_eq!(std::fs::read(file).unwrap(), data.stdout);
                raw += data.stdout.len();
                compressed += out.metadata().unwrap().len();
                std::fs::remove_file(out).unwrap();
            }
            println!("{level} {raw} {compressed} {encode} {decode}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

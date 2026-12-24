//! Synthetic local order load. No Minecraft inventories or physical pathfinding.
use sovereign_core::{
    ledger::{Account, BASE, Order},
    market::{Line, Plan, Quote},
    save::Save,
    sim::{Config, Sim},
};
use std::{env, fs, hint::black_box, time::Instant};
fn memory(key: &str) -> u64 {
    fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find(|l| l.starts_with(key))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}
fn measure(mut f: impl FnMut()) -> [u128; 3] {
    let mut samples = Vec::with_capacity(500);
    for _ in 0..500 {
        let now = Instant::now();
        f();
        samples.push(now.elapsed().as_nanos());
    }
    samples.sort_unstable();
    [249, 474, 494].map(|i| samples[i])
}
fn main() {
    let population = env::args().nth(1).unwrap().parse().unwrap();
    let dir = env::temp_dir().join(format!("economy-{}-{population}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut save = Save::open(&dir).unwrap();
    let mut s = Sim::new(
        Config {
            population,
            ..Default::default()
        },
        "headless".into(),
    )
    .unwrap();
    let owner = Account::Citizen(s.first().0.0);
    let firm = s
        .found_company(owner, 10, "Mill", "11111111-2222-3333-4444-555555555555")
        .unwrap();
    let product = "minecraft:gravel";
    let mut buyer = owner;
    for i in 1..=128 {
        let uuid = format!("11111111-2222-3333-4444-{i:012}");
        buyer = Account::Player(s.register(&uuid).unwrap().0);
        s.meta
            .ledger
            .post(
                0,
                Order {
                    id: i,
                    currency: BASE,
                    from: Account::Issuer,
                    to: buyer,
                    amount: 50,
                    reason: "seed".into(),
                },
            )
            .unwrap();
        s.quote(
            10,
            product,
            Quote {
                owner: buyer,
                units: 1,
                limit: 10,
                expires: 1000,
                cost: None,
            },
            0,
        )
        .unwrap();
    }
    let quote = measure(|| {
        s.quote(
            10,
            product,
            Quote {
                owner: buyer,
                units: 1,
                limit: 10,
                expires: 1000,
                cost: None,
            },
            0,
        )
        .unwrap()
    });
    let line = Line {
        product,
        stock: 1,
        raw: 0,
        capacity: 1,
        available_workers: 1,
        wage: 3,
        unit_cost: 3,
    };
    let plan = measure(|| assert_eq!(black_box(s.plan_line(firm, line).unwrap()), Plan::Sell(1)));
    let step = measure(|| assert!(s.advance(20, 128, false).unwrap()));
    let rss = memory("VmRSS:");
    let start = Instant::now();
    save.commit(&s).unwrap();
    let write = start.elapsed().as_micros();
    drop(s);
    let start = Instant::now();
    let restored = save.load().unwrap();
    let read = start.elapsed().as_micros();
    assert_eq!(restored.meta.ledger.balance(buyer), 50);
    println!(
        "{}",
        serde_json::json!({"n":population,"quote_ns":quote,"decision_ns":plan,"step_ns":step,"rss_kib":rss,"peak_kib":memory("VmHWM:"),"save_us":write,"load_us":read,"bytes":fs::metadata(dir.join("state")).unwrap().len()})
    );
}

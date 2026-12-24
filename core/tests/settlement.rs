use sovereign_core::{
    ledger::{Account, Order},
    property::Asset,
    save::Save,
    sim::Sim,
    trade::{Phase, Receipt, Terms},
};
use std::{fs, process::Command};

#[test]
fn retry_boundary() {
    let dir = std::env::temp_dir().join(format!("trade-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let (c, n) = s.first();
    let seller = Account::Nation(n.0);
    let buyer = Account::Citizen(c.0);
    let title = s.register_title(Asset::Warehouse(1), seller).unwrap();
    s.meta
        .ledger
        .post(
            0,
            Order {
                id: 1,
                currency: 1,
                from: Account::Issuer,
                to: buyer,
                amount: 50,
                reason: "seed".into(),
            },
        )
        .unwrap();
    let terms = Terms {
        id: 1,
        buyer,
        seller,
        title,
        warehouse: 1,
        slot: 0,
        product: "minecraft:wheat".into(),
        quantity: 1,
        price: 20,
    };
    fs::write(dir.join("terms"), serde_json::to_vec(&terms).unwrap()).unwrap();
    Save::open(&dir).unwrap().commit(&s).unwrap();
    for (i, phase) in [
        Phase::Funded,
        Phase::Reserved,
        Phase::Dispatched,
        Phase::Settled(2),
    ]
    .into_iter()
    .enumerate()
    {
        for boundary in ["before", "after", "after"] {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "writer", "--nocapture"])
                .env("TRADE_FIXTURE", &dir)
                .env("STEP", i.to_string())
                .env("BOUNDARY", boundary)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            use std::io::{BufRead, BufReader};
            let mut pipe = BufReader::new(child.stdout.take().unwrap());
            let mut line = String::new();
            while !line.contains("FAULT_POINT") {
                assert_ne!(pipe.read_line(&mut line).unwrap(), 0);
            }
            child.kill().unwrap();
            assert!(!child.wait().unwrap().success());
            let restored = Save::open(&dir).unwrap().load().unwrap();
            if boundary == "after" {
                assert_eq!(restored.meta.trades.get(1).unwrap().phase, phase);
            }
            let paid = i == 3 && boundary == "after";
            assert_eq!(
                restored.meta.ledger.balance(seller),
                if paid { 20 } else { 0 }
            );
            assert_eq!(
                restored.meta.ledger.balance(buyer),
                if paid { 30 } else { 50 }
            );
            restored.validate().unwrap();
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn writer() {
    let Ok(path) = std::env::var("TRADE_FIXTURE") else {
        return;
    };
    let dir = std::path::Path::new(&path);
    assert_eq!(dir.parent(), Some(std::env::temp_dir().as_path()));
    assert!(
        dir.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("trade-test-")
    );
    let terms: Terms = serde_json::from_slice(&fs::read(dir.join("terms")).unwrap()).unwrap();
    let mut db = Save::open(dir).unwrap();
    let mut s = db.load().unwrap();
    match std::env::var("STEP").unwrap().as_str() {
        "0" => s.fund(terms.buyer, terms),
        "1" => s.receipt(&terms, Receipt::Locked),
        "2" => s.receipt(&terms, Receipt::Pickup),
        "3" => s.receipt(&terms, Receipt::Delivered),
        _ => panic!(),
    }
    .unwrap();
    if std::env::var("BOUNDARY").unwrap() == "after" {
        db.checkpoint(&mut s).unwrap();
    }
    println!("FAULT_POINT");
    std::thread::sleep(std::time::Duration::from_secs(10));
}

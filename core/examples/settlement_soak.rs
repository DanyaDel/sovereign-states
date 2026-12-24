//! Synthetic returnable stock. The test owns its own item count, outside Core.
use sovereign_core::{
    ledger::{Account, BASE, Order},
    property::Asset,
    save::Save,
    sim::Sim,
    trade::{Phase, Receipt, Terms},
};
use std::{path::PathBuf, time::Instant};
fn main() {
    let path = PathBuf::from(std::env::args_os().nth(1).unwrap());
    std::fs::create_dir(&path).unwrap();
    let mut save = Save::open(&path).unwrap();
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let buyer = Account::Citizen(s.first().0.0);
    let firm = s
        .found_company(buyer, 10, "Mill", "11111111-2222-3333-4444-555555555555")
        .unwrap();
    let seller = Account::Enterprise(firm);
    let title = s.register_title(Asset::Warehouse(1), seller).unwrap();
    s.meta
        .ledger
        .post(
            0,
            Order {
                id: 1,
                currency: BASE,
                from: Account::Issuer,
                to: buyer,
                amount: 10,
                reason: "seed".into(),
            },
        )
        .unwrap();
    let product = "minecraft:gravel";
    let mut stock = [1u16, 0];
    let start = Instant::now();
    for id in 1..=30000 {
        let t = Terms {
            id,
            buyer,
            seller,
            title,
            warehouse: 1,
            slot: 1,
            product: product.into(),
            quantity: 1,
            price: 10,
        };
        assert_eq!(s.fund(buyer, t.clone()).unwrap(), Phase::Funded);
        s.receipt(&t, Receipt::Locked).unwrap();
        s.receipt(&t, Receipt::Pickup).unwrap();
        assert_eq!(stock, [1, 0]);
        stock[0] -= 1;
        stock[1] += 1;
        for _ in 0..2 {
            assert_eq!(
                s.receipt(&t, Receipt::Delivered).unwrap(),
                Phase::Settled(2 * id)
            );
        }
        assert_eq!(stock, [0, 1]);
        assert_eq!(s.meta.ledger.funds(buyer), [0, 0, 0]);
        s.meta
            .ledger
            .post(
                s.meta.clock.tick,
                Order {
                    id: 2 * id + 1,
                    currency: BASE,
                    from: seller,
                    to: buyer,
                    amount: 10,
                    reason: "return fixture".into(),
                },
            )
            .unwrap();
        stock[1] -= 1;
        stock[0] += 1;
        assert!(s.advance(20, 128, false).unwrap());
        if id % 5000 == 0 {
            save.checkpoint(&mut s).unwrap();
            drop(s);
            s = save.load().unwrap();
            assert_eq!(s.meta.ledger.funds(buyer), [10, 10, 0]);
            assert_eq!(s.meta.ledger.balance(seller), 0);
            let market = s.meta.trades.markets.get(10, product).unwrap();
            assert_eq!((market.volume, market.turnover), (id, u128::from(id) * 10));
            assert_eq!(s.fund(buyer, t).unwrap(), Phase::Settled(id * 2));
        }
    }
    assert_eq!(stock, [1, 0]);
    println!(
        "PASS 30000 deliveries, 60001 postings, 6 reloads, stock {:?}, {} ms",
        stock,
        start.elapsed().as_millis()
    );
}

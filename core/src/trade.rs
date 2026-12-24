//! Single-writer settlement of an observed physical delivery.
//! Commands originate from the server adapter, never directly from a client.
use crate::{
    Result,
    ledger::{Account, Hold, Ledger},
    property::Asset,
    sim::Sim,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terms {
    pub id: u64,
    pub buyer: Account,
    pub seller: Account,
    pub title: u64,
    pub warehouse: u64,
    pub slot: u16,
    pub product: String,
    pub quantity: u16,
    pub price: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Funded,
    Reserved,
    Dispatched,
    Settled(u64),
    Cancelled,
    Review,
    Released,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Deal {
    pub terms: Terms,
    pub phase: Phase,
    pub until: u64,
    pub hold: u64,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Book {
    #[serde(skip)]
    pub markets: crate::market::Markets,
    #[serde(default)]
    stores: BTreeMap<String, (u64, u64)>,
    last: u64,
    records: BTreeMap<u64, Deal>,
    pending: BTreeSet<(u64, u64)>,
    slots: BTreeSet<(u64, u16)>,
}
impl Book {
    pub(crate) fn rebuild_markets(
        &mut self,
        companies: &crate::enterprise::Companies,
    ) -> Result<()> {
        let mut rows = Vec::new();
        for d in self.records.values() {
            if let Phase::Settled(tx) = d.phase {
                if d.terms.quantity == 0 || d.terms.price == 0 {
                    return Err("invalid settled terms".into());
                }
                rows.push((tx, &d.terms));
            }
        }
        rows.sort_unstable_by_key(|r| r.0);
        self.markets = Default::default();
        for (tx, t) in rows {
            self.markets.sale(companies, tx, t);
        }
        Ok(())
    }
    pub fn get(&self, id: u64) -> Result<&Deal> {
        self.records.get(&id).ok_or("unknown trade".into())
    }
    pub fn expire(&mut self, now: u64) {
        while let Some(&(until, id)) = self.pending.first() {
            if until > now {
                break;
            }
            self.pending.remove(&(until, id));
            let d = self.records.get_mut(&id).expect("pending trade");
            self.slots.remove(&(d.terms.warehouse, d.terms.slot));
            d.phase = if d.phase == Phase::Dispatched {
                Phase::Review
            } else {
                Phase::Cancelled
            };
        }
    }
    pub(crate) fn busy(&self, asset: &Asset) -> bool {
        if let Asset::Warehouse(n) = asset {
            self.slots.range((*n, 0)..=(*n, u16::MAX)).next().is_some()
        } else {
            false
        }
    }
    pub fn validate(&self, l: &Ledger) -> Result<()> {
        let mut live = BTreeSet::new();
        let mut slots = BTreeSet::new();
        for (&id, d) in &self.records {
            let t = &d.terms;
            if id != t.id || id > self.last {
                return Err("trade identity".into());
            }
            if matches!(d.phase, Phase::Funded | Phase::Reserved | Phase::Dispatched) {
                let h = l.held(d.hold).ok_or("missing escrow")?;
                if h.owner != t.buyer
                    || h.recipient != t.seller
                    || h.until != d.until
                    || h.amount != t.price
                    || h.purpose != format!("trade {id}")
                {
                    return Err("trade escrow mismatch".into());
                }
                if !slots.insert((t.warehouse, t.slot)) {
                    return Err("duplicate slot claim".into());
                }
                live.insert((d.until, id));
            }
        }
        if live != self.pending || slots != self.slots {
            return Err("trade deadlines".into());
        }
        Ok(())
    }
}
impl Sim {
    pub fn fund(&mut self, actor: Account, t: Terms) -> Result<Phase> {
        if t.buyer != actor || !self.owner_exists(actor) || !self.owner_exists(t.seller) {
            return Err("trade authority".into());
        }
        let now = self.meta.clock.tick;
        let title = self.title(t.title)?;
        if title.asset != Asset::Warehouse(t.warehouse) || !title.can_use(t.seller, now) {
            return Err("warehouse authority".into());
        }
        let book = &mut self.meta.trades;
        if let Some(d) = book.records.get(&t.id) {
            return if d.terms == t {
                Ok(d.phase)
            } else {
                Err("trade conflict".into())
            };
        }
        if book.slots.contains(&(t.warehouse, t.slot)) {
            return Err("slot busy".into());
        }
        if t.id <= book.last
            || t.quantity == 0
            || t.quantity > 64
            || t.slot >= 27
            || t.product.len() > 128
            || !t.product.contains(':')
            || book.records.len() >= 65536
        {
            return Err("invalid or stale terms".into());
        }
        let until = now.checked_add(1200).ok_or("deadline overflow")?;
        let hold = self.meta.ledger.next_hold()?;
        self.meta.ledger.reserve(Hold {
            id: hold,
            owner: actor,
            recipient: t.seller,
            amount: t.price,
            purpose: format!("trade {}", t.id),
            until,
        })?;
        book.slots.insert((t.warehouse, t.slot));
        book.last = t.id;
        book.pending.insert((until, t.id));
        book.records.insert(
            t.id,
            Deal {
                terms: t,
                phase: Phase::Funded,
                until,
                hold,
            },
        );
        Ok(Phase::Funded)
    }
    /// Ambiguous delivery: neither respawn goods nor debit automatically.
    /// The buyer can explicitly pay from available funds, the seller can waive.
    pub fn resolve_trade(&mut self, actor: Account, id: u64, pay: bool) -> Result<Phase> {
        use crate::ledger::{BASE, Order};
        let d = self
            .meta
            .trades
            .records
            .get_mut(&id)
            .ok_or("unknown trade")?;
        let t = &d.terms;
        if d.phase != Phase::Review {
            return Err("not awaiting review".into());
        }
        if pay && actor == t.buyer {
            let tx = self.meta.ledger.next_id()?;
            self.meta.ledger.post(
                self.meta.clock.tick,
                Order {
                    id: tx,
                    currency: BASE,
                    from: actor,
                    to: t.seller,
                    amount: t.price,
                    reason: format!("confirmed delivery {id}"),
                },
            )?;
            d.phase = Phase::Settled(tx);
            self.meta.trades.markets.sale(&self.meta.companies, tx, t);
        } else if !pay && actor == t.seller {
            d.phase = Phase::Released;
        } else {
            return Err("unauthorized resolution".into());
        }
        Ok(d.phase)
    }
    /// Echo the complete terms on each physical receipt. The caller must verify the physical order token.
    pub fn receipt(&mut self, t: &Terms, event: Receipt) -> Result<Phase> {
        use Phase::*;
        let now = self.meta.clock.tick;
        let (book, l) = (&mut self.meta.trades, &mut self.meta.ledger);
        let d = book.records.get_mut(&t.id).ok_or("unknown trade")?;
        if &d.terms != t {
            return Err("receipt mismatch".into());
        }
        if matches!(d.phase, Settled(_) | Cancelled | Review | Released) {
            return Ok(d.phase);
        }
        let next = match (d.phase, event) {
            (Funded, Receipt::Locked) => Reserved,
            (Reserved, Receipt::Pickup) => Dispatched,
            (Reserved, Receipt::Locked) | (Dispatched, Receipt::Pickup) => return Ok(d.phase),
            (Dispatched, Receipt::Delivered) => {
                let tx = l.next_id()?;
                l.capture(now, t.buyer, d.hold, tx)?;
                book.markets.sale(&self.meta.companies, tx, t);
                Settled(tx)
            }
            (_, Receipt::Abort) => {
                l.cancel(t.buyer, d.hold)?;
                if d.phase == Dispatched {
                    Review
                } else {
                    Cancelled
                }
            }
            _ => return Err("out of order receipt".into()),
        };
        if matches!(next, Settled(_) | Cancelled | Review | Released) {
            book.slots.remove(&(t.warehouse, t.slot));
            book.pending.remove(&(d.until, t.id));
        }
        d.phase = next;
        Ok(next)
    }
}
#[derive(Clone, Copy)]
pub enum Receipt {
    Locked,
    Pickup,
    Delivered,
    Abort,
}
#[test]
fn settlement() {
    use crate::ledger::Order;
    use Phase::*;
    use Receipt::*;
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let (c, n) = s.first();
    let buyer = Account::Citizen(c.0);
    let seller = Account::Nation(n.0);
    let title = s.register_title(Asset::Warehouse(4), seller).unwrap();
    s.meta
        .ledger
        .post(
            0,
            Order {
                id: 1,
                currency: 1,
                from: Account::Issuer,
                to: buyer,
                amount: 100,
                reason: "seed".into(),
            },
        )
        .unwrap();
    let mut t = Terms {
        id: 1,
        buyer,
        seller,
        title,
        warehouse: 4,
        slot: 0,
        product: "minecraft:bread".into(),
        quantity: 2,
        price: 20,
    };
    assert!(s.fund(seller, t.clone()).is_err());
    assert_eq!(s.fund(buyer, t.clone()).unwrap(), Funded);
    assert!(s.fund(buyer, Terms { id: 2, ..t.clone() }).is_err());
    assert_eq!(s.meta.ledger.funds(buyer), [100, 80, 20]);
    assert!(s.receipt(&t, Delivered).is_err());
    assert_eq!(s.receipt(&t, Locked).unwrap(), Reserved);
    assert_eq!(s.receipt(&t, Pickup).unwrap(), Dispatched);
    assert_eq!(s.receipt(&t, Delivered).unwrap(), Settled(2));
    assert_eq!(s.receipt(&t, Delivered).unwrap(), Settled(2));
    assert_eq!(s.meta.ledger.balance(seller), 20);
    t.id = 2;
    s.fund(buyer, t.clone()).unwrap();
    assert_eq!(s.receipt(&t, Abort).unwrap(), Cancelled);
    t.id = 3;
    s.fund(buyer, t.clone()).unwrap();
    s.receipt(&t, Locked).unwrap();
    s.receipt(&t, Pickup).unwrap();
    s.advance(1200, 4096, false).unwrap();
    assert_eq!(s.receipt(&t, Delivered).unwrap(), Review);
    assert_eq!(s.meta.ledger.funds(buyer), [80, 80, 0]);
    assert!(s.resolve_trade(seller, 3, true).is_err());
    assert_eq!(s.resolve_trade(buyer, 3, true).unwrap(), Settled(3));
    assert!(s.resolve_trade(buyer, 3, true).is_err());
    assert_eq!(s.meta.ledger.balance(seller), 40);
    s.validate().unwrap();
}

impl Sim {
    // Test-mode counter. Only the authenticated server may attest to a transfer.
    pub fn counter(
        &mut self,
        o: &crate::wire::Order,
        m: &crate::wire::CounterSale,
        online: &[String],
    ) -> Result<String> {
        use crate::wire::counter_sale::Step;
        let step = Step::try_from(m.step).map_err(|_| "invalid counter action")?;
        if !m.operator_creative
            || !online.contains(&o.actor)
            || !crate::sim::uuid(&m.store)
            || m.price == 0
            || m.id == 0
        {
            return Err("counter authorization".into());
        }
        let buyer = Account::Player(self.register(&o.actor)?.0);
        let seller = Account::Citizen(self.registry.get(&m.seller).ok_or("unregistered seller")?.0);
        let (buyer, seller) = match (m.firm, m.slot, m.product.as_str()) {
            (0, 0, "minecraft:wheat") => (buyer, seller),
            (firm, slot, product) if firm != 0 => {
                let company = Account::Enterprise(firm);
                if step == Step::Fund {
                    let e = self.manage(firm, buyer)?;
                    if e.state != crate::enterprise::State::Active
                        || !self.meta.labor.produced(firm, &m.store, seller, &m.product)
                    {
                        return Err("unverified workcell".into());
                    }
                }
                match (slot, product) {
                    (1, "create:wheat_flour") => (buyer, company),
                    (2, "minecraft:bread") => {
                        if step == Step::Fund && !self.wants_food(seller, m.price) {
                            return Err("food offer declined".into());
                        }
                        (seller, company)
                    }
                    _ => return Err("unsupported company stock".into()),
                }
            }
            _ => return Err("unsupported counter".into()),
        };
        let new_store = !self.meta.trades.stores.contains_key(&m.store);
        let store = if let Some(&v) = self.meta.trades.stores.get(&m.store) {
            v
        } else {
            if step != Step::Fund || self.meta.trades.stores.len() >= 65536 {
                return Err("unknown store".into());
            }
            let warehouse = (1u64 << 63) + self.meta.trades.stores.len() as u64;
            let title = self.register_title(Asset::Warehouse(warehouse), seller)?;
            self.meta
                .trades
                .stores
                .insert(m.store.clone(), (warehouse, title));
            (warehouse, title)
        };
        let t = Terms {
            id: m.id,
            buyer,
            seller,
            title: store.1,
            warehouse: store.0,
            slot: m.slot as u16,
            product: m.product.clone(),
            quantity: 1,
            price: m.price,
        };
        let fresh_food = m.slot == 2
            && step == Step::Deliver
            && self
                .meta
                .trades
                .get(t.id)
                .is_ok_and(|d| d.phase == Phase::Dispatched);
        let phase = match step {
            Step::Fund => match self.fund(buyer, t) {
                Ok(p) => p,
                Err(e) => {
                    if new_store {
                        self.meta.trades.stores.remove(&m.store);
                        self.meta.property.undo_registration(store.1);
                    }
                    return Err(e);
                }
            },
            Step::Lock => self.receipt(&t, Receipt::Locked)?,
            Step::Pickup => self.receipt(&t, Receipt::Pickup)?,
            Step::Deliver => self.receipt(&t, Receipt::Delivered)?,
            Step::Abort => self.receipt(&t, Receipt::Abort)?,
        };
        if fresh_food && matches!(phase, Phase::Settled(_)) {
            self.eat_delivered_bread(buyer);
        }
        Ok(format!("Sale {} {phase:?}", m.id))
    }
}

//! Indicative local quotes. Only the physical settlement path can transfer assets.
use crate::{Result, ledger::Account, trade::Terms};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug)]
pub struct Quote {
    pub owner: Account,
    pub units: u16,
    pub limit: u64,
    pub expires: u64,
    // None for a bid, otherwise minimum production cost per unit.
    pub cost: Option<u64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub seller: Account,
    pub units: u16,
    pub unit_price: u64,
}
#[derive(Clone, Default)]
pub struct Market {
    quotes: BTreeMap<Account, Quote>,
    recent: VecDeque<(u64, u64, u16)>, // posting, total price and units
    pub volume: u64,
    pub turnover: u128,
}
impl Market {
    pub fn publish(&mut self, now: u64, q: Quote, observed_stock: u16) -> Result<()> {
        self.quotes.retain(|_, v| v.expires > now);
        if q.owner == Account::Issuer
            || q.units == 0
            || q.units > 64
            || q.limit == 0
            || q.expires <= now
            || q.expires - now > 1200
            || q.cost
                .is_some_and(|cost| cost > q.limit || observed_stock < q.units)
            || (!self.quotes.contains_key(&q.owner) && self.quotes.len() >= 128)
        {
            return Err("invalid or full market".into());
        }
        self.quotes.insert(q.owner, q);
        Ok(())
    }
    pub fn imbalance(&self, now: u64) -> i64 {
        self.quotes
            .values()
            .filter(|v| v.expires > now)
            .map(|v| {
                if v.cost.is_some() {
                    -i64::from(v.units)
                } else {
                    i64::from(v.units)
                }
            })
            .sum()
    }
    // A recommendation is never proof of delivery. Revalidate stock before reserving.
    pub fn suggest(&self, now: u64, buyer: Account, floor: u64, ceiling: u64) -> Option<Match> {
        let bid = self
            .quotes
            .get(&buyer)
            .filter(|q| q.cost.is_none() && q.expires > now)?;
        let ask = self
            .quotes
            .values()
            .filter(|q| q.cost.is_some() && q.expires > now)
            .min_by_key(|q| (q.limit, q.owner))?;
        let pressure = self.imbalance(now).clamp(-10, 10);
        let reference = self
            .recent
            .back()
            .map_or(ask.limit, |&(_, p, n)| p.div_ceil(u64::from(n)));
        let delta = reference.div_ceil(10);
        let lo = ask.limit.max(floor).max(reference.saturating_sub(delta));
        let hi = bid.limit.min(ceiling).min(reference.saturating_add(delta));
        if lo > hi {
            return None;
        }
        let target =
            (u128::from(reference) * (100 + pressure) as u128 / 100).min(u128::from(hi)) as u64;
        let unit_price = target.max(lo);
        let units = bid.units.min(ask.units);
        unit_price.checked_mul(u64::from(units))?;
        Some(Match {
            seller: ask.owner,
            units,
            unit_price,
        })
    }
    fn record(&mut self, tx: u64, t: &Terms) {
        if self.recent.len() == 64 {
            self.recent.pop_front();
        }
        self.recent.push_back((tx, t.price, t.quantity));
        self.turnover += u128::from(t.price);
        self.volume += u64::from(t.quantity);
        self.quotes.remove(&t.buyer);
        self.quotes.remove(&t.seller);
    }
}
#[derive(Default, Clone)]
pub struct Markets(BTreeMap<u64, BTreeMap<String, Market>>);
impl Markets {
    pub fn get(&self, town: u64, product: &str) -> Option<&Market> {
        self.0.get(&town)?.get(product)
    }
    pub(crate) fn sale(&mut self, companies: &crate::enterprise::Companies, tx: u64, t: &Terms) {
        if let Account::Enterprise(id) = t.seller
            && let Ok(e) = companies.get(id)
        {
            self.0
                .entry(e.town)
                .or_default()
                .entry(t.product.clone())
                .or_default()
                .record(tx, t);
        }
    }
}
#[test]
fn competition_shortage_law_and_expiry() {
    let mut m = Market::default();
    let buyer = Account::Citizen(1);
    let ask = Quote {
        owner: Account::Enterprise(2),
        units: 2,
        limit: 100,
        expires: 100,
        cost: Some(90),
    };
    assert!(m.publish(0, ask.clone(), 1).is_err());
    m.publish(0, ask.clone(), 2).unwrap();
    m.publish(
        0,
        Quote {
            owner: Account::Enterprise(3),
            limit: 110,
            ..ask.clone()
        },
        2,
    )
    .unwrap();
    m.publish(
        0,
        Quote {
            owner: buyer,
            cost: None,
            units: 20,
            limit: 120,
            ..ask
        },
        0,
    )
    .unwrap();
    assert_eq!(m.imbalance(0), 16);
    assert_eq!(
        m.suggest(0, buyer, 0, 105),
        Some(Match {
            seller: Account::Enterprise(2),
            units: 2,
            unit_price: 105
        })
    );
    assert!(m.suggest(0, buyer, 0, 99).is_none());
    assert!(m.suggest(100, buyer, 0, 200).is_none());
}

impl crate::sim::Sim {
    pub fn quote(&mut self, town: u64, product: &str, q: Quote, stock: u16) -> Result<()> {
        if !self.owner_exists(q.owner)
            || !self.owner_exists(Account::Municipality(town))
            || !product.contains(':')
            || product.len() > 128
        {
            return Err("unknown market participant or product".into());
        }
        if q.cost.is_none()
            && q.limit
                .checked_mul(u64::from(q.units))
                .is_none_or(|v| v > self.meta.ledger.funds(q.owner)[1])
        {
            return Err("unfunded bid".into());
        }
        let local = self.meta.trades.markets.0.entry(town).or_default();
        if let Some(m) = local.get_mut(product) {
            return m.publish(self.meta.clock.tick, q, stock);
        }
        if local.len() >= 256 {
            return Err("local catalogue full".into());
        }
        let mut m = Market::default();
        m.publish(self.meta.clock.tick, q, stock)?;
        local.insert(product.into(), m);
        Ok(())
    }
}
#[test]
fn remote_buyer_needs_delivery() {
    use crate::{ledger::Order, property::Asset, sim::*, trade::Receipt::*};
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let id = s.first().0;
    let town =
        s.db.get::<Household>(s.db.get::<Citizen>(id).unwrap().home)
            .unwrap()
            .settlement
            .0;
    let seller = Account::Enterprise(
        s.found_company(
            Account::Citizen(id.0),
            town,
            "Mill",
            "11111111-2222-3333-4444-555555555555",
        )
        .unwrap(),
    );
    let buyer = Account::Municipality(town + 1);
    assert!(s.owner_exists(buyer));
    let title = s.register_title(Asset::Warehouse(1), seller).unwrap();
    let product = "minecraft:bread";
    let bid = Quote {
        owner: buyer,
        units: 1,
        limit: 10,
        cost: None,
        expires: 100,
    };
    assert!(s.quote(town, product, bid.clone(), 0).is_err());
    s.meta
        .ledger
        .post(
            0,
            Order {
                id: 1,
                currency: 1,
                from: Account::Issuer,
                to: buyer,
                amount: 10,
                reason: "seed".into(),
            },
        )
        .unwrap();
    s.quote(town, product, bid.clone(), 0).unwrap();
    s.quote(
        town,
        product,
        Quote {
            owner: seller,
            cost: Some(4),
            ..bid
        },
        1,
    )
    .unwrap();
    let line = Line {
        product,
        stock: 1,
        raw: 0,
        available_workers: 0,
        capacity: 1,
        unit_cost: 3,
        wage: 6,
    };
    assert_eq!(s.plan_line(1, line).unwrap(), Plan::Sell(1));
    assert_eq!(
        s.plan_line(1, Line { wage: 8, ..line }).unwrap(),
        Plan::StopLoss
    );
    assert_eq!(
        s.plan_line(1, Line { stock: 0, ..line }).unwrap(),
        Plan::SaveCapital
    );
    let offer = s
        .meta
        .trades
        .markets
        .get(town, product)
        .unwrap()
        .suggest(0, buyer, 0, 10)
        .unwrap();
    let t = Terms {
        id: 1,
        buyer,
        seller: offer.seller,
        title,
        warehouse: 1,
        slot: 2,
        product: product.into(),
        quantity: offer.units,
        price: offer.unit_price,
    };
    s.fund(buyer, t.clone()).unwrap();
    s.receipt(&t, Locked).unwrap();
    s.receipt(&t, Pickup).unwrap();
    assert_eq!(s.meta.trades.markets.get(town, product).unwrap().volume, 0);
    for _ in 0..2 {
        s.receipt(&t, Delivered).unwrap();
    }
    for _ in 0..2 {
        let m = s.meta.trades.markets.get(town, product).unwrap();
        assert_eq!((m.volume, m.turnover), (1, 10));
        assert!(s.meta.trades.markets.get(town + 1, product).is_none());
        s.meta.trades.rebuild_markets(&s.meta.companies).unwrap();
    }
    s.validate().unwrap();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    WaitForDemand,
    Sell(u16),
    StopLoss,
    SaveCapital,
    BuyInputs(u16),
    Hire(u16),
    Produce(u16),
    Inactive,
}
#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub product: &'a str,
    pub stock: u16,
    pub raw: u16,
    pub available_workers: u16,
    pub capacity: u16,
    pub unit_cost: u64,
    pub wage: u64,
}
impl crate::sim::Sim {
    /// One primary item per worker, one bounded planning pass per supplied workcell.
    /// The plan does not debit funds or authorize access to an inventory.
    pub fn plan_line(&self, firm: u64, line: Line<'_>) -> Result<Plan> {
        let company = self.meta.companies.get(firm)?;
        if company.state != crate::enterprise::State::Active || line.capacity == 0 {
            return Ok(Plan::Inactive);
        }
        if line.wage == 0 {
            return Err("invalid wage".into());
        }
        let Some(market) = self.meta.trades.markets.get(company.town, line.product) else {
            return Ok(Plan::WaitForDemand);
        };
        let actor = Account::Enterprise(firm);
        let mut demand = 0u16;
        let mut profitable = 0u16;
        let mut competition = 0u16;
        let cost = line
            .unit_cost
            .checked_add(line.wage)
            .ok_or("batch cost overflow")?;
        for q in market
            .quotes
            .values()
            .filter(|q| q.owner != actor && q.expires > self.meta.clock.tick)
        {
            if q.cost.is_some() {
                if q.limit <= cost {
                    competition = competition.saturating_add(q.units);
                }
                continue;
            }
            let units = u64::from(q.units).min(self.meta.ledger.funds(q.owner)[1] / q.limit) as u16;
            demand = demand.saturating_add(units);
            if q.limit >= cost {
                profitable = profitable.saturating_add(units);
            }
        }
        if demand == 0 {
            return Ok(Plan::WaitForDemand);
        }
        let net = profitable.saturating_sub(competition);
        if net == 0 {
            return Ok(Plan::StopLoss);
        }
        if line.stock > 0 {
            return Ok(Plan::Sell(net.min(line.stock)));
        }
        let units =
            u64::from(net.min(line.capacity)).min(self.meta.ledger.funds(actor)[1] / cost) as u16;
        if units == 0 {
            return Ok(Plan::SaveCapital);
        }
        if line.raw < units {
            return Ok(Plan::BuyInputs(units - line.raw));
        }
        if line.available_workers < units {
            return Ok(Plan::Hire(units - line.available_workers));
        }
        Ok(Plan::Produce(units))
    }
}

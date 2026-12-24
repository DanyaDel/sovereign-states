//! Legal titles. No block or inventory is changed here.
use crate::{
    Result,
    ledger::{Account, BASE, Order},
    sim::Sim,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const WHOLE: u16 = 10_000;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asset {
    Parcel {
        dimension: String,
        x: i32,
        z: i32,
        section: Option<i32>,
    },
    Residence(u64),
    Enterprise(u64),
    Warehouse(u64),
    Machine(u64),
    Vehicle(u64),
    Stock(u64),
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Lease {
    pub tenant: Account,
    #[serde(default)]
    pub price: u64,
    #[serde(default)]
    pub paid: Option<u64>,
    pub until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Sale {
    pub seller: Account,
    pub buyer: Account,
    pub share: u16,
    pub price: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Title {
    pub asset: Asset,
    pub shares: Vec<(Account, u16)>,
    pub lease: Option<Lease>,
    pub offer: Option<Sale>,
    pub revision: u64,
}
impl Title {
    pub fn share(&self, a: Account) -> u16 {
        self.shares
            .iter()
            .find(|(owner, _)| *owner == a)
            .map_or(0, |(_, n)| *n)
    }
    fn move_share(&mut self, from: Account, to: Account, amount: u16) -> Result<()> {
        if from == to || amount == 0 || self.share(from) < amount {
            return Err("invalid transfer".into());
        }
        if self.share(to) == 0 && self.shares.len() >= 64 && self.share(from) > amount {
            return Err("shareholder limit".into());
        }
        for (a, n) in &mut self.shares {
            if *a == from {
                *n -= amount
            }
        }
        self.shares.retain(|(_, n)| *n > 0);
        if let Some((_, n)) = self.shares.iter_mut().find(|(a, _)| *a == to) {
            *n += amount
        } else {
            self.shares.push((to, amount))
        }
        self.offer = None;
        Ok(())
    }
    pub fn can_use(&self, a: Account, tick: u64) -> bool {
        if let Some(l) = &self.lease
            && tick < l.until
            && (l.price == 0 || l.paid.is_some())
        {
            return l.tenant == a;
        }
        self.share(a) > 0
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Registry {
    titles: BTreeMap<u64, Title>,
}
#[derive(Serialize, Deserialize)]
pub enum Change {
    Gift(Account, u16),
    Lease(Lease),
    Offer(Sale),
    Withdraw,
    Accept(u64),
}
impl Registry {
    pub(crate) fn rent_paid(&mut self, title: u64, tx: u64) {
        self.titles
            .get_mut(&title)
            .unwrap()
            .lease
            .as_mut()
            .unwrap()
            .paid = Some(tx);
    }

    pub(crate) fn has_interest(&self, owner: Account, tick: u64) -> bool {
        self.titles.values().any(|t| {
            t.share(owner) > 0
                || t.lease
                    .as_ref()
                    .is_some_and(|l| l.tenant == owner && tick < l.until)
                || t.offer.as_ref().is_some_and(|o| o.buyer == owner)
        })
    }
    pub(crate) fn undo_registration(&mut self, id: u64) {
        debug_assert_eq!(id, self.titles.len() as u64);
        self.titles.remove(&id);
    }
}
impl Sim {
    fn legal(&self, a: Account) -> bool {
        a != Account::Issuer && self.owner_exists(a)
    }
    pub fn title(&self, id: u64) -> Result<&Title> {
        self.meta
            .property
            .titles
            .get(&id)
            .ok_or("missing title".into())
    }
    /// Trusted registration after verification by the physical or legal asset adapter.
    pub fn register_title(&mut self, asset: Asset, owner: Account) -> Result<u64> {
        if !self.legal(owner) || self.meta.property.titles.len() >= 1_000_000 {
            return Err("invalid owner or title limit".into());
        }
        if let Asset::Parcel {
            dimension,
            x,
            z,
            section,
        } = &asset
        {
            let cell = self
                .meta
                .atlas
                .cell(dimension, *x, *z)
                .ok_or("unexplored")?;
            let layer = match section {
                Some(y) => cell.sections.get(y).ok_or("unknown section")?,
                None => &cell.land,
            };
            if layer.parcel_owner.is_some() {
                return Err("existing atlas claim".into());
            }
        } else if matches!(
            asset,
            Asset::Residence(0)
                | Asset::Enterprise(0)
                | Asset::Warehouse(0)
                | Asset::Machine(0)
                | Asset::Vehicle(0)
                | Asset::Stock(0)
        ) {
            return Err("zero asset".into());
        }
        let titles = &mut self.meta.property.titles;
        if titles.values().any(|t| t.asset == asset) {
            return Err("already registered".into());
        }
        let id = titles.len() as u64 + 1;
        titles.insert(
            id,
            Title {
                asset,
                shares: vec![(owner, WHOLE)],
                lease: None,
                offer: None,
                revision: 1,
            },
        );
        Ok(id)
    }
    pub fn change_title(
        &mut self,
        id: u64,
        rev: u64,
        actor: Account,
        change: Change,
    ) -> Result<()> {
        let mut t = self.title(id)?.clone();
        if self.meta.trades.busy(&t.asset) {
            return Err("pending physical trade".into());
        }
        if t.revision != rev || !self.legal(actor) {
            return Err("stale revision or actor".into());
        }
        t.revision = rev.checked_add(1).ok_or("revision exhausted")?;
        let tick = self.meta.clock.tick;
        match change {
            Change::Gift(to, n) if self.legal(to) => t.move_share(actor, to, n)?,
            Change::Lease(l)
                if t.share(actor) == WHOLE
                    && l.paid.is_none()
                    && (l.price == 0
                        || (matches!(t.asset, Asset::Residence(_))
                            && matches!(l.tenant, Account::Household(_))))
                    && l.tenant != actor
                    && self.legal(l.tenant)
                    && l.until > tick
                    && t.lease.as_ref().is_none_or(|x| x.until <= tick) =>
            {
                t.lease = Some(l);
                t.offer = None
            }
            Change::Offer(o)
                if o.seller == actor
                    && o.buyer != actor
                    && self.legal(o.buyer)
                    && o.share > 0
                    && o.share <= t.share(actor)
                    && o.price > 0
                    && t.offer.is_none() =>
            {
                t.offer = Some(o)
            }
            Change::Withdraw if t.offer.as_ref().is_some_and(|o| o.seller == actor) => {
                t.offer = None
            }
            Change::Accept(tx) => {
                let o = t
                    .offer
                    .clone()
                    .filter(|o| o.buyer == actor)
                    .ok_or("no matching offer")?;
                t.move_share(o.seller, actor, o.share)?;
                if self.meta.ledger.next_id()? != tx {
                    return Err("stale payment".into());
                }
                self.meta.ledger.post(
                    tick,
                    Order {
                        id: tx,
                        currency: BASE,
                        from: actor,
                        to: o.seller,
                        amount: o.price,
                        reason: format!("title {id} revision {rev}"),
                    },
                )?;
            }
            _ => return Err("unauthorized title change".into()),
        }
        self.meta.property.titles.insert(id, t);
        Ok(())
    }
    pub(crate) fn audit_titles(&self) -> Result<()> {
        let mut assets = BTreeSet::new();
        for (i, (&id, t)) in self.meta.property.titles.iter().enumerate() {
            let mut owners = BTreeSet::new();
            if id != i as u64 + 1
                || t.revision == 0
                || !assets.insert(&t.asset)
                || t.shares.len() > 64
                || t.shares
                    .iter()
                    .any(|&(a, n)| !self.legal(a) || n == 0 || !owners.insert(a))
                || t.shares.iter().map(|(_, n)| u32::from(*n)).sum::<u32>() != u32::from(WHOLE)
                || t.lease.as_ref().is_some_and(|l| !self.legal(l.tenant))
                || t.offer.as_ref().is_some_and(|o| {
                    o.price == 0
                        || o.share == 0
                        || o.seller == o.buyer
                        || !self.legal(o.buyer)
                        || t.share(o.seller) < o.share
                })
            {
                return Err("invalid title".into());
            }
        }
        Ok(())
    }
}
#[test]
fn sale_is_atomic() {
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let (c, n) = s.first();
    let seller = Account::Nation(n.0);
    let buyer = Account::Citizen(c.0);
    let id = s.register_title(Asset::Warehouse(1), seller).unwrap();
    assert!(s.register_title(Asset::Warehouse(1), buyer).is_err());
    s.change_title(
        id,
        1,
        seller,
        Change::Lease(Lease {
            price: 0,
            paid: None,
            tenant: buyer,
            until: 20,
        }),
    )
    .unwrap();
    assert!(!s.title(id).unwrap().can_use(seller, 19));
    assert!(s.title(id).unwrap().can_use(seller, 20));
    s.change_title(
        id,
        2,
        seller,
        Change::Offer(Sale {
            seller,
            buyer,
            share: 4000,
            price: 50,
        }),
    )
    .unwrap();
    assert!(s.change_title(id, 3, buyer, Change::Accept(1)).is_err());
    assert_eq!(s.title(id).unwrap().share(seller), WHOLE);
    s.meta
        .ledger
        .post(
            0,
            Order {
                id: 1,
                currency: BASE,
                from: Account::Issuer,
                to: buyer,
                amount: 50,
                reason: "fixture".into(),
            },
        )
        .unwrap();
    s.change_title(id, 3, buyer, Change::Accept(2)).unwrap();
    assert!(s.change_title(id, 3, buyer, Change::Accept(2)).is_err());
    assert_eq!(s.meta.ledger.balance(seller), 50);
    assert_eq!(s.title(id).unwrap().share(buyer), 4000);
    s.change_title(id, 4, buyer, Change::Gift(seller, 1000))
        .unwrap();
    assert_eq!(s.title(id).unwrap().share(seller), 7000);
    s.validate().unwrap();
}

use crate::{ledger::Account, population::Resident, sim::Sim, store::Id};

fn accepts(food: u8, preference: u8, available: u64, price: u64) -> bool {
    let savings = available / 4;
    let limit = if food < 30 {
        available
    } else {
        available - savings
    };
    price > 0 && food < 80 + preference.min(3) && price <= limit
}
impl Sim {
    pub(crate) fn wants_food(&self, a: Account, price: u64) -> bool {
        let Account::Citizen(id) = a else {
            return false;
        };
        let Some(r) = self.db.get::<Resident>(Id(id)) else {
            return false;
        };
        r.active()
            && r.lod == 0
            && accepts(
                r.person.needs[0],
                r.person.preference,
                self.meta.ledger.funds(a)[1],
                price,
            )
    }
    pub(crate) fn eat_delivered_bread(&mut self, a: Account) {
        if let Account::Citizen(id) = a
            && let Some(e) = self.db.entity(Id(id))
            && let Ok(mut r) = self.db.world.get::<&mut Resident>(e)
        {
            r.person.needs[0] = r.person.needs[0].saturating_add(20).min(100);
        }
    }
}
#[test]
fn budget() {
    assert!(!accepts(90, 1, 100, 1));
    assert!(!accepts(75, 1, 12, 10));
    assert!(accepts(75, 1, 12, 4));
    assert!(accepts(20, 1, 12, 12));
    assert!(!accepts(20, 1, 0, 1));
}

use crate::{
    Result,
    ledger::{BASE, Order},
    property::{Asset, WHOLE},
};

impl Sim {
    fn family_account(&self, id: u64, adult: bool) -> Result<Account> {
        let r = self.db.get::<Resident>(Id(id)).ok_or("resident required")?;
        if !r.active() || (adult && r.person.age < 18) || r.person.household == 0 {
            return Err("inactive household member".into());
        }
        Ok(Account::Household(r.person.household))
    }

    /// Internal household decisions. The actor is always the individual making the contribution.
    pub fn contribute(&mut self, actor: u64, amount: u64, tx: u64) -> Result<()> {
        let to = self.family_account(actor, true)?;
        self.meta.ledger.post(
            self.meta.clock.tick,
            Order {
                id: tx,
                currency: BASE,
                from: Account::Citizen(actor),
                to,
                amount,
                reason: "family contribution".into(),
            },
        )?;
        Ok(())
    }

    pub fn allowance(&mut self, actor: u64, beneficiary: u64, amount: u64, tx: u64) -> Result<()> {
        let from = self.family_account(actor, true)?;
        if self.family_account(beneficiary, false)? != from {
            return Err("different households".into());
        }
        self.meta.ledger.post(
            self.meta.clock.tick,
            Order {
                id: tx,
                currency: BASE,
                from,
                to: Account::Citizen(beneficiary),
                amount,
                reason: format!("allowance by {actor}"),
            },
        )?;
        Ok(())
    }

    /// A single prepaid lease. Only the current tenant can accept its price.
    pub fn pay_rent(&mut self, actor: u64, title: u64, revision: u64, tx: u64) -> Result<()> {
        let from = self.family_account(actor, true)?;
        let t = self.title(title)?;
        let lease = t.lease.as_ref().ok_or("no lease")?;
        if t.revision != revision
            || lease.tenant != from
            || !matches!(t.asset, Asset::Residence(_))
            || lease.until <= self.meta.clock.tick
            || lease.paid.is_some()
            || lease.price == 0
            || t.shares[0].1 != WHOLE
        {
            return Err("invalid rent payment".into());
        }
        let to = t.shares[0].0;
        let amount = lease.price;
        if tx != self.meta.ledger.next_id()? {
            return Err("stale rent payment".into());
        }
        self.meta.ledger.post(
            self.meta.clock.tick,
            Order {
                id: tx,
                currency: BASE,
                from,
                to,
                amount,
                reason: format!("residence {title} lease {revision}"),
            },
        )?;
        self.meta.property.rent_paid(title, tx);
        Ok(())
    }
}

#[test]
fn family_budget() {
    use crate::{
        property::{Change, Lease},
        wire::Presence,
    };
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let mut v = Presence {
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        dim: "m:flat".into(),
        health: 20.,
        ..Default::default()
    };
    let a = s.observe_person(&v).unwrap().0.id;
    v.uuid = "11111111-2222-3333-4444-555555555556".into();
    let stranger = s.observe_person(&v).unwrap().0.id;
    let tenant = s.family_account(a, true).unwrap();
    let owner = Account::Nation(s.first().1.0);
    s.meta
        .ledger
        .post(
            0,
            Order {
                id: 1,
                currency: BASE,
                from: Account::Issuer,
                to: Account::Citizen(a),
                amount: 50,
                reason: "seed".into(),
            },
        )
        .unwrap();
    s.contribute(a, 30, 2).unwrap();
    assert!(s.allowance(a, stranger, 5, 3).is_err());
    s.allowance(a, a, 5, 3).unwrap();
    let id = s.register_title(Asset::Residence(1), owner).unwrap();
    s.change_title(
        id,
        1,
        owner,
        Change::Lease(Lease {
            tenant,
            until: 20,
            price: 10,
            paid: None,
        }),
    )
    .unwrap();
    assert!(!s.title(id).unwrap().can_use(tenant, 0));
    assert!(s.pay_rent(stranger, id, 2, 4).is_err());
    s.pay_rent(a, id, 2, 4).unwrap();
    assert!(s.title(id).unwrap().can_use(tenant, 0));
    assert!(s.pay_rent(a, id, 2, 5).is_err());
    assert_eq!(s.meta.ledger.balance(tenant), 15);
    assert_eq!(s.meta.ledger.balance(owner), 10);
    assert_eq!(s.meta.ledger.balance(Account::Citizen(a)), 25);
    s.validate().unwrap();
}

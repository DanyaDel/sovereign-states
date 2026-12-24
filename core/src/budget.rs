//! Server-side fiscal rules. No client can submit a tax base or select a payee.
use crate::{
    Result,
    ledger::{Account, BASE, Order},
    sim::{Region, Settlement, Sim},
    store::Id,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
pub struct Rates {
    pub income: u16,
    pub profit: u16,
    pub property: u16,
}
impl Rates {
    fn valid(self) -> bool {
        self.income.max(self.profit).max(self.property) <= 10000
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Budget {
    laws: BTreeMap<u64, Rates>,
    wages: BTreeMap<u64, u64>,
    property: BTreeMap<u64, u64>,
    profits: BTreeMap<u64, (u64, u128, u128)>,
    lessons: BTreeMap<u64, u64>,
}
fn levy(base: u128, rate: u16) -> Result<u64> {
    u64::try_from(base.checked_mul(rate.into()).ok_or("tax overflow")? / 10000)
        .map_err(|_| "tax overflow".into())
}
impl Sim {
    pub fn fiscal_law(&mut self, nation: u64, r: Rates) -> Result<()> {
        if !self.owner_exists(Account::Nation(nation)) || !r.valid() {
            return Err("invalid fiscal law".into());
        }
        self.meta.budget.laws.insert(nation, r);
        Ok(())
    }
    fn jurisdiction(&self, town: u64) -> Result<(Account, Rates)> {
        let id = if let Some(t) = self.meta.atlas.towns.get(&town) {
            t.nation
        } else {
            self.db
                .get::<Settlement>(Id(town))
                .and_then(|t| self.db.get::<Region>(t.region))
                .map(|r| r.nation.0)
        }
        .ok_or("no fiscal jurisdiction")?;
        if !self.owner_exists(Account::Nation(id)) {
            return Err("invalid treasury".into());
        }
        Ok((
            Account::Nation(id),
            self.meta.budget.laws.get(&id).copied().unwrap_or_default(),
        ))
    }
    fn remit(&mut self, from: Account, to: Account, amount: u64, reason: String) -> Result<()> {
        if !self.owner_exists(from) || !self.owner_exists(to) {
            return Err("no budget account".into());
        }
        if amount != 0 {
            self.meta.ledger.post(
                self.meta.clock.tick,
                Order {
                    id: self.meta.ledger.next_id()?,
                    currency: BASE,
                    from,
                    to,
                    amount,
                    reason,
                },
            )?;
        }
        Ok(())
    }
    pub fn income_tax(&mut self, shift: u64) -> Result<u64> {
        if self.meta.budget.wages.contains_key(&shift) {
            return Ok(0);
        }
        let (town, employee, wage) = self.meta.labor.paid_shift(shift)?;
        let (nation, r) = self.jurisdiction(town)?;
        let amount = levy(wage.into(), r.income)?;
        self.remit(
            Account::Citizen(employee),
            nation,
            amount,
            format!("income tax shift {shift}"),
        )?;
        self.meta.budget.wages.insert(shift, amount);
        Ok(amount)
    }
    // Cumulative operating receipts and costs exclude contributions. Each close
    // uses the post-payment baseline so the tax does not deduct itself again.
    pub fn profit_tax(&mut self, firm: u64, period: u64) -> Result<u64> {
        let (last, old_sales, old_costs) = self
            .meta
            .budget
            .profits
            .get(&firm)
            .copied()
            .unwrap_or_default();
        if period <= last {
            return Ok(0);
        }
        let (nation, r) = self.jurisdiction(self.meta.companies.get(firm)?.town)?;
        let (sales, costs) = self.meta.ledger.cashflow(firm);
        let profit = sales
            .checked_sub(old_sales)
            .ok_or("sales regression")?
            .saturating_sub(costs.checked_sub(old_costs).ok_or("cost regression")?);
        let amount = levy(profit, r.profit)?;
        self.remit(
            Account::Enterprise(firm),
            nation,
            amount,
            format!("profit tax {firm} period {period}"),
        )?;
        let (sales, costs) = self.meta.ledger.cashflow(firm);
        self.meta
            .budget
            .profits
            .insert(firm, (period, sales, costs));
        Ok(amount)
    }
    // Initial assessment covers wholly owned enterprise titles only.
    pub fn property_tax(&mut self, firm: u64, period: u64, valuation: u64) -> Result<u64> {
        if period
            <= self
                .meta
                .budget
                .property
                .get(&firm)
                .copied()
                .unwrap_or_default()
        {
            return Ok(0);
        }
        let e = self.meta.companies.get(firm)?;
        let town = e.town;
        let (_, r) = self.jurisdiction(town)?;
        let [(owner, 10000)] = self.title(e.title)?.shares.as_slice() else {
            return Err("shared title requires separate assessment".into());
        };
        let amount = levy(valuation.into(), r.property)?;
        self.remit(
            *owner,
            Account::Municipality(town),
            amount,
            format!("property tax {firm} period {period}"),
        )?;
        self.meta.budget.property.insert(firm, period);
        Ok(amount)
    }
    pub fn school_payroll(&mut self, town: u64, per_lesson: u64) -> Result<u64> {
        let school = self.meta.schools.get(&town).ok_or("unknown school")?;
        let total = school.lessons;
        let due = total
            .checked_sub(
                self.meta
                    .budget
                    .lessons
                    .get(&town)
                    .copied()
                    .unwrap_or_default(),
            )
            .ok_or("lesson regression")?;
        if per_lesson == 0 {
            return Err("invalid contract".into());
        }
        let amount = due.checked_mul(per_lesson).ok_or("payroll overflow")?;
        self.remit(
            Account::Municipality(town),
            Account::Citizen(school.teacher.0),
            amount,
            format!("school {town} lessons through {total}"),
        )?;
        self.meta.budget.lessons.insert(town, total);
        Ok(amount)
    }
    pub(crate) fn audit_budget(&self) -> Result<()> {
        let b = &self.meta.budget;
        if b.laws
            .iter()
            .any(|(&n, r)| !r.valid() || !self.owner_exists(Account::Nation(n)))
            || b.lessons
                .iter()
                .any(|(i, n)| self.meta.schools.get(i).is_none_or(|s| s.lessons < *n))
            || b.property.keys().any(|i| !self.meta.companies.exists(*i))
            || b.wages.iter().any(|(&i, &tax)| {
                self.meta
                    .labor
                    .paid_shift(i)
                    .ok()
                    .is_none_or(|(_, _, w)| tax > w)
            })
            || b.profits.iter().any(|(&i, &(_, a, b))| {
                let (x, y) = self.meta.ledger.cashflow(i);
                !self.meta.companies.exists(i) || x < a || y < b
            })
        {
            return Err("invalid fiscal checkpoint".into());
        }
        Ok(())
    }
}
#[test]
fn taxes() {
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let owner = Account::Citizen(s.first().0.0);
    let firm = s
        .found_company(owner, 10, "Mill", "11111111-2222-3333-4444-555555555555")
        .unwrap();
    let (treasury, _) = s.jurisdiction(10).unwrap();
    let Account::Nation(nation) = treasury else {
        unreachable!()
    };
    assert!(
        s.fiscal_law(
            nation,
            Rates {
                income: 10001,
                ..Default::default()
            }
        )
        .is_err()
    );
    s.fiscal_law(
        nation,
        Rates {
            income: 0,
            profit: 2000,
            property: 500,
        },
    )
    .unwrap();
    assert!(s.property_tax(firm, 1, 100).is_err());
    s.remit(Account::Issuer, owner, 120, "seed".into()).unwrap();
    s.remit(owner, Account::Enterprise(firm), 100, "sale".into())
        .unwrap();
    assert_eq!(s.property_tax(firm, 1, 100).unwrap(), 5);
    assert_eq!(s.property_tax(firm, 1, 100).unwrap(), 0);
    assert_eq!(s.profit_tax(firm, 1).unwrap(), 20);
    assert_eq!(s.profit_tax(firm, 1).unwrap(), 0);
    assert_eq!(s.profit_tax(firm, 2).unwrap(), 0);
    assert_eq!(s.meta.ledger.balance(treasury), 20);
    assert_eq!(s.meta.ledger.balance(Account::Municipality(10)), 5);
    assert_eq!(s.meta.ledger.balance(Account::Enterprise(firm)), 80);
    assert_eq!(s.meta.ledger.balance(owner), 15);
    s.fiscal_law(nation, Rates::default()).unwrap();
    assert_eq!(s.property_tax(firm, 2, 100).unwrap(), 0);
    s.validate().unwrap();
}

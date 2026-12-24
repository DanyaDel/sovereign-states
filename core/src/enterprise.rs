use crate::{
    Result,
    ledger::{Account, BASE, Order},
    property::{Asset, WHOLE},
    sim::Sim,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Active,
    Paused,
    Closed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Private,
    State,
    Municipal,
    Cooperative,
    Mixed,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Enterprise {
    pub id: u64,
    pub name: String,
    pub town: u64,
    pub title: u64,
    pub state: State,
    pub facilities: BTreeSet<u64>,
    pub founding_request: String,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Companies {
    pub(crate) firms: BTreeMap<u64, Enterprise>,
    requests: BTreeMap<String, u64>,
}
impl Companies {
    pub fn get(&self, id: u64) -> Result<&Enterprise> {
        self.firms.get(&id).ok_or("unknown enterprise".into())
    }
    pub fn exists(&self, id: u64) -> bool {
        self.firms.contains_key(&id)
    }
}
impl Sim {
    pub fn company_form(&self, id: u64) -> Result<Form> {
        let owners = &self.title(self.meta.companies.get(id)?.title)?.shares;
        Ok(match owners.as_slice() {
            [(Account::Nation(_), _)] => Form::State,
            [(Account::Municipality(_), _)] => Form::Municipal,
            [(Account::Cooperative(_), _)] => Form::Cooperative,
            [_] => Form::Private,
            _ if owners
                .iter()
                .all(|(a, _)| matches!(a, Account::Citizen(_) | Account::Player(_))) =>
            {
                Form::Cooperative
            }
            _ => Form::Mixed,
        })
    }
    pub fn found_company(
        &mut self,
        actor: Account,
        town: u64,
        name: &str,
        request: &str,
    ) -> Result<u64> {
        let name = name.trim();
        if !self.owner_exists(actor)
            || matches!(actor, Account::Issuer | Account::Enterprise(_))
            || !self.owner_exists(Account::Municipality(town))
            || name.is_empty()
            || name.len() > 80
            || name.chars().any(char::is_control)
            || !crate::sim::uuid(request)
        {
            return Err("invalid registration".into());
        }
        let companies = &self.meta.companies;
        if let Some(&id) = companies.requests.get(request) {
            let e = companies.get(id)?;
            return if e.name == name && e.town == town && self.title(e.title)?.share(actor) > 0 {
                Ok(id)
            } else {
                Err("registration conflict".into())
            };
        }
        if companies.firms.len() >= 65536 {
            return Err("enterprise limit".into());
        }
        let id = companies.firms.len() as u64 + 1;
        let title = self.register_title(Asset::Enterprise(id), actor)?;
        let c = &mut self.meta.companies;
        c.firms.insert(
            id,
            Enterprise {
                id,
                name: name.into(),
                town,
                title,
                state: State::Active,
                facilities: BTreeSet::new(),
                founding_request: request.into(),
            },
        );
        c.requests.insert(request.into(), id);
        Ok(id)
    }
    pub fn manage(&self, id: u64, actor: Account) -> Result<&Enterprise> {
        let e = self.meta.companies.get(id)?;
        if e.state == State::Closed || self.title(e.title)?.share(actor) <= WHOLE / 2 {
            return Err("majority owner required".into());
        }
        Ok(e)
    }
    pub fn company_state(&mut self, id: u64, actor: Account, state: State) -> Result<()> {
        let e = self.manage(id, actor)?;
        if state != State::Active && self.meta.labor.busy(id) {
            return Err("active shifts".into());
        }
        if state == State::Closed
            && (!e.facilities.is_empty()
                || self
                    .meta
                    .property
                    .has_interest(Account::Enterprise(id), self.meta.clock.tick)
                || self.meta.ledger.balance(Account::Enterprise(id)) != 0
                || self.title(e.title)?.share(actor) != WHOLE)
        {
            return Err("settle balances and assets first".into());
        }
        self.meta.companies.firms.get_mut(&id).unwrap().state = state;
        Ok(())
    }
    pub fn facility(&mut self, id: u64, actor: Account, title: u64, add: bool) -> Result<()> {
        let e = self.manage(id, actor)?;
        let t = self.title(title)?;
        if self.meta.trades.busy(&t.asset) {
            return Err("busy".into());
        }
        if add
            && (e.facilities.len() >= 1024
                || !matches!(
                    t.asset,
                    Asset::Warehouse(_) | Asset::Machine(_) | Asset::Stock(_)
                )
                || !t.can_use(Account::Enterprise(id), self.meta.clock.tick))
        {
            return Err("facility rights".into());
        }
        let f = &mut self.meta.companies.firms.get_mut(&id).unwrap().facilities;
        if add {
            f.insert(title);
        } else {
            f.remove(&title);
        }
        Ok(())
    }
    pub fn capitalize(
        &mut self,
        id: u64,
        actor: Account,
        amount: u64,
        tx: u64,
        withdraw: bool,
    ) -> Result<()> {
        let e = self.manage(id, actor)?;
        if self.title(e.title)?.share(actor) != WHOLE {
            return Err("sole owner required".into());
        }
        let company = Account::Enterprise(id);
        let (from, to) = if withdraw {
            (company, actor)
        } else {
            (actor, company)
        };
        self.meta.ledger.post(
            self.meta.clock.tick,
            Order {
                id: tx,
                currency: BASE,
                from,
                to,
                amount,
                reason: format!("capital {id}"),
            },
        )?;
        Ok(())
    }
    pub(crate) fn audit_companies(&self) -> Result<()> {
        let c = &self.meta.companies;
        if c.requests.len() != c.firms.len() {
            return Err("registration index".into());
        }
        for (n, (&id, e)) in c.firms.iter().enumerate() {
            if id != n as u64 + 1
                || e.id != id
                || c.requests.get(&e.founding_request) != Some(&id)
                || self.title(e.title)?.asset != Asset::Enterprise(id)
                || !self.owner_exists(Account::Municipality(e.town))
                || e.facilities.iter().any(|&t| self.title(t).is_err())
            {
                return Err("enterprise mismatch".into());
            }
        }
        Ok(())
    }
}
#[test]
fn company_cycle() {
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let id = s.first().0;
    let household = s.db.get::<crate::sim::Citizen>(id).unwrap().home;
    let town =
        s.db.get::<crate::sim::Household>(household)
            .unwrap()
            .settlement
            .0;
    let owner = Account::Citizen(id.0);
    let nonce = "11111111-2222-3333-4444-555555555555";
    let firm = s.found_company(owner, town, "Mill", nonce).unwrap();
    assert_eq!(s.found_company(owner, town, "Mill", nonce).unwrap(), firm);
    assert_eq!(s.company_form(firm).unwrap(), Form::Private);
    assert!(
        s.company_state(firm, Account::Municipality(town), State::Paused)
            .is_err()
    );
    let title = s
        .register_title(Asset::Warehouse(4), Account::Enterprise(firm))
        .unwrap();
    s.facility(firm, owner, title, true).unwrap();
    s.company_state(firm, owner, State::Paused).unwrap();
    assert!(s.company_state(firm, owner, State::Closed).is_err());
    s.company_state(firm, owner, State::Active).unwrap();
    s.validate().unwrap();
}

impl Sim {
    pub fn company_command(
        &mut self,
        actor: Account,
        o: &crate::wire::Order,
        c: &crate::wire::CompanyCommand,
    ) -> Result<String> {
        use crate::wire::company_command::Action::*;
        let action = crate::wire::company_command::Action::try_from(c.action)
            .map_err(|_| "unknown company command")?;
        let id = if action == Register {
            let layer = self
                .meta
                .atlas
                .cell(&o.dim, o.x.div_euclid(16), o.z.div_euclid(16))
                .ok_or("unmapped")?
                .layer(o.y);
            let town = layer
                .municipality
                .or(layer.settlement)
                .ok_or("settlement required")?;
            self.found_company(actor, town, &o.name, &o.operation)?
        } else {
            c.id
        };
        match action {
            Deposit | Withdraw => {
                self.capitalize(id, actor, c.amount, c.transaction, action == Withdraw)?
            }
            Pause => self.company_state(id, actor, State::Paused)?,
            Resume => self.company_state(id, actor, State::Active)?,
            Close => self.company_state(id, actor, State::Closed)?,
            MillShift => {
                return self
                    .mill_vacancy(actor, id, c.amount, &c.store, o)
                    .map(|n| format!("Vacancy #{n}"));
            }
            CancelVacancy => {
                self.cancel_vacancy(actor, id)?;
                return Ok("Cancelled".into());
            }
            Register | Info => {}
        }
        let e = self.meta.companies.get(id)?;
        if self.title(e.title)?.share(actor) == 0 {
            return Err("owner required".into());
        }
        let [total, available, reserved] = self.meta.ledger.funds(Account::Enterprise(id));
        let (income, expenses) = self.meta.ledger.cashflow(id);
        Ok(format!(
            "Company #{id} {} {:?} {:?} town {} assets {} total {total} available {available} reserved {reserved} income {income} expenses {expenses}",
            e.name,
            self.company_form(id)?,
            e.state,
            e.town,
            e.facilities.len()
        ))
    }
}

#[test]
fn closing_and_capital() {
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let owner = Account::Citizen(s.first().0.0);
    let id = s
        .found_company(owner, 10, "Test", "22222222-2222-2222-2222-222222222222")
        .unwrap();
    s.meta
        .ledger
        .post(
            0,
            Order {
                id: 1,
                currency: BASE,
                from: Account::Issuer,
                to: owner,
                amount: 50,
                reason: "seed".into(),
            },
        )
        .unwrap();
    s.capitalize(id, owner, 40, 2, false).unwrap();
    s.capitalize(id, owner, 40, 2, false).unwrap();
    assert_eq!(s.meta.ledger.balance(Account::Enterprise(id)), 40);
    assert_eq!(s.meta.ledger.cashflow(id), (0, 0));
    assert!(s.company_state(id, owner, State::Closed).is_err());
    s.capitalize(id, owner, 40, 3, true).unwrap();
    s.company_state(id, owner, State::Closed).unwrap();
    assert!(s.company_state(id, owner, State::Active).is_err());
    assert!(s.capitalize(id, owner, 1, 4, false).is_err());
    s.validate().unwrap();
}

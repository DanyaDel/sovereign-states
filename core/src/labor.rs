use crate::{
    Result,
    enterprise::State,
    ledger::{Account, Hold},
    population::Resident,
    sim::Sim,
    store::Id,
    wire::{Order, Presence, Profile, Shift},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Status {
    Open,
    Hired { worker: u64, hold: u64 },
    Paid(u64),
    Cancelled,
    ReceiptMismatch,
    Expired,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Vacancy {
    pub id: u64,
    pub firm: u64,
    pub town: u64,
    pub wage: u64,
    #[serde(default)]
    pub input: String,
    #[serde(default)]
    pub output: Option<(String, u32)>,
    pub store: String,
    pub dim: String,
    pub pos: [i32; 3],
    pub until: u64,
    pub status: Status,
    pub worker: Option<u64>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Labor {
    records: BTreeMap<u64, Vacancy>,
    by_town: BTreeMap<u64, BTreeSet<u64>>,
    employees: BTreeMap<u64, u64>,
    sites: BTreeMap<String, u64>,
    #[serde(skip)]
    delivered: BTreeMap<String, u64>,
    deadlines: BTreeSet<(u64, u64)>,
    requests: BTreeMap<String, u64>,
}
fn valid_batch(input: &str, output: &str, units: u32) -> bool {
    matches!(
        (input, output, units),
        ("minecraft:wheat", "create:wheat_flour", 1..=3)
            | ("minecraft:cobblestone", "minecraft:gravel", 1)
            | ("minecraft:terracotta", "minecraft:red_sand", 1)
    )
}

impl Labor {
    fn end(&mut self, id: u64, status: Status) {
        let v = self.records.get_mut(&id).unwrap();
        if let Some(worker) = v.worker {
            self.employees.remove(&worker);
        }
        if let Some(index) = self.by_town.get_mut(&v.town) {
            index.remove(&id);
        }
        self.sites.remove(&v.store);
        self.deadlines.remove(&(v.until, id));
        if matches!(status, Status::Paid(_)) {
            self.delivered.insert(v.store.clone(), id);
        }
        v.status = status;
    }
    pub fn expire(&mut self, now: u64) {
        while let Some(&(until, id)) = self.deadlines.first() {
            if until > now {
                break;
            }
            self.end(id, Status::Expired);
        }
    }
    pub fn busy(&self, firm: u64) -> bool {
        self.sites.values().any(|id| self.records[id].firm == firm)
    }
    pub fn status(&self, id: u64) -> Option<&Status> {
        self.records.get(&id).map(|v| &v.status)
    }
}
impl Sim {
    pub fn mill_vacancy(
        &mut self,
        actor: Account,
        firm: u64,
        wage: u64,
        store: &str,
        o: &Order,
    ) -> Result<u64> {
        let input = o
            .company
            .as_ref()
            .map(|c| c.mill_input.as_str())
            .unwrap_or_default();
        if !matches!(
            input,
            "minecraft:wheat" | "minecraft:cobblestone" | "minecraft:terracotta"
        ) {
            return Err("unsupported mill input".into());
        }
        let e = self.manage(firm, actor)?;
        let town = e.town;
        let state = e.state;
        let l = &mut self.meta.labor;
        if let Some(id) = l.requests.get(&o.operation) {
            let v = &l.records[id];
            return if v.firm == firm && v.store == store && v.wage == wage && v.input == input {
                Ok(*id)
            } else {
                Err("vacancy conflict".into())
            };
        }
        if state != State::Active
            || !crate::sim::uuid(store)
            || !crate::sim::uuid(&o.operation)
            || l.records.len() >= 65536
            || l.sites.contains_key(store)
            || wage == 0
            || self.meta.ledger.funds(Account::Enterprise(firm))[1] < wage
        {
            return Err("inactive, busy or unfunded mill".into());
        }
        let until = self
            .meta
            .clock
            .tick
            .checked_add(2400)
            .ok_or("time overflow")?;
        let id = l.records.len() as u64 + 1;
        l.records.insert(
            id,
            Vacancy {
                id,
                firm,
                wage,
                input: input.into(),
                output: None,
                town,
                until,
                store: store.into(),
                dim: o.dim.clone(),
                pos: [o.x, o.y.saturating_sub(1), o.z],
                worker: None,
                status: Status::Open,
            },
        );
        l.requests.insert(o.operation.clone(), id);
        l.by_town.entry(town).or_default().insert(id);
        l.sites.insert(store.into(), id);
        l.deadlines.insert((until, id));
        Ok(id)
    }
    pub fn cancel_vacancy(&mut self, actor: Account, id: u64) -> Result<()> {
        let v = self.meta.labor.records.get(&id).ok_or("vacancy missing")?;
        self.manage(v.firm, actor)?;
        if v.status != Status::Open {
            return Err("already assigned or closed".into());
        }
        self.meta.labor.end(id, Status::Cancelled);
        Ok(())
    }
    pub fn recruit(&mut self, v: &Presence, p: &mut Profile) -> Result<bool> {
        let now = self.meta.clock.tick;
        let l = &mut self.meta.labor;
        let employee = p.id;
        let mut dirty = false;
        if let Some(&id) = l.employees.get(&employee) {
            let job = &l.records[&id];
            if let Status::Hired { hold, .. } = job.status {
                let account = Account::Enterprise(job.firm);
                if v.completed_shift == id {
                    if !valid_batch(&job.input, &v.mill_output, v.mill_units) {
                        self.meta.ledger.cancel(account, hold)?;
                        l.end(id, Status::ReceiptMismatch);
                        return Ok(true);
                    }
                    let tx = self.meta.ledger.next_id()?;
                    self.meta.ledger.capture(now, account, hold, tx)?;
                    l.records.get_mut(&id).unwrap().output =
                        Some((v.mill_output.clone(), v.mill_units));
                    l.end(id, Status::Paid(tx));
                    return Ok(true);
                }
                if matches!(p.status.as_str(), "DEATH" | "REMOVE") {
                    self.meta.ledger.cancel(account, hold)?;
                    l.end(id, Status::Cancelled);
                    return Ok(true);
                }
            }
        }
        if p.lod != 0
            || v.baby
            || v.danger
            || v.sleeping
            || v.raider
            || p.job == "teacher"
            || !matches!(p.status.as_str(), "SPAWN" | "UPDATE" | "LOAD")
        {
            return Ok(false);
        }
        if !l.employees.contains_key(&employee) {
            let Some(index) = l.by_town.get(&p.town_id) else {
                return Ok(false);
            };
            let resident = self.db.get::<Resident>(Id(employee)).ok_or("no worker")?;
            let spec = &crate::professions::jobs()["worker"];
            if !spec.eligible(&resident.person, "mill") {
                return Ok(false);
            }
            let choice = index
                .iter()
                .take(32)
                .filter_map(|id| {
                    let j = &l.records[id];
                    let distance = j.pos[0]
                        .abs_diff(v.x)
                        .saturating_add(j.pos[1].abs_diff(v.y))
                        .saturating_add(j.pos[2].abs_diff(v.z));
                    if distance > 24
                        || j.dim != v.dim
                        || j.until <= now.saturating_add(640)
                        || self.meta.companies.get(j.firm).ok()?.state != State::Active
                        || self.meta.ledger.funds(Account::Enterprise(j.firm))[1] < j.wage
                    {
                        return None;
                    }
                    let score = i128::from(j.wage) * 10
                        - i128::from(distance) * (1 + i128::from(resident.person.traits[3] / 20))
                        + i128::from(resident.person.skills[spec.skill])
                        + if resident.person.preference as usize == spec.skill {
                            10
                        } else {
                            0
                        };
                    Some((score, std::cmp::Reverse(*id)))
                })
                .max();
            let Some((_, std::cmp::Reverse(id))) = choice else {
                return Ok(false);
            };
            let job = l.records.get_mut(&id).unwrap();
            let hold = self.meta.ledger.next_hold()?;
            self.meta.ledger.reserve(Hold {
                id: hold,
                owner: Account::Enterprise(job.firm),
                recipient: Account::Citizen(employee),
                amount: job.wage,
                purpose: format!("shift {id}"),
                until: job.until,
            })?;
            job.status = Status::Hired {
                worker: employee,
                hold,
            };
            job.worker = Some(employee);
            l.employees.insert(employee, id);
            l.by_town.get_mut(&job.town).unwrap().remove(&id);
            dirty = true;
        }
        let j = &l.records[&l.employees[&employee]];
        p.job = "worker".into();
        p.goal = "work".into();
        p.shift = Some(Shift {
            id: j.id,
            store: j.store.clone(),
            dim: j.dim.clone(),
            x: j.pos[0],
            y: j.pos[1],
            z: j.pos[2],
            deadline: j.until,
            mill_input: j.input.clone(),
        });
        Ok(dirty)
    }
}

impl Sim {
    pub(crate) fn audit_labor(&self) -> Result<()> {
        let l = &self.meta.labor;
        let mut sites = BTreeMap::new();
        let mut staff = BTreeMap::new();
        let mut deadlines = BTreeSet::new();
        let mut region = BTreeMap::<u64, BTreeSet<u64>>::new();
        if l.requests.len() != l.records.len()
            || l.requests.values().copied().collect::<BTreeSet<_>>()
                != l.records.keys().copied().collect()
        {
            return Err("job index".into());
        }
        for (&i, v) in &l.records {
            match (&v.status, &v.output) {
                (Status::Paid(_), Some((output, units)))
                    if valid_batch(&v.input, output, *units) => {}
                (Status::Paid(_), None) if v.input.is_empty() => {} // legacy wage without quantities
                (Status::Paid(_), _) | (_, Some(_)) => {
                    return Err("invalid production receipt".into());
                }
                _ => {}
            }
            if v.id != i || v.wage == 0 || self.meta.companies.get(v.firm)?.town != v.town {
                return Err("invalid job".into());
            }
            match v.status {
                Status::Open => {
                    region.entry(v.town).or_default().insert(i);
                }
                Status::Hired { worker, hold } => {
                    let h = self.meta.ledger.held(hold).ok_or("missing wage hold")?;
                    if v.worker != Some(worker)
                        || staff.insert(worker, i).is_some()
                        || h.amount != v.wage
                        || h.until != v.until
                        || h.owner != Account::Enterprise(v.firm)
                        || h.recipient != Account::Citizen(worker)
                        || h.purpose != format!("shift {i}")
                    {
                        return Err("wage contract".into());
                    }
                }
                _ => continue,
            }
            if sites.insert(v.store.clone(), i).is_some() {
                return Err("double assignment".into());
            }
            deadlines.insert((v.until, i));
        }
        if sites != l.sites
            || staff != l.employees
            || deadlines != l.deadlines
            || region
                .iter()
                .ne(l.by_town.iter().filter(|(_, r)| !r.is_empty()))
        {
            return Err("inconsistent vacancy index".into());
        }
        Ok(())
    }
}
#[test]
fn shift() {
    use crate::ledger::BASE;
    let mut s = Sim::new(Default::default(), "headless".into()).unwrap();
    let owner = Account::Citizen(s.first().0.0);
    let uuid = "33333333-3333-3333-3333-333333333333";
    let site = "12345678-2222-3333-4444-555555555555";
    let firm = s.found_company(owner, 10, "Mill", uuid).unwrap();
    let o = Order {
        operation: uuid.into(),
        company: Some(crate::wire::CompanyCommand {
            mill_input: "minecraft:wheat".into(),
            ..Default::default()
        }),
        dim: "m:flat".into(),
        ..Default::default()
    };
    assert!(s.mill_vacancy(owner, firm, 10, site, &o).is_err());
    s.meta
        .ledger
        .post(
            0,
            crate::ledger::Order {
                id: 1,
                currency: BASE,
                from: Account::Issuer,
                to: Account::Enterprise(firm),
                amount: 20,
                reason: "seed".into(),
            },
        )
        .unwrap();
    s.mill_vacancy(owner, firm, 10, site, &o).unwrap();
    let mut obs = Presence {
        event: crate::wire::presence::Event::Spawn as i32,
        uuid: uuid.into(),
        dim: "m:flat".into(),
        health: 20.,
        ..Default::default()
    };
    let mut p = s.observe_person(&obs).unwrap().0;
    p.town_id = 10;
    assert!(s.recruit(&obs, &mut p).unwrap());
    s.validate().unwrap();
    assert_eq!(s.meta.ledger.funds(Account::Enterprise(firm)), [20, 10, 10]);
    obs.completed_shift = 1;
    obs.mill_output = "minecraft:gravel".into();
    obs.mill_units = 1;
    let saved = s.meta.clone();
    assert!(s.recruit(&obs, &mut p).unwrap());
    assert_eq!(s.meta.labor.status(1), Some(&Status::ReceiptMismatch));
    assert_eq!(s.meta.ledger.funds(Account::Enterprise(firm)), [20, 20, 0]);
    s.validate().unwrap();
    s.meta = saved;
    assert_eq!(s.meta.ledger.funds(Account::Enterprise(firm)), [20, 10, 10]);
    obs.mill_output = "create:wheat_flour".into();
    s.recruit(&obs, &mut p).unwrap();
    s.recruit(&obs, &mut p).unwrap();
    assert_eq!(s.meta.ledger.balance(Account::Citizen(p.id)), 10);
    assert_eq!(s.meta.ledger.cashflow(firm), (0, 10));
    let nation = s.first().1.0;
    s.fiscal_law(
        nation,
        crate::budget::Rates {
            income: 1000,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(s.income_tax(1).unwrap(), 1);
    assert_eq!(s.income_tax(1).unwrap(), 0);
    assert_eq!(s.meta.ledger.balance(Account::Citizen(p.id)), 9);
    s.validate().unwrap();
}

impl Labor {
    pub fn rebuild_deliveries(&mut self) {
        self.delivered.clear();
        for (&id, v) in &self.records {
            if matches!(v.status, Status::Paid(_)) {
                self.delivered.insert(v.store.clone(), id);
            }
        }
    }
    pub fn produced(&self, firm: u64, store: &str, worker: Account, product: &str) -> bool {
        self.delivered
            .get(store)
            .and_then(|id| self.records.get(id))
            .is_some_and(|j| {
                j.firm == firm
                    && j.worker.map(Account::Citizen) == Some(worker)
                    && (product == "minecraft:bread"
                        || j.output.as_ref().is_some_and(|(item, _)| item == product))
            })
    }
}
impl Labor {
    pub(crate) fn paid_shift(&self, id: u64) -> Result<(u64, u64, u64)> {
        let v = self.records.get(&id).ok_or("unknown shift")?;
        if !matches!(v.status, Status::Paid(_)) {
            return Err("unpaid shift".into());
        }
        Ok((v.town, v.worker.ok_or("no employee")?, v.wage))
    }
}

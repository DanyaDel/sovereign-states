use crate::{
    Result,
    clock::{Clock, Event, System},
    store::{Id, Store},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Citizen {
    pub home: Id,
    pub nation: Id,
    pub ideology: Id,
    pub profession: u16,
    pub need: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Household {
    pub settlement: Id,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settlement {
    pub region: Id,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Region {
    pub nation: Id,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nation {
    pub name: String,
    pub ideology: Id,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerCitizen {
    pub uuid: String,
    pub nation: Id,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ideology {
    pub name: String,
    pub axes: BTreeMap<String, i16>,
    pub principles: Vec<String>,
    pub parents: Vec<Id>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub seed: u64,
    pub population: u32,
    pub towns: u32,
    pub nations: u32,
    pub period: u64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            seed: 42,
            population: 1000,
            towns: 10,
            nations: 3,
            period: 20,
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Meta {
    #[serde(default)]
    pub budget: crate::budget::Budget,
    #[serde(default)]
    pub offline: crate::offline::Vault,
    #[serde(default)]
    pub labor: crate::labor::Labor,
    #[serde(default)]
    pub companies: crate::enterprise::Companies,
    #[serde(default)]
    pub trades: crate::trade::Book,
    #[serde(default)]
    pub property: crate::property::Registry,
    #[serde(default)]
    pub ledger: crate::ledger::Ledger,
    #[serde(default)]
    pub applications: BTreeMap<String, u64>,
    #[serde(default)]
    pub passports: BTreeMap<String, u64>,
    #[serde(default)]
    pub schools: BTreeMap<u64, crate::school::School>,
    #[serde(default)]
    pub life: crate::person::Life,
    #[serde(default)]
    pub atlas: crate::territory::Atlas,
    pub config: Config,
    pub clock: Clock,
    pub census: u64,
    pub world: String,
    pub checkpoint: u64,
}
pub struct Sim {
    pub living: u32,
    pub registry: BTreeMap<String, Id>,
    pub meta: Meta,
    pub(crate) db: Store,
}
fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^ (x >> 27)
}
pub fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit() && !b.is_ascii_uppercase()
            }
        })
}
fn workers() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .expect("workers")
    })
}
impl Sim {
    pub fn citizenship(&self, s: &str) -> u64 {
        if let Some(n) = self.meta.passports.get(s) {
            return *n;
        }
        self.db
            .world
            .query::<&PlayerCitizen>()
            .iter()
            .find(|p| p.uuid == s)
            .map_or(0, |p| p.nation.0)
    }
    pub fn player_count(&self) -> u32 {
        self.db.world.query::<&PlayerCitizen>().iter().count() as u32
    }
    pub fn new(c: Config, world: String) -> Result<Self> {
        if (c.population, c.towns, c.nations) != (0, 0, 0)
            && (!(1..=1_000_000).contains(&c.population)
                || !(1..=10000).contains(&c.towns)
                || !(1..=c.towns).contains(&c.nations))
        {
            return Err("invalid scale".into());
        }
        let mut clock = Clock::default();
        clock.schedule(c.period, 1, System::Needs, c.period)?;
        clock.schedule(24000, 2, System::Census, 24000)?;
        let mut db = Store::default();
        let mut roots = vec![];
        for (name, value) in [("Local", 70), ("Union", -40)] {
            roots.push(db.insert(Ideology {
                name: name.into(),
                axes: BTreeMap::from([("autonomy".into(), value)]),
                principles: vec![],
                parents: vec![],
            })?);
        }
        let hybrid = db.insert(Ideology {
            name: "Civic".into(),
            axes: BTreeMap::from([("autonomy".into(), 45), ("trade".into(), 60)]),
            principles: vec!["free_association".into()],
            parents: roots,
        })?;
        let mut regions = vec![];
        for i in 0..c.nations {
            let nation = db.insert(Nation {
                name: format!("Nation {}", i + 1),
                ideology: hybrid,
            })?;
            regions.push((db.insert(Region { nation })?, nation));
        }
        let mut towns = vec![];
        for i in 0..c.towns {
            let (region, nation) = regions[(i % c.nations) as usize];
            towns.push((db.insert(Settlement { region })?, nation));
        }
        for i in 0..c.population.div_ceil(4) {
            let (settlement, nation) = towns[(i % c.towns) as usize];
            let home = db.insert(Household { settlement })?;
            for k in i * 4..(i * 4 + 4).min(c.population) {
                let v = mix(c.seed.wrapping_add(k as u64));
                db.insert(Citizen {
                    home,
                    nation,
                    ideology: hybrid,
                    profession: (v % 29) as u16,
                    need: ((v >> 16) % 1000) as u16,
                })?;
            }
        }
        Ok(Self {
            living: 0,
            registry: Default::default(),
            db,
            meta: Meta {
                budget: Default::default(),
                offline: Default::default(),
                labor: Default::default(),
                companies: Default::default(),
                trades: Default::default(),
                property: Default::default(),
                ledger: Default::default(),
                applications: Default::default(),
                passports: Default::default(),
                schools: Default::default(),
                life: Default::default(),
                atlas: Default::default(),
                config: c,
                world,
                clock,
                census: 0,
                checkpoint: 0,
            },
        })
    }
    pub fn register(&mut self, s: &str) -> Result<Id> {
        if !uuid(s) {
            return Err("invalid UUID".into());
        }
        if let Some((id, _)) = self
            .db
            .world
            .query::<(&Id, &PlayerCitizen)>()
            .iter()
            .find(|(_, p)| p.uuid == s)
        {
            return Ok(*id);
        }
        let nation = self
            .db
            .world
            .query::<(&Id, &Nation)>()
            .iter()
            .map(|(i, _)| *i)
            .min()
            .unwrap_or(Id(0));
        self.db.insert(PlayerCitizen {
            uuid: s.into(),
            nation,
        })
    }
    pub fn ideology(&mut self, i: Ideology) -> Result<Id> {
        if i.name.is_empty()
            || i.axes.is_empty()
            || i.axes.values().any(|v| !(-100..=100).contains(v))
            || i.parents
                .iter()
                .any(|&p| self.db.get::<Ideology>(p).is_none())
        {
            return Err("invalid ideology".into());
        }
        self.db.insert(i)
    }
    pub fn advance(&mut self, delta: u64, budget: usize, step: bool) -> Result<bool> {
        let Self {
            db, meta, registry, ..
        } = self;
        let mut apply = |e: Event| match e.system {
            System::Personal(id) => {
                if let Some(e) = db.entity(id)
                    && let Ok(mut c) = db.world.get::<&mut Citizen>(e)
                {
                    c.need = c.need.saturating_sub(1);
                }
            }
            System::Census => {
                meta.census = db.world.query_mut::<&Citizen>().into_iter().count() as u64
            }
            System::Needs => {
                let people = db.world.query_mut::<&mut crate::population::Resident>();
                let update_person =
                    |r: &mut crate::population::Resident| r.update(meta.config.period, &meta.life);
                if registry.len() >= 100000 {
                    workers().install(|| {
                        people
                            .into_iter_batched(2048)
                            .par_bridge()
                            .for_each(|batch| batch.for_each(update_person))
                    });
                } else {
                    people.into_iter().for_each(update_person)
                }
                crate::school::teach(db, &mut meta.schools, e.at, meta.life.school_period);
                let update = |p: &mut Citizen| p.need = (p.need + 1 + p.profession % 3) % 1000;
                let q = db.world.query_mut::<&mut Citizen>();
                if meta.config.population >= 100_000 {
                    workers().install(|| {
                        q.into_iter_batched(8192)
                            .par_bridge()
                            .for_each(|batch| batch.for_each(update))
                    });
                } else {
                    q.into_iter().for_each(update);
                }
            }
        };
        let done = if step {
            meta.clock.step(apply)
        } else {
            meta.clock.advance(delta, budget, &mut apply)
        }?;
        meta.ledger.expire(meta.clock.tick);
        meta.trades.expire(meta.clock.tick);
        meta.labor.expire(meta.clock.tick);
        Ok(done)
    }
    pub fn first(&self) -> (Id, Id) {
        let citizens = self
            .db
            .world
            .query::<(&Id, &Citizen)>()
            .iter()
            .map(|(id, _)| *id)
            .min();
        let nations = self
            .db
            .world
            .query::<(&Id, &Nation)>()
            .iter()
            .map(|(id, _)| *id)
            .min();
        (citizens.unwrap_or(Id(0)), nations.unwrap_or(Id(0)))
    }
    pub fn validate(&self) -> Result<()> {
        self.meta.atlas.validate()?;
        self.audit_titles()?;
        self.audit_companies()?;
        self.audit_labor()?;
        self.audit_budget()?;
        self.meta.offline.validate()?;
        self.meta.ledger.audit(self.meta.clock.tick)?;
        self.meta.trades.validate(&self.meta.ledger)?;
        if self.meta.ledger.owners().any(|a| !self.owner_exists(a)) {
            return Err("unknown account owner".into());
        }
        self.validate_population()?;
        let w = &self.db.world;
        let cfg = &self.meta.config;
        if (cfg.population, cfg.towns, cfg.nations) != (0, 0, 0)
            && (!(1..=1_000_000).contains(&cfg.population)
                || !(1..=10000).contains(&cfg.towns)
                || !(1..=cfg.towns).contains(&cfg.nations))
            || cfg.period == 0
            || self.meta.world.is_empty()
            || w.query::<&Region>().iter().count() != cfg.nations as usize
            || w.query::<&Household>().iter().count() != cfg.population.div_ceil(4) as usize
            || !self.meta.clock.valid()
            || !self.meta.clock.recurs(System::Needs, cfg.period)
            || !self.meta.clock.recurs(System::Census, 24000)
            || w.query::<&Citizen>().iter().count() != self.meta.config.population as usize
            || w.query::<&Settlement>().iter().count() != self.meta.config.towns as usize
            || w.query::<&Nation>().iter().count() != self.meta.config.nations as usize
        {
            return Err("count or clock".into());
        }
        let mut seen = std::collections::HashSet::new();
        for p in w.query::<&PlayerCitizen>().iter() {
            if !uuid(&p.uuid)
                || !seen.insert(p.uuid.clone())
                || (cfg.nations == 0 && p.nation != Id(0))
                || (cfg.nations != 0 && self.db.get::<Nation>(p.nation).is_none())
            {
                return Err("player".into());
            }
        }
        for (id, i) in w.query::<(&Id, &Ideology)>().iter() {
            if i.name.is_empty()
                || i.axes.is_empty()
                || i.axes.values().any(|v| !(-100..=100).contains(v))
                || i.parents
                    .iter()
                    .any(|p| p >= id || self.db.get::<Ideology>(*p).is_none())
            {
                return Err("ideology".into());
            }
        }
        for n in w.query::<&Nation>().iter() {
            self.db
                .get::<Ideology>(n.ideology)
                .ok_or("nation ideology")?;
        }
        for r in w.query::<&Region>().iter() {
            self.db.get::<Nation>(r.nation).ok_or("region nation")?;
        }
        for s in w.query::<&Settlement>().iter() {
            self.db.get::<Region>(s.region).ok_or("town region")?;
        }
        for h in w.query::<&Household>().iter() {
            self.db.get::<Settlement>(h.settlement).ok_or("home town")?;
        }
        for c in w.query::<&Citizen>().iter() {
            let h = self.db.get::<Household>(c.home).ok_or("home")?;
            let s = self.db.get::<Settlement>(h.settlement).ok_or("town")?;
            let r = self.db.get::<Region>(s.region).ok_or("region")?;
            if r.nation != c.nation
                || c.need >= 1000
                || self.db.get::<Ideology>(c.ideology).is_none()
            {
                return Err("broken citizen".into());
            }
        }
        Ok(())
    }
}
#[test]
fn relationships() {
    let mut s = Sim::new(Config::default(), "test".into()).unwrap();
    let u = "11111111-2222-3333-4444-555555555555";
    assert_eq!(s.register(u), s.register(u));
    s.advance(40, 5, false).unwrap();
    s.validate().unwrap();
    let home = s.db.get::<Citizen>(s.first().0).unwrap().home;
    s.db.remove(home).unwrap();
    assert!(s.validate().is_err());
}
#[test]
fn individual_job() {
    let mut s = Sim::new(Config::default(), "test".into()).unwrap();
    let id = s.first().0;
    let before = s.db.get::<Citizen>(id).unwrap().need;
    s.meta
        .clock
        .schedule(1, 0, System::Personal(id), 0)
        .unwrap();
    s.advance(1, 1, false).unwrap();
    assert_eq!(
        s.db.get::<Citizen>(id).unwrap().need,
        before.saturating_sub(1)
    );
}

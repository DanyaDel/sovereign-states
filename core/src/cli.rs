use crate::{Result, sim::*, store::Id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;

#[derive(Serialize, Deserialize)]
pub enum Row {
    Resident(Box<crate::population::Resident>),
    Citizen(Citizen),
    Household(Household),
    Settlement(Settlement),
    Region(Region),
    Nation(Nation),
    Ideology(Box<Ideology>),
    PlayerCitizen(PlayerCitizen),
}
#[derive(Serialize, Deserialize)]
pub struct Snapshot<M = Meta> {
    #[serde(default)]
    pub generation: u64,
    pub meta: M,
    pub next: u64,
    pub rows: Vec<(Id, Row)>,
}
impl Sim {
    pub fn snapshot(&self) -> Snapshot<&Meta> {
        let mut rows = Vec::with_capacity(self.db.world.len() as usize);
        macro_rules! collect {
            ($($t:ident),*) => {
                $(for (id,data) in self.db.world.query::<(&Id,&$t)>().iter(){
                    rows.push((*id,Row::$t(data.clone())));
                })*
            }
        }
        collect!(
            Citizen,
            Household,
            Settlement,
            Region,
            Nation,
            PlayerCitizen
        );
        for (id, i) in self.db.world.query::<(&Id, &Ideology)>().iter() {
            rows.push((*id, Row::Ideology(Box::new(i.clone()))));
        }
        for (id, p) in self
            .db
            .world
            .query::<(&Id, &crate::population::Resident)>()
            .iter()
        {
            rows.push((*id, Row::Resident(Box::new(p.clone()))));
        }
        rows.sort_unstable_by_key(|r| r.0);
        Snapshot {
            generation: 0,
            meta: &self.meta,
            next: self.db.next(),
            rows,
        }
    }
    pub fn stats(&self) -> Value {
        let (citizen, nation) = self.first();
        let mut needs = 0u64;
        for p in self.db.world.query::<&Citizen>().iter() {
            needs += u64::from(p.need);
        }
        json!({
            "world":self.meta.world, "tick":self.meta.clock.tick, "paused":self.meta.clock.paused,
            "citizens":self.meta.config.population, "nations":self.meta.config.nations,
            "settlements":self.meta.config.towns, "entities":self.db.world.len(),
            "census":self.meta.census, "needs":needs, "first_citizen":citizen,
            "first_nation":nation, "players":self.player_count(),"checkpoint":self.meta.checkpoint
        })
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub config: Config,
    pub actions: Vec<Action>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Post(crate::ledger::Order),
    Balance(crate::ledger::Account),
    History(usize),
    Pause,
    Resume,
    Advance(u64),
    Step,
    Register(String),
    Ideology(Ideology),
    Citizen(Id),
    Nation(Id),
    Stats,
    Validate,
    Export,
}
pub fn execute(s: &mut Sim, actions: Vec<Action>) -> Result<Vec<Value>> {
    if actions.len() > 1024 {
        return Err("action limit".into());
    }
    let mut output = vec![];
    for a in actions {
        match a {
            Action::Post(o) => {
                if !s.owner_exists(o.from) || !s.owner_exists(o.to) {
                    return Err("unknown owner".into());
                }
                output.push(json!(s.meta.ledger.post(s.meta.clock.tick, o)?))
            }
            Action::Balance(a) => {
                if !s.owner_exists(a) {
                    return Err("unknown owner".into());
                }
                output.push(json!({"balance":s.meta.ledger.balance(a)}))
            }
            Action::History(n) => output.push(json!(s.meta.ledger.history(n))),
            Action::Pause => s.meta.clock.paused = true,
            Action::Resume => s.meta.clock.paused = false,
            Action::Step => {
                s.advance(1, 1, true)?;
            }
            Action::Advance(n) => {
                if !s.meta.clock.paused && !s.advance(n, 4096, false)? {
                    return Err("event budget exceeded".into());
                }
            }
            Action::Register(u) => output.push(json!({"player":s.register(&u)?})),
            Action::Ideology(i) => output.push(json!({"ideology":s.ideology(i)?})),
            Action::Citizen(id) => output.push(
                json!({"id":id,"citizen":&*s.db.get::<Citizen>(id).ok_or("citizen missing")?}),
            ),
            Action::Nation(id) => {
                let nation = s.db.get::<Nation>(id).ok_or("nation missing")?;
                let n =
                    s.db.world
                        .query::<&Citizen>()
                        .iter()
                        .filter(|p| p.nation == id)
                        .count();
                output.push(json!({"id":id,"nation":&*nation,"citizens":n}));
            }
            Action::Stats => output.push(s.stats()),
            Action::Validate => {
                s.validate()?;
                output.push(json!({"valid":true}));
            }
            Action::Export => {
                if !output.is_empty() {
                    return Err("export must be first output".into());
                }
                output.push(json!(s.snapshot()));
            }
        }
    }
    Ok(output)
}
fn run() -> Result<Value> {
    let args: Vec<_> = std::env::args().skip(2).collect();
    let mut input = String::new();
    std::io::stdin()
        .take(1_048_577)
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > 1_048_576 {
        return Err("input limit".into());
    }
    let mut save = None;
    let (mut s, actions) = match args.as_slice() {
        [op] if op == "replay" => {
            let sc: Scenario = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            (Sim::new(sc.config, "headless".into())?, sc.actions)
        }
        [op, path] if op == "create-world" || op == "load-world" => {
            let mut file = crate::save::Save::open(std::path::Path::new(path))?;
            let pair = if op == "create-world" {
                if file.exists() {
                    return Err("world exists".into());
                }
                let sc: Scenario = serde_json::from_str(&input).map_err(|e| e.to_string())?;
                (Sim::new(sc.config, "headless".into())?, sc.actions)
            } else {
                let s = file.load()?;
                if s.meta.world != "headless" {
                    return Err("Minecraft save".into());
                }
                (s, serde_json::from_str(&input).map_err(|e| e.to_string())?)
            };
            if op == "create-world"
                || pair.1.iter().any(|a| {
                    matches!(
                        a,
                        Action::Advance(_)
                            | Action::Step
                            | Action::Post(_)
                            | Action::Pause
                            | Action::Resume
                            | Action::Register(_)
                            | Action::Ideology(_)
                    )
                })
            {
                save = Some(file);
            }
            pair
        }
        _ => return Err("replay | create-world DIR | load-world DIR".into()),
    };
    let output = execute(&mut s, actions)?;
    s.validate()?;
    if let Some(mut file) = save {
        s.meta.checkpoint = s
            .meta
            .checkpoint
            .checked_add(1)
            .ok_or("checkpoint overflow")?;
        file.checkpoint(&mut s)?;
    }
    Ok(json!({"version":1,"stats":s.stats(),"output":output}))
}
pub fn main_cli() {
    match run() {
        Ok(v) => println!("{v}"),
        Err(e) => {
            println!("{}", json!({"error":e}));
            std::process::exit(1)
        }
    }
}

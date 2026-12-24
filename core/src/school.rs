use crate::{
    Result,
    population::Resident,
    sim::Sim,
    store::{Id, Store},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Serialize, Deserialize)]
pub struct School {
    pub teacher: Id,
    pub dim: String,
    pub pos: [i32; 3],
    pub capacity: usize,
    pub last: u64,
    pub lessons: u64,
}
impl Sim {
    pub fn school(&mut self, teacher: u64, d: &str, pos: [i32; 3]) -> Result<u64> {
        let town = self
            .meta
            .atlas
            .cell(d, pos[0].div_euclid(16), pos[2].div_euclid(16))
            .and_then(|c| c.land.municipality)
            .ok_or("no town")?;
        let e = self.db.entity(Id(teacher)).ok_or("unknown teacher")?;
        let mut r = self
            .db
            .world
            .get::<&mut Resident>(e)
            .map_err(|_| "not resident")?;
        if r.dim != d
            || r.lod == 2
            || r.person.age < 18
            || r.person.home != town
            || self.meta.schools.contains_key(&town)
        {
            return Err("need local adult and free school".into());
        }
        if r.job == "minecraft:librarian" {
            r.person.education = r.person.education.max(2);
            r.person.skills[0] = r.person.skills[0].max(10)
        }
        if !crate::professions::jobs()["teacher"].eligible(&r.person, "school") {
            return Err("teacher qualification required".into());
        }
        r.person.employment = "teacher".into();
        r.person.workplace = town;
        self.meta.schools.insert(
            town,
            School {
                teacher: Id(teacher),
                dim: d.into(),
                pos,
                capacity: 16,
                last: self.meta.clock.tick,
                lessons: 0,
            },
        );
        Ok(town)
    }
}
pub fn teach(db: &mut Store, schools: &mut BTreeMap<u64, School>, now: u64, period: u64) {
    for (&town, s) in schools {
        if now.saturating_sub(s.last) < period.max(20) {
            continue;
        }
        s.last = now;
        if !db.get::<Resident>(s.teacher).is_some_and(|r| {
            r.active() && r.person.home == town && r.person.employment == "teacher"
        }) {
            continue;
        }
        let mut students: Vec<_> = db
            .world
            .query::<(&Id, &Resident)>()
            .iter()
            .filter(|(_, r)| r.active() && r.person.home == town && (6..18).contains(&r.person.age))
            .map(|(i, _)| *i)
            .collect();
        students.sort_unstable_by_key(|i| i.0);
        if students.is_empty() {
            continue;
        }
        let start = (s.lessons as usize * s.capacity) % students.len();
        students.rotate_left(start);
        s.lessons += 1;
        for i in students.into_iter().take(s.capacity) {
            let mut r = db
                .world
                .get::<&mut Resident>(db.entity(i).unwrap())
                .unwrap();
            let p = &mut r.person;
            let k = p.preference as usize;
            p.skills[k] = p.skills[k].saturating_add(5).min(100);
            p.education = (p.skills[k] / 5).min(2);
            p.goal = "study".into();
        }
    }
}
#[test]
fn lesson() {
    use crate::wire::Presence;
    let mut s = Sim::new(Default::default(), "w".into()).unwrap();
    s.meta.atlas.observe("m:w", [0; 3], 64, 1, true).unwrap();
    let mut v = Presence {
        dim: "m:w".into(),
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        job: "minecraft:librarian".into(),
        ..Default::default()
    };
    let t = s.observe_person(&v).unwrap().0.id;
    let town = s.school(t, "m:w", [0; 3]).unwrap();
    v.uuid = "22222222-2222-3333-4444-555555555555".into();
    v.baby = true;
    let child = s.observe_person(&v).unwrap().0.id;
    s.meta.life.ticks_per_year = 20;
    s.meta.life.school_period = 120;
    s.advance(120, 10, false).unwrap();
    assert_eq!(s.db.get::<Resident>(Id(child)).unwrap().person.education, 1);
    use crate::ledger::{Account, BASE, Order};
    assert!(s.school_payroll(town, 5).is_err());
    s.meta
        .ledger
        .post(
            120,
            Order {
                id: 1,
                currency: BASE,
                from: Account::Issuer,
                to: Account::Municipality(town),
                amount: 50,
                reason: "seed".into(),
            },
        )
        .unwrap();
    assert_eq!(s.school_payroll(town, 5).unwrap(), 5);
    assert_eq!(s.school_payroll(town, 5).unwrap(), 0);
    assert_eq!(s.meta.ledger.balance(Account::Citizen(t)), 5);
    s.validate().unwrap();
}

use crate::{
    Result,
    sim::{Sim, uuid},
    store::Id,
    wire::{Presence, Profile, presence::Event},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Resident {
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub deliveries: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub raider: bool,
    pub person: crate::person::Person,
    pub uuid: String,
    pub status: String,
    pub dim: String,
    pub pos: [i32; 3],
    pub health: f32,
    pub job: String,
    pub lod: u8,
    pub elapsed: u64,
}
impl Sim {
    pub fn observe_person(&mut self, v: &Presence) -> Result<(Profile, bool)> {
        if !uuid(&v.uuid)
            || !v.dim.contains(':')
            || v.dim.len() > 128
            || !v.health.is_finite()
            || v.job.len() > 96
        {
            return Err("invalid presence".into());
        }
        let event = Event::try_from(v.event).map_err(|_| "unknown lifecycle")?;
        let mut dirty = false;
        let id = if let Some(id) = self.registry.get(&v.uuid) {
            *id
        } else {
            let id = self.db.insert(Resident {
                deliveries: 0,
                raider: v.raider,
                person: crate::person::Person::new(self.meta.config.seed, v, self.db.next()),
                uuid: v.uuid.clone(),
                status: "new".into(),
                dim: v.dim.clone(),
                pos: [0; 3],
                health: v.health,
                job: v.job.clone(),
                lod: 2,
                elapsed: 0,
            })?;
            self.registry.insert(v.uuid.clone(), id);
            dirty = true;
            id
        };
        let family = v
            .parents
            .first()
            .and_then(|u| self.registry.get(u))
            .and_then(|i| self.db.get::<Resident>(*i))
            .map(|r| (r.person.household, r.person.home, r.person.citizenship));
        let can_join = family.is_some_and(|(house, _, _)| {
            let limit = self.meta.life.household_capacity as usize;
            v.parents.len() == 2
                && self
                    .db
                    .get::<Resident>(id)
                    .is_some_and(|r| r.person.parents.is_empty())
                && self
                    .db
                    .world
                    .query::<&Resident>()
                    .iter()
                    .filter(|r| r.active() && r.person.household == house)
                    .take(limit)
                    .count()
                    < limit
        });
        let e = self.db.entity(id).unwrap();
        let mut p = self.db.world.get::<&mut Resident>(e).unwrap();
        let counted = p.status != "new" && p.active();
        if p.status != "DEATH" && !(p.status == "REMOVE" && event == Event::Update) {
            let physical = matches!(event, Event::Load | Event::Spawn | Event::Update);
            if physical || p.dim == v.dim {
                dirty |= !physical && p.status != event.as_str_name();
                p.status = event.as_str_name().into();
                p.lod = if physical { u8::from(v.distant) } else { 2 };
                p.health = v.health;
                p.job.clone_from(&v.job);
                if p.person.employment != "teacher" {
                    p.person.employment = crate::professions::mapped(&v.job);
                }
                p.dim.clone_from(&v.dim);
                p.pos = [v.x, v.y, v.z];
                if v.deliveries > p.deliveries {
                    p.deliveries = v.deliveries;
                    dirty = true;
                    p.person.skills[1] = p.person.skills[1].saturating_add(1).min(100);
                }
                if p.person.home == 0 {
                    p.person.home = self
                        .meta
                        .atlas
                        .cell(&v.dim, v.x.div_euclid(16), v.z.div_euclid(16))
                        .and_then(|c| c.land.municipality)
                        .unwrap_or(0);
                }
                if physical {
                    p.reside(v, &self.meta.atlas, self.meta.clock.tick);
                    if v.parents.len() == 2
                        && v.parents.iter().all(|u| uuid(u) && u != &v.uuid)
                        && p.person.parents.is_empty()
                    {
                        p.person.parents = v.parents.clone();
                        if let Some((family, home, nation)) = family {
                            if can_join {
                                p.person.household = family;
                            }
                            p.person.home = home;
                            p.person.citizenship = nation;
                        }
                        dirty = true;
                    }
                    if !v.baby {
                        p.person.age = p.person.age.max(18);
                    }
                    p.person
                        .plan(v, self.meta.clock.tick % 24000, self.meta.clock.tick);
                }
            }
        }
        if counted != p.active() {
            if counted {
                self.living -= 1
            } else {
                self.living += 1
            }
        }
        Ok((
            Profile {
                uuid: v.uuid.clone(),
                id: id.0,
                lod: p.lod.into(),
                status: p.status.clone(),
                deliveries: p.deliveries,
                town: self
                    .meta
                    .atlas
                    .towns
                    .get(&p.person.home)
                    .map_or_else(String::new, |t| t.name.clone()),
                nation: self
                    .meta
                    .atlas
                    .countries
                    .get(&p.person.citizenship)
                    .map_or_else(String::new, |n| n.name.clone()),
                ..p.person.card()
            },
            dirty,
        ))
    }
    pub fn rebuild_people(&mut self) -> Result<()> {
        for (id, p) in self.db.world.query_mut::<(&Id, &mut Resident)>() {
            if !uuid(&p.uuid) || self.registry.insert(p.uuid.clone(), *id).is_some() {
                return Err("duplicate UUID".into());
            }
            p.lod = 2;
            if p.active() {
                self.living += 1
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle() {
        let mut s = Sim::new(Default::default(), "world".into()).unwrap();
        let mut v = Presence {
            uuid: "11111111-1111-1111-1111-111111111111".into(),
            dim: "m:flat".into(),
            health: 20.,
            ..Default::default()
        };
        let id = s.observe_person(&v).unwrap().0.id;
        for event in [
            Event::Load,
            Event::Unload,
            Event::Transfer,
            Event::Spawn,
            Event::Death,
            Event::Update,
        ] {
            v.event = event.into();
            if event == Event::Spawn {
                v.dim = "m:end".into()
            }
            let card = s.observe_person(&v).unwrap().0;
            assert_eq!(card.id, id);
        }
        assert_eq!(s.observe_person(&v).unwrap().0.status, "DEATH");
        assert_eq!(s.registry.len(), 1);
    }
}

impl Resident {
    pub fn active(&self) -> bool {
        !matches!(self.status.as_str(), "DEATH" | "REMOVE" | "TRANSFER")
    }
    pub fn update(&mut self, delta: u64, life: &crate::person::Life) {
        if matches!(self.status.as_str(), "DEATH" | "REMOVE" | "TRANSFER") {
            return;
        }
        if (self.elapsed % 200) + delta >= 200 {
            self.person.metabolize();
        }
        let year = life.ticks_per_year.max(1);
        let before = self.elapsed / year;
        self.elapsed = self.elapsed.saturating_add(delta);
        self.person.age = self
            .person
            .age
            .saturating_add((self.elapsed / year - before).min(u32::MAX as u64) as u32);
        if self.person.age >= life.lifespan {
            self.person.goal = "retire".into();
        }
    }
}
#[test]
fn lod_reload() {
    let path = std::env::temp_dir().join(format!("lod-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let mut save = crate::save::Save::open(&path).unwrap();
    let mut s = Sim::new(Default::default(), "w".into()).unwrap();
    let mut v = Presence {
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        dim: "m:flat".into(),
        health: 18.,
        ..Default::default()
    };
    let id = s.observe_person(&v).unwrap().0.id;
    v.distant = true;
    assert_eq!(s.observe_person(&v).unwrap().0.lod, 1);
    v.event = Event::Unload.into();
    assert_eq!(s.observe_person(&v).unwrap().0.lod, 2);
    save.commit(&s).unwrap();
    let mut s = save.load().unwrap();
    s.advance(200, 20, false).unwrap();
    assert_eq!(s.db.get::<Resident>(Id(id)).unwrap().elapsed, 200);
    v.event = Event::Load.into();
    v.distant = false;
    let card = s.observe_person(&v).unwrap().0;
    assert_eq!((card.id, card.lod), (id, 0));
    drop(save);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn birth() {
    let mut s = Sim::new(Default::default(), "w".into()).unwrap();
    let mut v = Presence {
        dim: "m:flat".into(),
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        ..Default::default()
    };
    let parent = s.observe_person(&v).unwrap().0.id;
    let a = v.uuid.clone();
    v.uuid = "22222222-2222-3333-4444-555555555555".into();
    s.observe_person(&v).unwrap();
    v.parents = vec![a, v.uuid.clone()];
    v.baby = true;
    v.uuid = "33333333-2222-3333-4444-555555555555".into();
    let baby = s.observe_person(&v).unwrap().0;
    assert_eq!(baby.age, 0);
    assert_eq!(s.observe_person(&v).unwrap().0.id, baby.id);
    s.meta.life.ticks_per_year = 20;
    s.advance(360, 30, false).unwrap();
    let child = s.db.get::<Resident>(Id(baby.id)).unwrap();
    assert_eq!(child.person.household, parent);
    assert_eq!(child.person.age, 18);
}

impl Sim {
    pub fn passport(
        &mut self,
        actor: &str,
        applicant: &str,
        nation: u64,
        accept: bool,
    ) -> Result<u64> {
        if !uuid(actor) || !self.meta.atlas.countries.contains_key(&nation) {
            return Err("unknown country".into());
        }
        if accept {
            if self.meta.applications.get(applicant) != Some(&nation) {
                return Err("no matching application".into());
            }
            self.meta.applications.remove(applicant);
            self.meta.passports.insert(applicant.into(), nation);
        } else {
            self.meta.applications.insert(actor.into(), nation);
        }
        Ok(nation)
    }
}
impl Resident {
    fn reside(&mut self, v: &Presence, atlas: &crate::territory::Atlas, now: u64) {
        let local = atlas
            .cell(&v.dim, v.x.div_euclid(16), v.z.div_euclid(16))
            .and_then(|c| c.land.municipality)
            .unwrap_or(0);
        if local == 0 {
            self.person.candidate = 0;
            return;
        }
        let p = &mut self.person;
        if v.working {
            p.workplace = local;
        }
        if local != p.home && v.home && v.food && !v.danger && p.needs[6] >= 40 {
            if p.candidate != local {
                p.candidate = local;
                p.arrival = now;
            }
            if now.saturating_sub(p.arrival) >= 200 {
                p.previous_home = p.home;
                p.home = local;
                p.candidate = 0;
            }
        } else {
            p.candidate = 0;
        }
        if p.citizenship == 0
            && p.home == local
            && let Some(n) = atlas.towns.get(&local).and_then(|t| t.nation)
        {
            p.citizenship = n;
        }
    }
}
#[test]
fn migrate() {
    let mut s = Sim::new(Default::default(), "w".into()).unwrap();
    let a = &mut s.meta.atlas;
    for x in [0, 160] {
        a.observe("m:w", [x, 0, 0], 64, 1, true).unwrap();
    }
    let n = a
        .found(1, "A".into(), 33, "Local".into(), "unitary".into())
        .unwrap();
    let mut v = Presence {
        dim: "m:w".into(),
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        home: true,
        food: true,
        ..Default::default()
    };
    s.observe_person(&v).unwrap();
    v.x = 160;
    s.observe_person(&v).unwrap();
    s.advance(220, 20, false).unwrap();
    let card = s.observe_person(&v).unwrap().0;
    assert_eq!((card.town_id, card.nation_id), (2, n));
    s.register(&v.uuid).unwrap();
    assert!(s.passport(&v.uuid, &v.uuid, n, true).is_err());
    s.passport(&v.uuid, "", n, false).unwrap();
    s.passport(&v.uuid, &v.uuid, n, true).unwrap();
    assert_eq!(s.citizenship(&v.uuid), n);
}

impl Sim {
    pub fn census(&self, town: u64) -> crate::wire::Census {
        let mut c = crate::wire::Census {
            district: town,
            ..Default::default()
        };
        let nation = self.meta.atlas.towns.get(&town).and_then(|t| t.nation);
        for r in self
            .db
            .world
            .query::<&Resident>()
            .iter()
            .filter(|r| r.active())
        {
            let p = &r.person;
            if nation.is_some()
                && self.meta.atlas.towns.get(&p.home).and_then(|t| t.nation) == nation
            {
                c.country += 1
            }
            if p.home != town {
                continue;
            }
            c.residents += 1;
            c.r#virtual += u32::from(r.lod == 2);
            c.educated += u32::from(p.education > 0);
            *c.jobs.entry(p.employment.clone()).or_default() += 1;
        }
        c
    }
}

impl Sim {
    pub fn validate_population(&self) -> Result<()> {
        for (id, r) in self.db.world.query::<(&Id, &Resident)>().iter() {
            let p = &r.person;
            if self.registry.get(&r.uuid) != Some(id)
                || r.lod > 2
                || !r.health.is_finite()
                || p.preference >= 4
                || p.skills.iter().chain(&p.needs).any(|&v| v > 100)
                || p.parents.len() > 2
                || p.parents.iter().any(|u| !uuid(u) || u == &r.uuid)
                || (p.home != 0 && !self.meta.atlas.towns.contains_key(&p.home))
                || (p.citizenship != 0 && !self.meta.atlas.countries.contains_key(&p.citizenship))
            {
                return Err("invalid resident".into());
            }
        }
        for (u, n) in self
            .meta
            .passports
            .iter()
            .chain(self.meta.applications.iter())
        {
            if !uuid(u) || !self.meta.atlas.countries.contains_key(n) {
                return Err("invalid passport".into());
            }
        }
        for (t, s) in &self.meta.schools {
            if !self.meta.atlas.towns.contains_key(t)
                || self.db.get::<Resident>(s.teacher).is_none()
                || s.capacity == 0
                || s.capacity > 1024
            {
                return Err("invalid school".into());
            }
        }
        Ok(())
    }
}

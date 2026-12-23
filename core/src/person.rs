use crate::wire::{Presence, Profile};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
#[derive(Deserialize)]
struct Culture {
    culture: String,
    names: Vec<String>,
    families: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub candidate: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub previous_home: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub arrival: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub since: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub retry: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub failures: u32,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub was_working: bool,
    pub name: String,
    pub culture: String,
    pub age: u32,
    pub traits: [u8; 4],
    pub preference: u8,
    pub needs: [u8; 7],
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub education: u8,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub skills: [u8; 4],
    pub employment: String,
    pub household: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub citizenship: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub home: u64,
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub workplace: u64,
    pub axes: [i32; 4],
    #[serde(default, skip_serializing_if = "crate::person::empty")]
    pub parents: Vec<String>,
    pub goal: String,
}
impl Person {
    pub fn new(seed: u64, v: &Presence, household: u64) -> Self {
        static SETS: OnceLock<Vec<Culture>> = OnceLock::new();
        let sets = SETS.get_or_init(|| {
            serde_json::from_str(include_str!("../../content/cultures.json")).unwrap()
        });
        let mut x = v
            .uuid
            .bytes()
            .fold(seed, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
        let mut draw = |n: usize| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            (x >> 32) as usize % n
        };
        let c = &sets[draw(sets.len())];
        Self {
            since: 0,
            candidate: 0,
            previous_home: 0,
            arrival: 0,
            retry: 0,
            failures: 0,
            was_working: false,
            name: format!(
                "{} {}",
                c.names[draw(c.names.len())],
                c.families[draw(c.families.len())]
            ),
            culture: c.culture.clone(),
            age: if v.baby { 0 } else { 18 + draw(42) as u32 },
            traits: std::array::from_fn(|_| draw(101) as u8),
            preference: draw(4) as u8,
            axes: std::array::from_fn(|_| draw(201) as i32 - 100),
            needs: [80; 7],
            education: 0,
            skills: [0; 4],
            employment: String::new(),
            household,
            citizenship: 0,
            home: 0,
            workplace: 0,
            parents: vec![],
            goal: "idle".into(),
        }
    }
    pub fn card(&self) -> Profile {
        Profile {
            name: self.name.clone(),
            age: self.age,
            job: self.employment.clone(),
            education: self.education.into(),
            skills: self.skills.map(u32::from).to_vec(),
            needs: self.needs.map(u32::from).to_vec(),
            axes: self.axes.to_vec(),
            goal: self.goal.clone(),
            town_id: self.home,
            nation_id: self.citizenship,
            ..Default::default()
        }
    }
}
#[test]
fn independent() {
    let mut v = Presence {
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        ..Default::default()
    };
    let p = Person::new(1, &v, 1);
    v.raider = true;
    v.job = "farmer".into();
    assert_eq!(p.card(), Person::new(1, &v, 1).card());
    assert_ne!(p.axes, Person::new(2, &v, 1).axes);
}

impl Person {
    pub fn plan(&mut self, v: &Presence, day: u64, now: u64) {
        let old = &self.goal;
        self.needs[2] = if v.danger { 10 } else { 95 };
        self.needs[3] = if v.home { 100 } else { 20 };
        self.needs[4] = (v.health * 5.).clamp(0., 100.) as u8;
        if v.sleeping {
            self.needs[1] = 100
        }
        if v.food {
            self.needs[0] = 90
        }
        if v.nearby {
            self.needs[5] = 90
        }
        if v.working && !self.was_working {
            self.skills[1] = self.skills[1].saturating_add(1).min(100);
        }
        self.was_working = v.working;
        let next = if v.danger {
            "shelter"
        } else if v.sleeping {
            "rest"
        } else if !v.food && self.needs[0] < 40 + self.traits[3] / 5 {
            "food"
        } else if !v.home {
            "housing"
        } else if day >= 12000 || self.needs[1] < 25 {
            "return"
        } else if v.working {
            "work"
        } else if !v.baby && v.job != "minecraft:none" {
            "visit"
        } else {
            "social"
        };
        if now < self.retry && !v.danger {
            return;
        }
        if next == old
            && now.saturating_sub(self.since) >= 600
            && !matches!(next, "work" | "rest" | "shelter")
        {
            self.goal = "retry".into();
            self.retry = now.saturating_add(120);
            self.failures = self.failures.saturating_add(1);
        } else if next != old {
            self.since = now;
            self.goal = next.into()
        }
    }
    pub fn metabolize(&mut self) {
        for i in [0, 1, 5] {
            self.needs[i] = self.needs[i].saturating_sub(1)
        }
        self.needs[6] = (self.needs[..6].iter().map(|&x| x as u16).sum::<u16>() / 6) as u8;
    }
}
#[test]
fn retry() {
    let v = Presence::default();
    let mut p = Person::new(1, &v, 1);
    p.plan(&v, 0, 0);
    assert_eq!(p.goal, "housing");
    p.plan(&v, 0, 601);
    assert_eq!(p.goal, "retry");
    p.plan(&v, 0, 750);
    assert_eq!(p.goal, "housing");
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Life {
    pub ticks_per_year: u64,
    pub lifespan: u32,
    pub household_capacity: u32,
    pub school_period: u64,
}
impl Default for Life {
    fn default() -> Self {
        Self {
            ticks_per_year: 240000,
            lifespan: 90,
            household_capacity: 6,
            school_period: 24000,
        }
    }
}
pub(crate) fn empty<T: Default + PartialEq>(x: &T) -> bool {
    *x == T::default()
}

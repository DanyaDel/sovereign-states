use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Number = u64;
pub const CAP: usize = 1_000_000;
pub fn key(x: i32, z: i32) -> i64 {
    ((x as i64) << 32) | (z as u32 as i64)
}
pub fn coords(k: i64) -> (i32, i32) {
    ((k >> 32) as i32, k as i32)
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub sovereignty: Option<Number>,
    pub claims: BTreeSet<Number>,
    pub region: Option<Number>,
    pub municipality: Option<Number>,
    pub jurisdiction: Option<Number>,
    pub parcel_owner: Option<String>,
    pub settlement: Option<Number>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cell {
    pub terrain: u32,
    pub height: i32,
    pub revision: u64,
    pub land: Layer,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sections: BTreeMap<i32, Layer>,
}
impl Cell {
    pub fn layer(&self, y: i32) -> &Layer {
        self.sections.get(&y.div_euclid(16)).unwrap_or(&self.land)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Town {
    pub id: Number,
    pub name: String,
    pub dim: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub village: bool,
    pub owner: Option<String>,
    pub nation: Option<Number>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Country {
    pub id: Number,
    pub name: String,
    pub color: u32,
    pub capital: Number,
    pub ideology: String,
    pub polity: String,
    pub members: BTreeSet<Number>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Receipt {
    pub operation: String,
    pub action: String,
    pub target: u64,
    pub revision: u64,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Atlas {
    // At most one command is in flight on the managed channel.
    #[serde(default)]
    pub last_order: Option<Receipt>,
    pub dimensions: BTreeMap<String, BTreeMap<i64, Cell>>,
    pub towns: BTreeMap<Number, Town>,
    pub countries: BTreeMap<Number, Country>,
    pub revision: u64,
    pub next: u64,
    #[serde(skip)]
    pub changes: BTreeMap<u64, (String, i64)>,
}
impl Atlas {
    pub fn rebuild(&mut self) -> Result<()> {
        self.changes.clear();
        for (dim, map) in &self.dimensions {
            for (&k, c) in map {
                if c.revision == 0
                    || c.revision > self.revision
                    || self.changes.insert(c.revision, (dim.clone(), k)).is_some()
                {
                    return Err("invalid tile revision".into());
                }
            }
        }
        self.validate()
    }
    pub fn validate(&self) -> Result<()> {
        if let Some(r) = &self.last_order
            && (!crate::sim::uuid(&r.operation)
                || r.revision > self.revision
                || match r.action.as_str() {
                    "settle" => !self.towns.contains_key(&r.target),
                    "found" | "join" => !self.countries.contains_key(&r.target),
                    _ => true,
                })
        {
            return Err("invalid order receipt".into());
        }
        if self.changes.len() > CAP {
            return Err("tile capacity".into());
        }
        for map in self.dimensions.values() {
            for c in map.values() {
                for l in std::iter::once(&c.land).chain(c.sections.values()) {
                    for n in l
                        .claims
                        .iter()
                        .chain(l.sovereignty.iter())
                        .chain(l.jurisdiction.iter())
                    {
                        if !self.countries.contains_key(n) {
                            return Err("unknown country".into());
                        }
                    }
                    for t in l
                        .settlement
                        .iter()
                        .chain(l.municipality.iter())
                        .chain(l.region.iter())
                    {
                        if !self.towns.contains_key(t) {
                            return Err("unknown town".into());
                        }
                    }
                }
            }
        }
        for (&id, t) in &self.towns {
            if id != t.id
                || id > self.next
                || self
                    .cell(&t.dim, t.x.div_euclid(16), t.z.div_euclid(16))
                    .and_then(|c| c.land.settlement)
                    != Some(id)
                || t.nation.is_some_and(|n| {
                    !self
                        .countries
                        .get(&n)
                        .is_some_and(|s| s.members.contains(&id))
                })
            {
                return Err("invalid town".into());
            }
        }
        for (&id, n) in &self.countries {
            if n.id != id
                || id > self.next
                || !n.members.contains(&n.capital)
                || n.members
                    .iter()
                    .any(|t| self.towns.get(t).and_then(|t| t.nation) != Some(id))
            {
                return Err("invalid membership".into());
            }
        }
        Ok(())
    }
    pub fn cell(&self, d: &str, x: i32, z: i32) -> Option<&Cell> {
        self.dimensions.get(d)?.get(&key(x, z))
    }
    pub fn edit(&mut self, d: &str, x: i32, z: i32) -> Result<&mut Cell> {
        if d.is_empty()
            || d.len() > 128
            || !d.contains(':')
            || x.unsigned_abs() > 1875000
            || z.unsigned_abs() > 1875000
        {
            return Err("bad location".into());
        }
        if self.changes.len() >= CAP && self.cell(d, x, z).is_none() {
            return Err("tile limit".into());
        }
        let k = key(x, z);
        self.revision = self.revision.checked_add(1).ok_or("revision exhausted")?;
        let c = self
            .dimensions
            .entry(d.into())
            .or_default()
            .entry(k)
            .or_default();
        self.changes.remove(&c.revision);
        c.revision = self.revision;
        self.changes.insert(c.revision, (d.into(), k));
        Ok(c)
    }
}
#[test]
fn sparse() {
    let mut a = Atlas::default();
    let d = "minecraft:overworld";
    let c = a.edit(d, -1, -1500000).unwrap();
    c.land.parcel_owner = Some("private".into());
    c.sections.insert(-1, Layer::default());
    assert_eq!(c.layer(-17).parcel_owner.as_deref(), Some("private"));
    assert_eq!(c.layer(-1).parcel_owner, None);
    assert!(a.cell("minecraft:the_end", -1, -1500000).is_none());
    a.edit(d, -1, -1500000).unwrap();
    assert_eq!(a.changes.len(), 1);
    assert_eq!(coords(key(-1, -1500000)), (-1, -1500000));
}

impl Atlas {
    pub fn observe(
        &mut self,
        d: &str,
        pos: [i32; 3],
        height: i32,
        terrain: u32,
        village: bool,
    ) -> Result<bool> {
        let [x, _, z] = pos.map(|p| p.div_euclid(16));
        if self
            .cell(d, x, z)
            .is_none_or(|c| (c.height, c.terrain) != (height, terrain))
        {
            let c = self.edit(d, x, z)?;
            c.height = height;
            c.terrain = terrain;
            self.refresh(d, x, z)?;
        }
        if village && self.cell(d, x, z).unwrap().land.settlement.is_none() {
            self.register(d, pos, format!("Village {}", self.next + 1), None)?;
            return Ok(true);
        }
        Ok(false)
    }
    fn register(
        &mut self,
        d: &str,
        [x, y, z]: [i32; 3],
        name: String,
        owner: Option<String>,
    ) -> Result<u64> {
        let id = self.next.checked_add(1).ok_or("id exhausted")?;
        let c = self.edit(d, x.div_euclid(16), z.div_euclid(16))?;
        if c.land.settlement.is_some() {
            return Err("occupied".into());
        }
        c.land.settlement = Some(id);
        self.next = id;
        self.towns.insert(
            id,
            Town {
                id,
                name,
                dim: d.into(),
                x,
                y,
                z,
                village: owner.is_none(),
                owner,
                nation: None,
            },
        );
        self.refresh(d, x.div_euclid(16), z.div_euclid(16))?;
        Ok(id)
    }
}
#[test]
fn discovery() {
    let mut a = Atlas::default();
    for fresh in [true, false] {
        assert_eq!(a.observe("m:w", [-8, 71, 2], 70, 1, true).unwrap(), fresh)
    }
    a.validate().unwrap();
    assert_eq!(a.towns.len(), 1);
}

impl Atlas {
    pub fn settle(&mut self, d: &str, p: [i32; 3], name: String, owner: String) -> Result<u64> {
        let l = self
            .cell(d, p[0].div_euclid(16), p[2].div_euclid(16))
            .ok_or("unexplored")?;
        if !crate::sim::uuid(&owner)
            || name.trim().is_empty()
            || name.len() > 80
            || l.terrain != 1
            || l.land != Layer::default()
            || self
                .towns
                .values()
                .any(|t| t.owner.as_ref() == Some(&owner))
        {
            return Err("unavailable site or already registered".into());
        }
        self.register(d, p, name, Some(owner))
    }
    pub fn found(
        &mut self,
        t: u64,
        name: String,
        color: u32,
        ideology: String,
        polity: String,
    ) -> Result<u64> {
        if self.towns.get(&t).is_none_or(|t| t.nation.is_some())
            || name.trim().is_empty()
            || name.len() > 80
            || color > 0xffffff
            || !matches!(polity.as_str(), "unitary" | "federal")
            || !matches!(ideology.as_str(), "Local" | "Union" | "Civic")
        {
            return Err("invalid charter or settlement".into());
        }
        let id = self.next.checked_add(1).ok_or("id exhausted")?;
        self.next = id;
        self.countries.insert(
            id,
            Country {
                id,
                name,
                color,
                capital: t,
                ideology,
                polity,
                members: BTreeSet::new(),
            },
        );
        self.join(t, id)?;
        Ok(id)
    }
    pub fn join(&mut self, t: u64, id: u64) -> Result<()> {
        let town = self.towns.get_mut(&t).ok_or("no settlement")?;
        if town.nation.is_some() {
            return Err("already affiliated".into());
        }
        self.countries
            .get_mut(&id)
            .ok_or("unknown state")?
            .members
            .insert(t);
        town.nation = Some(id);
        let (d, x, z) = (
            town.dim.clone(),
            town.x.div_euclid(16),
            town.z.div_euclid(16),
        );
        self.refresh(&d, x, z)
    }

    // Only a path passing through the edited chunk can have changed.
    fn refresh(&mut self, d: &str, x: i32, z: i32) -> Result<()> {
        const R: i32 = 4;
        let mut reach: BTreeMap<(i32, i32), (i32, BTreeSet<u64>)> = BTreeMap::new();
        for i in -2 * R..=2 * R {
            for j in -2 * R..=2 * R {
                if i.abs() + j.abs() > 2 * R {
                    continue;
                }
                let Some(t) = self.cell(d, x + i, z + j).and_then(|c| c.land.settlement) else {
                    continue;
                };
                let mut seen = BTreeSet::from([(x + i, z + j)]);
                let mut q = std::collections::VecDeque::from([(x + i, z + j, 0)]);
                while let Some((a, b, n)) = q.pop_front() {
                    let best = reach.entry((a, b)).or_insert((n, BTreeSet::new()));
                    if n < best.0 {
                        *best = (n, BTreeSet::new())
                    }
                    if n == best.0 {
                        best.1.insert(t);
                    }
                    let c = self.cell(d, a, b).unwrap();
                    if n == R || c.terrain == 2 {
                        continue;
                    }
                    for (u, v) in [(a + 1, b), (a - 1, b), (a, b + 1), (a, b - 1)] {
                        if self
                            .cell(d, u, v)
                            .is_some_and(|p| p.terrain == 1 && p.height.abs_diff(c.height) <= 12)
                            && seen.insert((u, v))
                        {
                            q.push_back((u, v, n + 1))
                        }
                    }
                }
            }
        }
        for i in -R..=R {
            for j in -R..=R {
                if i.abs() + j.abs() > R {
                    continue;
                }
                let (a, b) = (x + i, z + j);
                let Some(c) = self.cell(d, a, b) else {
                    continue;
                };
                let mut l = Layer {
                    parcel_owner: c.land.parcel_owner.clone(),
                    settlement: c.land.settlement,
                    ..Default::default()
                };
                if let Some((_, ts)) = reach.get(&(a, b)) {
                    let nations: BTreeSet<_> = ts.iter().map(|t| self.towns[t].nation).collect();
                    if nations.len() == 1 {
                        l.municipality = ts.first().copied();
                        l.sovereignty = nations.first().copied().flatten();
                        l.jurisdiction = l.sovereignty;
                        l.region = l.sovereignty.map(|id| {
                            if self.countries[&id].polity == "federal" {
                                l.municipality.unwrap()
                            } else {
                                self.countries[&id].capital
                            }
                        });
                    } else {
                        l.claims = nations.into_iter().flatten().collect()
                    }
                }
                if c.land != l {
                    self.edit(d, a, b)?.land = l;
                }
            }
        }
        Ok(())
    }
}
#[test]
fn borders() {
    let mut a = Atlas::default();
    let d = "m:w";
    for x in 0..=8 {
        a.observe(d, [x * 16, 64, 0], 64, 1, x % 4 == 0).unwrap();
    }
    a.edit(d, 1, 0).unwrap().land.parcel_owner = Some("owner".into());
    let found = |a: &mut Atlas, t| {
        a.found(t, "A".into(), 33, "Civic".into(), "federal".into())
            .unwrap()
    };
    let n = found(&mut a, 1);
    found(&mut a, 2);
    assert_eq!(a.cell(d, 2, 0).unwrap().land.claims.len(), 2);
    a.join(3, n).unwrap();
    assert_eq!(a.cell(d, 7, 0).unwrap().land.jurisdiction, Some(n));
    a.observe(d, [112, 64, 0], 64, 2, false).unwrap();
    assert_eq!(a.cell(d, 7, 0).unwrap().land.jurisdiction, None);
    let mut b: Atlas = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
    b.rebuild().unwrap();
    assert_eq!(
        b.cell(d, 1, 0).unwrap().land.parcel_owner.as_deref(),
        Some("owner")
    );
}

use crate::Result;
use hecs::{Component, Entity, World};
use serde::{Deserialize, Serialize};

pub const LIMIT: u64 = 3_000_000;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Id(pub u64);

pub struct Store {
    pub(crate) world: World,
    index: Vec<Option<Entity>>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            world: World::new(),
            index: vec![None],
        }
    }
}
impl Store {
    pub(crate) fn set_next(&mut self, next: u64) -> Result<()> {
        if next < self.next() || next > LIMIT + 1 {
            return Err("invalid next ID".into());
        }
        self.index.resize(next as usize, None);
        Ok(())
    }
    pub(crate) fn entity(&self, id: Id) -> Option<Entity> {
        self.index.get(id.0 as usize).copied().flatten()
    }
    pub fn next(&self) -> u64 {
        self.index.len() as u64
    }
    pub fn insert<T: Component>(&mut self, data: T) -> Result<Id> {
        let id = Id(self.next());
        self.restore(id, data)?;
        Ok(id)
    }
    pub(crate) fn restore<T: Component>(&mut self, id: Id, data: T) -> Result<()> {
        if id.0 < self.next() || id.0 > LIMIT {
            return Err("duplicate, stale or exhausted ID".into());
        }
        self.index.resize(id.0 as usize, None);
        self.index.push(Some(self.world.spawn((id, data))));
        Ok(())
    }
    pub fn get<T: Component>(&self, id: Id) -> Option<hecs::Ref<'_, T>> {
        let e = self.index.get(usize::try_from(id.0).ok()?)?.as_ref()?;
        self.world.get::<&T>(*e).ok()
    }
    pub fn remove(&mut self, id: Id) -> Result<()> {
        let slot = self.index.get_mut(id.0 as usize).ok_or("unknown ID")?;
        self.world
            .despawn(slot.take().ok_or("deleted ID")?)
            .map_err(|e| e.to_string())
    }
}

#[test]
fn stable() {
    let mut db = Store::default();
    let a = db.insert(12u32).unwrap();
    db.remove(a).unwrap();
    assert!(db.remove(a).is_err());
    let b = db.insert(14u32).unwrap();
    assert!(db.get::<u32>(a).is_none());
    assert_eq!(*db.get::<u32>(b).unwrap(), 14);
    assert!(db.restore(b, 15u32).is_err());
    assert!(db.restore(Id(u64::MAX), 1u32).is_err());
}

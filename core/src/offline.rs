//! Deterministic work on a single escrowed mineral batch.
//! No adapter may offer stock while it remains accessible in Minecraft.
use crate::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Mineral {
    Cobblestone,
    Terracotta,
}
impl Mineral {
    pub fn items(self) -> (&'static str, &'static str) {
        match self {
            Self::Cobblestone => ("minecraft:cobblestone", "minecraft:gravel"),
            Self::Terracotta => ("minecraft:terracotta", "minecraft:red_sand"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Deposit {
    pub generation: u64,
    pub company: u64,
    pub worker: u64,
    pub order: u64,
    pub warehouse: String,
    pub recipe: Mineral,
    pub raw: u16,
    pub finished: u16,
    pub capacity: u16,
    pub ordered: u16,
    // Observed ticks per batch, not Create's nominal processing_time.
    pub period: u32,
    pub progress: u32,
    pub tick: u64,
    // Earliest end of the power, staff and configuration guarantees.
    pub valid_until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Mill {
    deposit: Deposit,
    through: u64,
    produced: u16,
    progress: u32,
    returning: bool,
    returned: bool,
}
impl Mill {
    pub fn accept(d: Deposit) -> Result<Self> {
        if [d.generation, d.company, d.worker, d.order].contains(&0)
            || !crate::sim::uuid(&d.warehouse)
            || d.period == 0
            || d.progress >= d.period
            || d.tick >= d.valid_until
            || d.raw == 0
            || d.raw > 64
            || d.capacity > 64
            || d.finished > d.capacity
            || d.ordered == 0
            || d.ordered > 64
        {
            return Err("unverified mill deposit".into());
        }
        Ok(Self {
            through: d.tick,
            produced: 0,
            progress: d.progress,
            deposit: d,
            returning: false,
            returned: false,
        })
    }
    pub fn advance(&mut self, now: u64) -> Result<()> {
        self.validate()?;
        self.apply(now)
    }
    fn apply(&mut self, now: u64) -> Result<()> {
        if self.returning || now < self.through {
            return Err("inactive or stale mill".into());
        }
        let d = &self.deposit;
        let elapsed = now.min(d.valid_until) - self.through;
        let work = u128::from(elapsed) + u128::from(self.progress);
        let remaining = d.raw.min(d.ordered).min(d.capacity - d.finished) - self.produced;
        let period = u128::from(d.period);
        let done = (work / period).min(u128::from(remaining)) as u16;
        self.produced += done;
        self.progress = if remaining == 0 {
            self.progress
        } else if done == remaining {
            0
        } else {
            (work % period) as u32
        };
        self.through = now.min(d.valid_until);
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        let mut replay = Self::accept(self.deposit.clone())?;
        replay.apply(self.through)?;
        if self.through != replay.through
            || self.produced != replay.produced
            || self.progress != replay.progress
            || (self.returned && !self.returning)
        {
            return Err("virtual stock audit".into());
        }
        Ok(())
    }
    // Freeze before sending. Retries reference the same generation and order.
    pub fn prepare_return(&mut self) -> Result<Deposit> {
        self.validate()?;
        if self.returned {
            return Err("already delivered".into());
        }
        self.returning = true;
        let mut d = self.deposit.clone();
        d.raw -= self.produced;
        d.finished += self.produced;
        d.ordered -= self.produced;
        d.progress = self.progress;
        d.tick = self.through;
        Ok(d)
    }
    pub fn confirm_return(&mut self, receipt: &Deposit) -> Result<()> {
        if !self.returning {
            return Err("return not prepared".into());
        }
        let mut pending = self.clone();
        pending.returned = false;
        if pending.prepare_return()? != *receipt {
            return Err("return mismatch".into());
        }
        self.returned = true;
        Ok(())
    }
}
#[test]
fn escrow_round_trip() {
    let d = Deposit {
        generation: 1,
        company: 1,
        worker: 2,
        order: 3,
        warehouse: "11111111-2222-3333-4444-555555555555".into(),
        recipe: Mineral::Terracotta,
        raw: 10,
        finished: 2,
        capacity: 8,
        ordered: 7,
        period: 20,
        progress: 5,
        tick: 1,
        valid_until: 100,
    };
    let mut m = Mill::accept(d.clone()).unwrap();
    m.advance(34).unwrap();
    let mut restored: Mill = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    restored.advance(u64::MAX).unwrap();
    let receipt = restored.prepare_return().unwrap();
    assert_eq!((receipt.raw, receipt.finished, receipt.progress), (5, 7, 4));
    assert_eq!(receipt.raw + receipt.finished, d.raw + d.finished);
    assert!(restored.advance(200).is_err());
    assert!(restored.confirm_return(&d).is_err());
    assert_eq!(restored.prepare_return().unwrap(), receipt);
    restored.confirm_return(&receipt).unwrap();
    restored.confirm_return(&receipt).unwrap();
    assert!(restored.prepare_return().is_err());
    restored.produced = 64;
    assert!(restored.validate().is_err());
    let mut full = Mill::accept(Deposit { capacity: 2, ..d }).unwrap();
    full.advance(100).unwrap();
    assert_eq!(full.prepare_return().unwrap().raw, 10);
}

/// Only the most recent generation for each warehouse is retained.
/// Work is evaluated lazily when the adapter requests a handback.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Vault {
    cells: std::collections::BTreeMap<String, Mill>,
}
impl Vault {
    pub fn deposit(&mut self, d: Deposit) -> Result<bool> {
        if let Some(old) = self.cells.get(&d.warehouse) {
            if old.deposit == d {
                return Ok(false);
            }
            if !old.returned || old.deposit.generation >= d.generation || old.through > d.tick {
                return Err("warehouse occupied or stale generation".into());
            }
        } else if self.cells.len() >= 4096 {
            return Err("offline capacity".into());
        }
        if self
            .cells
            .values()
            .any(|m| !m.returned && (m.deposit.worker == d.worker || m.deposit.order == d.order))
        {
            return Err("duplicate virtual assignment".into());
        }
        let m = Mill::accept(d)?;
        self.cells.insert(m.deposit.warehouse.clone(), m);
        Ok(true)
    }
    pub fn prepare(&mut self, store: &str, generation: u64, tick: u64) -> Result<Deposit> {
        let m = self
            .cells
            .get_mut(store)
            .filter(|m| m.deposit.generation == generation)
            .ok_or("unknown generation")?;
        if !m.returning {
            m.advance(tick)?;
        }
        m.prepare_return()
    }
    pub fn acknowledge(&mut self, receipt: &Deposit) -> Result<()> {
        self.cells
            .get_mut(&receipt.warehouse)
            .ok_or("unknown warehouse")?
            .confirm_return(receipt)
    }
    pub fn validate(&self) -> Result<()> {
        let mut workers = std::collections::BTreeSet::new();
        let mut orders = std::collections::BTreeSet::new();
        if self.cells.len() > 4096 {
            return Err("offline capacity".into());
        }
        for (key, m) in &self.cells {
            m.validate()?;
            if key != &m.deposit.warehouse
                || (!m.returned
                    && (!workers.insert(m.deposit.worker) || !orders.insert(m.deposit.order)))
            {
                return Err("virtual assignment mismatch".into());
            }
        }
        Ok(())
    }
}
#[test]
fn generation_fence() {
    let mut vault = Vault::default();
    let mut d = Deposit {
        generation: 2,
        company: 1,
        worker: 2,
        order: 3,
        warehouse: "11111111-2222-3333-4444-555555555555".into(),
        recipe: Mineral::Cobblestone,
        raw: 10,
        finished: 2,
        capacity: 8,
        ordered: 7,
        period: 20,
        progress: 5,
        tick: 1,
        valid_until: 100,
    };
    assert!(vault.deposit(d.clone()).unwrap());
    assert!(!vault.deposit(d.clone()).unwrap());
    assert!(
        vault
            .deposit(Deposit {
                warehouse: "11111111-2222-3333-4444-555555555556".into(),
                ..d.clone()
            })
            .is_err()
    );
    let receipt = vault.prepare(&d.warehouse, 2, 41).unwrap();
    assert_eq!(receipt.finished, 4);
    let mut v: Vault = serde_json::from_slice(&serde_json::to_vec(&vault).unwrap()).unwrap();
    assert_eq!(v.prepare(&d.warehouse, 2, 99).unwrap(), receipt);
    v.acknowledge(&receipt).unwrap();
    d.generation = 1;
    assert!(v.deposit(d.clone()).is_err());
    d.generation = 3;
    d.tick = 50;
    v.deposit(d).unwrap();
    assert!(v.acknowledge(&receipt).is_err());
    v.validate().unwrap();
}

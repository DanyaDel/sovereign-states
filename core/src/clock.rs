use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum System {
    Needs,
    Census,
    Personal(crate::store::Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Event {
    pub at: u64,
    pub priority: u8,
    order: u64,
    pub system: System,
    period: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Clock {
    pub tick: u64,
    pub paused: bool,
    next: u64,
    queue: BTreeSet<Event>,
}
impl Clock {
    pub fn schedule(
        &mut self,
        delay: u64,
        priority: u8,
        system: System,
        period: u64,
    ) -> Result<()> {
        if self.queue.len() >= 1024 || delay == 0 {
            return Err("queue full or zero delay".into());
        }
        let at = self.tick.checked_add(delay).ok_or("time overflow")?;
        let order = self.next;
        self.next = order.checked_add(1).ok_or("sequence overflow")?;
        self.queue.insert(Event {
            at,
            priority,
            order,
            system,
            period,
        });
        Ok(())
    }
    pub(crate) fn recurs(&self, system: System, period: u64) -> bool {
        self.queue
            .iter()
            .any(|e| e.system == system && e.period == period)
    }
    pub fn valid(&self) -> bool {
        self.queue.len() <= 1024
            && self
                .queue
                .iter()
                .all(|e| e.at >= self.tick && e.order < self.next)
    }
    pub fn advance(
        &mut self,
        delta: u64,
        budget: usize,
        mut emit: impl FnMut(Event),
    ) -> Result<bool> {
        if self.paused {
            return Ok(false);
        }
        let end = self.tick.checked_add(delta).ok_or("time overflow")?;
        for _ in 0..budget.min(4096) {
            let Some(e) = self.queue.first().copied().filter(|e| e.at <= end) else {
                break;
            };
            if e.period > 0 && (e.at.checked_add(e.period).is_none() || self.next == u64::MAX) {
                return Err("recurrence overflow".into());
            }
            self.queue.pop_first();
            self.tick = e.at;
            if e.period > 0 {
                self.schedule(e.period, e.priority, e.system, e.period)?;
            }
            emit(e);
        }
        if self.queue.first().is_some_and(|e| e.at <= end) {
            return Ok(false);
        }
        self.tick = end;
        Ok(true)
    }
    pub fn step(&mut self, emit: impl FnMut(Event)) -> Result<bool> {
        let paused = std::mem::take(&mut self.paused);
        let r = self.advance(1, 1024, emit);
        self.paused = paused;
        r
    }
}
#[test]
fn scheduling() {
    let mut c = Clock::default();
    for p in [2, 0, 1] {
        c.schedule(1, p, System::Needs, 2).unwrap();
    }
    let mut copy = c.clone();
    let mut out = vec![];
    assert!(!c.advance(4, 2, |e| out.push(e.priority)).unwrap());
    assert_eq!(out, [0, 1]);
    assert!(c.advance(3, 10, |_| {}).unwrap());
    copy.paused = true;
    assert!(!copy.advance(8, 10, |_| panic!()).unwrap());
    for _ in 0..4 {
        copy.step(|_| {}).unwrap();
    }
    copy.paused = false;
    assert_eq!(c, copy);
    assert!(c.advance(u64::MAX, 1, |_| {}).is_err());
    for _ in 3..1024 {
        c.schedule(2, 0, System::Census, 0).unwrap();
    }
    assert!(c.schedule(1, 0, System::Needs, 1).is_err());
}

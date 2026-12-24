//! Single-writer double entry. The issuer is the contra account for supply.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const BASE: u64 = 1;
const ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Totals {
    pub operations: u64,
    pub bytes: u64,
    pub issued: u128,
    pub burned: u128,
    pub transferred: u128,
}
impl Totals {
    fn add(&mut self, rows: &[Entry], bytes: u64) {
        self.bytes += bytes;
        for e in rows {
            self.operations += 1;
            let o = &e.order;
            let counter = if o.from == Account::Issuer {
                &mut self.issued
            } else if o.to == Account::Issuer {
                &mut self.burned
            } else {
                &mut self.transferred
            };
            *counter += u128::from(o.amount);
        }
    }
}
const LIMIT: usize = 1_000_000;
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
struct Prefix {
    last: u64,
    tick: u64,
    supply: u64,
    balances: Vec<(Account, u64)>,
    #[serde(default)]
    totals: Totals,
    segments: Vec<(u64, u32)>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Hold {
    pub id: u64,
    pub owner: Account,
    pub recipient: Account,
    pub amount: u64,
    pub purpose: String,
    #[serde(default)]
    pub until: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Account {
    Issuer,
    Citizen(u64),
    Player(u64),
    Household(u64),
    Enterprise(u64),
    Nation(u64),
    Municipality(u64),
    Cooperative(u64),
}
impl Account {
    fn valid(self) -> bool {
        match self {
            Self::Issuer => true,
            Self::Citizen(i)
            | Self::Player(i)
            | Self::Household(i)
            | Self::Enterprise(i)
            | Self::Nation(i)
            | Self::Municipality(i)
            | Self::Cooperative(i) => i != 0,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    pub id: u64,
    pub currency: u64,
    pub from: Account,
    pub to: Account,
    pub amount: u64,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Entry {
    pub tick: u64,
    pub order: Order,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Ledger {
    #[serde(default)]
    prefix: Prefix,
    #[serde(default)]
    holds: BTreeMap<u64, Hold>,
    #[serde(default)]
    hold_watermark: u64,
    #[serde(skip)]
    deadlines: std::collections::BTreeSet<(u64, u64)>,
    #[serde(skip)]
    reserved: BTreeMap<Account, u64>,
    entries: Vec<Entry>,
    #[serde(skip)]
    index: BTreeMap<u64, usize>,
    #[serde(skip)]
    balances: BTreeMap<Account, u64>,
    #[serde(skip)]
    supply: u64,
    #[serde(skip)]
    cashflow: BTreeMap<u64, (u128, u128)>,
}
impl Ledger {
    pub fn cashflow(&self, id: u64) -> (u128, u128) {
        self.cashflow.get(&id).copied().unwrap_or_default()
    }
    pub fn funds(&self, a: Account) -> [u64; 3] {
        let total = self.balance(a);
        let held = self.reserved.get(&a).copied().unwrap_or_default();
        [total, total - held, held]
    }
    pub fn totals(&self) -> Totals {
        let mut t = self.prefix.totals.clone();
        t.add(&self.entries, 0);
        t
    }
    pub(crate) fn held(&self, id: u64) -> Option<&Hold> {
        self.holds.get(&id)
    }
    pub(crate) fn next_hold(&self) -> Result<u64> {
        self.hold_watermark
            .checked_add(1)
            .ok_or("hold IDs exhausted".into())
    }
    pub fn expire(&mut self, tick: u64) {
        while let Some(&(until, id)) = self.deadlines.first() {
            if until > tick {
                break;
            }
            let owner = self.holds[&id].owner;
            self.cancel(owner, id).expect("indexed hold");
        }
    }
    pub fn reserve(&mut self, h: Hold) -> Result<()> {
        if self.holds.get(&h.id) == Some(&h) {
            return Ok(());
        }
        if h.id <= self.hold_watermark
            || self.holds.len() >= 65536
            || !h.owner.valid()
            || !h.recipient.valid()
            || h.owner == Account::Issuer
            || h.recipient == Account::Issuer
            || h.recipient == h.owner
            || h.amount == 0
            || h.amount > self.funds(h.owner)[1]
            || h.purpose.trim().is_empty()
            || h.purpose.len() > 96
        {
            return Err("invalid or stale reservation".into());
        }
        self.deadlines.insert((h.until, h.id));
        self.hold_watermark = h.id;
        *self.reserved.entry(h.owner).or_default() += h.amount;
        self.holds.insert(h.id, h);
        Ok(())
    }
    pub fn cancel(&mut self, a: Account, id: u64) -> Result<Hold> {
        let h = self
            .holds
            .get(&id)
            .filter(|h| h.owner == a)
            .ok_or("reservation absent or unauthorized")?;
        self.deadlines.remove(&(h.until, id));
        *self.reserved.get_mut(&a).unwrap() -= h.amount;
        Ok(self.holds.remove(&id).unwrap())
    }
    pub fn capture(&mut self, tick: u64, a: Account, id: u64, transaction: u64) -> Result<()> {
        if self.index.contains_key(&transaction) {
            return Err("transaction already used".into());
        }
        let h = self.cancel(a, id)?;
        if tick >= h.until {
            return Err("expired hold".into());
        }
        let order = Order {
            id: transaction,
            currency: BASE,
            from: a,
            to: h.recipient,
            amount: h.amount,
            reason: format!("hold {id} {}", h.purpose),
        };
        if let Err(e) = self.post(tick, order) {
            *self.reserved.get_mut(&a).unwrap() += h.amount;
            self.deadlines.insert((h.until, id));
            self.holds.insert(id, h);
            return Err(e);
        }
        Ok(())
    }
    pub fn balance(&self, a: Account) -> u64 {
        if a == Account::Issuer {
            self.supply
        } else {
            self.balances.get(&a).copied().unwrap_or_default()
        }
    }
    pub fn history(&self, start: usize) -> &[Entry] {
        let start = start.min(self.entries.len());
        &self.entries[start..(start + 64).min(self.entries.len())]
    }
    pub fn post(&mut self, tick: u64, o: Order) -> Result<&Entry> {
        if let Some(&n) = self.index.get(&o.id) {
            let prior = &self.entries[n];
            return if prior.order == o {
                Ok(prior)
            } else {
                Err("transaction ID conflict".into())
            };
        }
        if self.prefix.totals.bytes >= ARCHIVE_BYTES {
            return Err("archive budget reached".into());
        }
        if o.id <= self.prefix.last
            || tick < self.prefix.tick
            || self.entries.len() >= LIMIT
            || self.entries.last().is_some_and(|e| e.tick > tick)
            || o.id == 0
            || o.currency != BASE
            || !o.from.valid()
            || !o.to.valid()
            || o.from == o.to
            || o.amount == 0
            || o.reason.trim().is_empty()
            || o.reason.len() > 128
        {
            return Err("invalid or out-of-budget posting".into());
        }
        if o.from != Account::Issuer && o.amount > self.funds(o.from)[1] {
            return Err("insufficient available funds".into());
        }
        // Complete both checks before changing either account.
        let left = if o.from == Account::Issuer {
            self.supply.checked_add(o.amount).ok_or("supply overflow")?
        } else {
            self.balance(o.from)
                .checked_sub(o.amount)
                .ok_or("insufficient funds")?
        };
        let right = if o.to == Account::Issuer {
            self.supply
                .checked_sub(o.amount)
                .ok_or("supply underflow")?
        } else {
            self.balance(o.to)
                .checked_add(o.amount)
                .ok_or("balance overflow")?
        };
        for (a, v) in [(o.from, left), (o.to, right)] {
            if a == Account::Issuer {
                self.supply = v;
            } else {
                self.balances.insert(a, v);
            }
        }
        if o.from != Account::Issuer && o.to != Account::Issuer && !o.reason.starts_with("capital ")
        {
            if let Account::Enterprise(id) = o.from {
                self.cashflow.entry(id).or_default().1 += u128::from(o.amount)
            }
            if let Account::Enterprise(id) = o.to {
                self.cashflow.entry(id).or_default().0 += u128::from(o.amount)
            }
        }
        let n = self.entries.len();
        self.index.insert(o.id, n);
        self.entries.push(Entry { tick, order: o });
        Ok(&self.entries[n])
    }
    pub fn archive(&mut self, path: &std::path::Path) -> Result<()> {
        if self.entries.is_empty() {
            return Ok(());
        }
        let tick = self.entries.last().unwrap().tick;
        self.audit(tick)?;
        let last = *self.index.last_key_value().unwrap().0;
        let bytes = serde_json::to_vec(&self.entries).map_err(|e| e.to_string())?;
        let crc = crc32fast::hash(&bytes);
        let file = path.join(format!("money-{last}-{crc}.json"));
        let write = || -> std::io::Result<()> {
            use std::{fs::File, io::Write};
            let tmp = path.join("money.pending");
            let mut f = File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            if file.exists() {
                if std::fs::read(&file)? != bytes {
                    return Err(std::io::Error::other("archive conflict"));
                }
                std::fs::remove_file(tmp)?;
            } else {
                std::fs::rename(tmp, file)?;
            }
            File::open(path)?.sync_all()
        };
        write().map_err(|e| e.to_string())?;
        self.prefix.totals.add(&self.entries, bytes.len() as u64);
        self.prefix.segments.push((last, crc));
        self.prefix.tick = tick;
        self.prefix.last = last;
        self.prefix.supply = self.supply;
        self.prefix.balances = self.balances.iter().map(|(&a, &v)| (a, v)).collect();
        self.entries.clear();
        self.index.clear();
        Ok(())
    }
    pub fn restore(&mut self, path: &std::path::Path) -> Result<()> {
        let mut replay = Self::default();
        let mut totals = Totals::default();
        for &(last, crc) in &self.prefix.segments {
            let file = path.join(format!("money-{last}-{crc}.json"));
            if file.metadata().map_err(|e| e.to_string())?.len() > 512 * 1024 * 1024 {
                return Err("archive size".into());
            }
            let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
            if crc32fast::hash(&bytes) != crc {
                return Err("archive checksum".into());
            }
            let batch: Vec<Entry> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            totals.add(&batch, bytes.len() as u64);
            for e in batch {
                if replay.index.contains_key(&e.order.id) {
                    return Err("duplicate archived posting".into());
                }
                replay.post(e.tick, e.order)?;
            }
            if replay.index.last_key_value().map(|(&i, _)| i) != Some(last) {
                return Err("archive watermark".into());
            }
            replay.prefix.last = last;
            replay.prefix.tick = replay.entries.last().unwrap().tick;
            replay.entries.clear();
            replay.index.clear();
        }
        if replay.prefix.last != self.prefix.last
            || replay.prefix.tick != self.prefix.tick
            || replay.supply != self.prefix.supply
            || replay.balances.iter().map(|(&a, &v)| (a, v)).ne(self
                .prefix
                .balances
                .iter()
                .copied())
        {
            return Err("archive imbalance".into());
        }
        if self.prefix.totals != Totals::default() && totals != self.prefix.totals {
            return Err("invalid financial aggregates".into());
        }
        self.prefix.totals = totals;
        replay.prefix = std::mem::take(&mut self.prefix);
        let holds = std::mem::take(&mut self.holds);
        let watermark = self.hold_watermark;
        let entries = std::mem::take(&mut self.entries);
        *self = replay;
        for e in entries {
            if self.index.contains_key(&e.order.id) {
                return Err("duplicate posting".into());
            }
            self.post(e.tick, e.order)?;
        }
        for (i, h) in holds {
            if i != h.id || i > watermark {
                return Err("invalid hold index".into());
            }
            self.reserve(h)?;
        }
        self.hold_watermark = watermark;
        Ok(())
    }
    pub fn audit(&self, tick: u64) -> Result<()> {
        let mut net = BTreeMap::<Account, i128>::new();
        if self.prefix.tick > tick {
            return Err("future archive".into());
        }
        for &(a, v) in &self.prefix.balances {
            net.insert(a, i128::from(v));
        }
        net.insert(Account::Issuer, -i128::from(self.prefix.supply));
        let mut amounts = BTreeMap::<Account, u128>::new();
        for h in self.holds.values() {
            *amounts.entry(h.owner).or_default() += u128::from(h.amount);
        }
        if self.reserved.iter().any(|(a, &v)| {
            v > self.balance(*a) || amounts.remove(a).unwrap_or_default() != u128::from(v)
        }) || !amounts.is_empty()
        {
            return Err("reservation mismatch".into());
        }
        if self.entries.len() != self.index.len() {
            return Err("ledger index size".into());
        }
        for (n, e) in self.entries.iter().enumerate() {
            let o = &e.order;
            if e.tick > tick || self.index.get(&o.id) != Some(&n) {
                return Err("ledger chronology or index".into());
            }
            *net.entry(o.from).or_default() -= i128::from(o.amount);
            *net.entry(o.to).or_default() += i128::from(o.amount);
        }
        if net.remove(&Account::Issuer).unwrap_or_default() != -i128::from(self.supply)
            || net.len() != self.balances.len()
            || self
                .balances
                .iter()
                .any(|(a, v)| net.get(a) != Some(&i128::from(*v)))
        {
            return Err("unbalanced journal".into());
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::{Account::*, *};
    fn order(id: u64, from: Account, to: Account, amount: u64) -> Order {
        Order {
            id,
            currency: BASE,
            from,
            to,
            amount,
            reason: "test".into(),
        }
    }
    #[test]
    fn money() {
        let mut l = Ledger::default();
        l.post(1, order(1, Issuer, Enterprise(1), 100)).unwrap();
        let wage = order(2, Enterprise(1), Citizen(1), 80);
        l.post(2, wage.clone()).unwrap();
        assert_eq!(l.post(3, wage).unwrap().tick, 2);
        assert!(l.post(3, order(2, Enterprise(1), Citizen(1), 1)).is_err());
        assert!(l.post(3, order(3, Enterprise(1), Citizen(1), 21)).is_err());
        l.post(4, order(3, Citizen(1), Issuer, 10)).unwrap();
        assert_eq!(
            (l.supply, l.balance(Citizen(1)), l.balance(Enterprise(1))),
            (90, 70, 20)
        );
        l.audit(4).unwrap();
        l.balances.insert(Citizen(1), 71);
        assert!(l.audit(4).is_err());
    }
    #[test]
    fn overflow() {
        let mut l = Ledger::default();
        l.post(0, order(1, Issuer, Nation(1), u64::MAX)).unwrap();
        assert!(l.post(0, order(2, Issuer, Player(1), 1)).is_err());
        l.audit(0).unwrap();
    }
    #[test]
    fn lost_response() {
        let path = std::env::temp_dir().join(format!("ledger-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let mut s = crate::sim::Sim::new(Default::default(), "headless".into()).unwrap();
        let id = s.first().0.0;
        let o = order(1, Issuer, Citizen(id), 73);
        s.meta.ledger.post(0, o.clone()).unwrap();
        crate::save::Save::open(&path).unwrap().commit(&s).unwrap();
        let mut restored = crate::save::Save::open(&path).unwrap().load().unwrap();
        let l = &mut restored.meta.ledger;
        l.post(1, o).unwrap();
        assert_eq!(l.history(0).len(), 1);
        assert_eq!(l.balance(Citizen(id)), 73);
        std::fs::remove_dir_all(path).unwrap();
    }
}

impl Ledger {
    pub fn active_len(&self) -> usize {
        self.entries.len()
    }
    pub fn next_id(&self) -> Result<u64> {
        self.index
            .last_key_value()
            .map_or(self.prefix.last, |(&k, _)| k)
            .checked_add(1)
            .ok_or("ID exhausted".into())
    }
    pub fn owners(&self) -> impl Iterator<Item = Account> + '_ {
        self.balances
            .keys()
            .copied()
            .chain(self.holds.values().flat_map(|h| [h.owner, h.recipient]))
    }
}
impl crate::sim::Sim {
    pub fn owner_exists(&self, a: Account) -> bool {
        use crate::{population::Resident, sim::*, store::Id};
        match a {
            Account::Issuer => true,
            Account::Player(i) => self.db.get::<PlayerCitizen>(Id(i)).is_some(),
            Account::Citizen(i) => {
                self.db.get::<Citizen>(Id(i)).is_some() || self.db.get::<Resident>(Id(i)).is_some()
            }
            Account::Nation(i) => {
                self.db.get::<Nation>(Id(i)).is_some() || self.meta.atlas.countries.contains_key(&i)
            }
            Account::Municipality(i) => {
                self.db.get::<Settlement>(Id(i)).is_some() || self.meta.atlas.towns.contains_key(&i)
            }
            Account::Household(i) => {
                self.db.get::<Household>(Id(i)).is_some()
                    || self
                        .db
                        .world
                        .query::<&Resident>()
                        .iter()
                        .any(|r| r.person.household == i)
            }
            Account::Enterprise(i) => self.meta.companies.exists(i),
            Account::Cooperative(_) => false,
        }
    }
    pub fn money(
        &mut self,
        actor: &str,
        m: &crate::wire::Money,
        online: &[String],
    ) -> Result<String> {
        use crate::{sim::PlayerCitizen, store::Id, wire::money::Action::*};
        let player = |s: &str| {
            self.db
                .world
                .query::<(&Id, &PlayerCitizen)>()
                .iter()
                .find(|(_, p)| p.uuid == s)
                .map(|(i, _)| Account::Player(i.0))
                .ok_or("unknown player")
        };
        if !online.iter().any(|s| s == actor) {
            return Err("offline actor".into());
        }
        let a = player(actor)?;
        let tick = self.meta.clock.tick;
        let action =
            crate::wire::money::Action::try_from(m.action).map_err(|_| "unknown action")?;
        if matches!(action, InspectTrade | ConfirmDelivery | WaivePayment) {
            let id = m.reservation;
            let d = self.meta.trades.get(id)?;
            if a != d.terms.buyer && a != d.terms.seller {
                return Err("trade participant required".into());
            }
            if action == InspectTrade {
                return Ok(format!(
                    "Sale {id} {:?} {} x{} price {} deadline {}",
                    d.phase, d.terms.product, d.terms.quantity, d.terms.price, d.until
                ));
            }
            return self
                .resolve_trade(a, id, action == ConfirmDelivery)
                .map(|p| format!("Sale {id} {p:?}"));
        }
        let l = &mut self.meta.ledger;
        if matches!(action, Cancel | Capture | Hold)
            && l.held(m.reservation)
                .is_some_and(|h| h.purpose != "player escrow")
        {
            return Err("managed reservation".into());
        }
        match action {
            InspectTrade | ConfirmDelivery | WaivePayment => unreachable!(),
            Balance => {}
            Cancel => {
                l.cancel(a, m.reservation)?;
            }
            Capture => {
                if m.transaction != l.next_id()? {
                    return Err("stale transaction".into());
                }
                l.capture(tick, a, m.reservation, m.transaction)?;
            }
            Hold if l.holds.get(&m.reservation).is_some_and(|h| {
                h.owner == a && h.amount == m.amount && Ok(h.recipient) == player(&m.recipient)
            }) => {}
            Hold if m.reservation > l.hold_watermark.saturating_add(1) => {
                return Err("future reservation".into());
            }
            Hold => l.reserve(self::Hold {
                id: m.reservation,
                owner: a,
                recipient: player(&m.recipient)?,
                amount: m.amount,
                purpose: "player escrow".into(),
                until: tick.checked_add(1200).ok_or("time overflow")?,
            })?,
            Pay | Issue | Burn => {
                if action != Pay && !m.operator_creative {
                    return Err("requires creative operator".into());
                }
                let (from, to) = match action {
                    Issue => (Account::Issuer, a),
                    Burn => (a, Account::Issuer),
                    _ => (a, player(&m.recipient)?),
                };
                if m.transaction > l.next_id()? {
                    return Err("future transaction".into());
                }
                l.post(
                    tick,
                    Order {
                        id: m.transaction,
                        currency: BASE,
                        from,
                        to,
                        amount: m.amount,
                        reason: format!("{action:?} {actor}"),
                    },
                )?;
            }
        }
        let [total, available, reserved] = l.funds(a);
        Ok(format!(
            "Total {total} available {available} reserved {reserved} next {} hold {}",
            l.next_id().unwrap_or_default(),
            l.hold_watermark.saturating_add(1)
        ))
    }
}

#[test]
fn authority_and_reserves() {
    use crate::wire::{Money, money::Action::*};
    let mut s = crate::sim::Sim::new(Default::default(), "headless".into()).unwrap();
    let a = "11111111-2222-3333-4444-555555555555";
    let b = "11111111-2222-3333-4444-555555555556";
    let alice = Account::Player(s.register(a).unwrap().0);
    let bob = Account::Player(s.register(b).unwrap().0);
    let online = vec![a.to_string(), b.to_string()];
    let mut m = Money {
        action: Issue as i32,
        transaction: 1,
        amount: 50,
        ..Default::default()
    };
    assert!(s.money(a, &m, &online).is_err());
    m.operator_creative = true;
    assert!(s.money(a, &m, &[]).is_err());
    s.money(a, &m, &online).unwrap();
    m = Money {
        action: Hold as i32,
        recipient: b.into(),
        reservation: 1,
        amount: 40,
        ..Default::default()
    };
    s.money(a, &m, &online).unwrap();
    s.money(a, &m, &online).unwrap();
    assert_eq!(s.meta.ledger.funds(alice), [50, 10, 40]);
    let statement = s.wallet(a).unwrap();
    assert_eq!(
        (statement.total, statement.available, statement.reserved),
        (50, 10, 40)
    );
    assert!(s.wallet(b).unwrap().recent.is_empty());
    assert!(s.wallet("unknown").is_none());
    m.action = Pay as i32;
    m.transaction = 2;
    assert!(s.money(a, &m, &online).is_err());
    m.action = Cancel as i32;
    assert!(s.money(b, &m, &online).is_err());
    s.money(a, &m, &online).unwrap();
    assert_eq!(s.meta.ledger.funds(alice), [50, 50, 0]);
    m.action = Hold as i32;
    assert!(s.money(a, &m, &online).is_err());
    m.reservation = 2;
    s.money(a, &m, &online).unwrap();
    m.action = Capture as i32;
    s.money(a, &m, &online).unwrap();
    assert!(s.money(a, &m, &online).is_err());
    assert_eq!(s.meta.ledger.funds(bob), [40, 40, 0]);
    assert!(s.wallet(b).unwrap().recent[0].incoming);
    assert!(!s.wallet(a).unwrap().recent[0].incoming);
    assert_eq!(s.meta.ledger.funds(alice), [10, 10, 0]);
    assert!(!s.owner_exists(Account::Citizen(u64::MAX)));
    s.validate().unwrap();
}

#[test]
fn archived_escrow() {
    use Account::*;
    let dir = std::env::temp_dir().join(format!("escrow-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut l = Ledger::default();
    let o = Order {
        id: 1,
        currency: BASE,
        from: Issuer,
        to: Player(1),
        amount: 50,
        reason: "seed".into(),
    };
    l.post(0, o.clone()).unwrap();
    l.reserve(Hold {
        id: 1,
        owner: Player(1),
        recipient: Player(2),
        amount: 10,
        purpose: "grain".into(),
        until: 1200,
    })
    .unwrap();
    l.archive(&dir).unwrap();
    let bytes = serde_json::to_vec(&l).unwrap();
    let mut restored: Ledger = serde_json::from_slice(&bytes).unwrap();
    restored.restore(&dir).unwrap();
    assert_eq!(restored.funds(Player(1)), [50, 40, 10]);
    assert!(restored.post(0, o).is_err());
    assert!(restored.capture(1, Player(1), 1, 1).is_err());
    assert_eq!(restored.funds(Player(1)), [50, 40, 10]);
    restored.capture(1, Player(1), 1, 2).unwrap();
    restored.audit(1).unwrap();
    let path = dir.read_dir().unwrap().next().unwrap().unwrap().path();
    std::fs::write(path, b"[]").unwrap();
    assert!(l.restore(&dir).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bounded_holds_and_quota() {
    use Account::*;
    let mut l = Ledger::default();
    let issue = Order {
        id: 1,
        currency: BASE,
        from: Issuer,
        to: Player(1),
        amount: 80,
        reason: "seed".into(),
    };
    l.post(0, issue.clone()).unwrap();
    l.reserve(Hold {
        id: 1,
        owner: Player(1),
        recipient: Player(2),
        amount: 60,
        purpose: "food".into(),
        until: 40,
    })
    .unwrap();
    l.expire(39);
    assert_eq!(l.funds(Player(1)), [80, 20, 60]);
    l.expire(40);
    assert_eq!(l.funds(Player(1)), [80, 80, 0]);
    assert!(l.capture(41, Player(1), 1, 2).is_err());
    assert_eq!(l.totals().issued, 80);
    l.prefix.totals.bytes = ARCHIVE_BYTES;
    assert!(
        l.post(
            42,
            Order {
                id: 2,
                ..issue.clone()
            }
        )
        .is_err()
    );
    assert_eq!(l.post(42, issue).unwrap().tick, 0);
}

impl crate::sim::Sim {
    pub fn wallet(&self, actor: &str) -> Option<crate::wire::Wallet> {
        use crate::{
            sim::PlayerCitizen,
            store::Id,
            wire::{Movement, Wallet},
        };
        let id = self
            .db
            .world
            .query::<(&Id, &PlayerCitizen)>()
            .iter()
            .find(|(_, p)| p.uuid == actor)
            .map(|(i, _)| i.0)?;
        let a = Account::Player(id);
        let l = &self.meta.ledger;
        let [total, available, reserved] = l.funds(a);
        let recent = l
            .entries
            .iter()
            .rev()
            .take(512)
            .filter(|e| e.order.from == a || e.order.to == a)
            .take(6)
            .map(|e| {
                let o = &e.order;
                let category = match o.reason.split_whitespace().next().unwrap_or_default() {
                    "capital" => "capital",
                    "hold" if o.reason.contains(" trade ") => "trade",
                    "trade" | "confirmed" => "trade",
                    _ if o.from == Account::Issuer => "issue",
                    _ if o.to == Account::Issuer => "burn",
                    _ => "transfer",
                };
                Movement {
                    id: o.id,
                    tick: e.tick,
                    amount: o.amount,
                    incoming: o.to == a,
                    category: category.into(),
                }
            })
            .collect();
        Some(Wallet {
            total,
            available,
            reserved,
            recent,
        })
    }
}

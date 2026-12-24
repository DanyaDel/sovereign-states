mod tiles;
use prost::Message;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    io::{self, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    time::{Duration, Instant},
};

use frame::Kind;
use sovereign_core::wire::*;
use sovereign_core::{
    save::Save,
    sim::{Config, Sim, uuid},
};

const VERSION: u32 = 1;
const MAX: usize = 4096;

fn read_frame(reader: &mut impl Read) -> io::Result<Frame> {
    let mut size = [0; 4];
    reader.read_exact(&mut size)?;
    let len = u32::from_be_bytes(size) as usize;
    if !(1..=MAX).contains(&len) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = [0; MAX];
    reader.read_exact(&mut data[..len])?;
    Ok(Frame::decode(&data[..len])?)
}

#[derive(Default)]
struct Session {
    owner: Option<(String, String)>,
    last: u64,
    save: Option<Save>,
    sim: Option<Sim>,
}

impl Session {
    fn sync(&mut self, world: &str, input: &Sync) -> sovereign_core::Result<Stats> {
        if input.players.len() > 64 || !input.players.iter().all(|s| uuid(s)) {
            return Err("invalid players".into());
        }
        if self.sim.is_none() {
            let mut sim = match self.save.as_mut() {
                Some(db) if db.exists() => db.load()?,
                Some(_) => Sim::new(
                    Config {
                        population: 0,
                        seed: input.seed as u64,
                        towns: 0,
                        nations: 0,
                        ..Default::default()
                    },
                    world.to_owned(),
                )?,
                _ => Sim::new(Config::default(), world.to_owned())?,
            };
            if input.year_ticks >= 20 {
                sim.meta.life.ticks_per_year = input.year_ticks.into()
            }
            if input.school_ticks >= 20 {
                sim.meta.life.school_period = input.school_ticks.into()
            }
            if input.lifespan >= 18 {
                sim.meta.life.lifespan = input.lifespan
            }
            self.sim = Some(sim);
        }
        let sim = self.sim.as_mut().unwrap();
        if self
            .save
            .as_ref()
            .is_some_and(|db| db.generation < input.acknowledged)
        {
            return Err("Minecraft acknowledged a newer generation".into());
        }
        if sim.meta.world != world || input.game_tick < sim.meta.clock.tick {
            return Err("world mismatch or stale tick".into());
        }
        for player in &input.players {
            sim.register(player)?;
        }
        sim.meta.clock.paused = false;
        let done = sim.advance(input.game_tick - sim.meta.clock.tick, 128, false)?;
        sim.meta.clock.paused = input.paused;
        if input.people.len() > 6 {
            return Err("presence batch too large".into());
        }
        let mut profiles = vec![];
        let mut changed = false;
        if done {
            for v in &input.people {
                let (mut p, dirty) = sim.observe_person(v)?;
                changed |= sim.recruit(v, &mut p)?;
                profiles.push(p);
                changed |= dirty;
            }
        }
        let atlas = &mut sim.meta.atlas;
        let mut dirty = changed;
        let mut result = String::new();
        let mut wallet = None;
        let mut sale_status = SaleStatus::Rejected;
        if done {
            for v in &input.surveys {
                dirty |= atlas.observe(&v.dim, [v.x, v.y, v.z], v.height, v.terrain, v.village)?;
            }
            if let Some(o) = &input.order {
                result = if !uuid(&o.operation) {
                    "invalid operation".into()
                } else if let Some(c) = &o.company {
                    if !input.players.contains(&o.actor) {
                        "player offline".to_string()
                    } else {
                        let actor =
                            sovereign_core::ledger::Account::Player(sim.register(&o.actor)?.0);
                        match sim.company_command(actor, o, c) {
                            Ok(msg) => {
                                dirty |= c.action != 1;
                                msg
                            }
                            Err(e) => e,
                        }
                    }
                } else if let Some(sale) = &o.sale {
                    match sim.counter(o, sale, &input.players) {
                        Ok(msg) => {
                            dirty = true;
                            use sovereign_core::trade::Phase;
                            sale_status = match sim.meta.trades.get(sale.id)?.phase {
                                Phase::Funded => SaleStatus::Funded,
                                Phase::Reserved => SaleStatus::Reserved,
                                Phase::Dispatched => SaleStatus::Dispatched,
                                Phase::Settled(_) => SaleStatus::Settled,
                                Phase::Cancelled => SaleStatus::Cancelled,
                                Phase::Review => SaleStatus::Review,
                                Phase::Released => SaleStatus::Released,
                            };
                            msg
                        }
                        Err(e) => e,
                    }
                } else if let Some(m) = &o.money {
                    match sim.money(&o.actor, m, &input.players) {
                        Ok(msg) => {
                            dirty |= m.action != 0;
                            if m.action == 0 {
                                wallet = sim.wallet(&o.actor);
                            }
                            msg
                        }
                        Err(e) => e,
                    }
                } else if let Some(r) = &atlas.last_order
                    && r.operation == o.operation
                {
                    format!("OK #{}", r.target)
                } else if (o.apply || o.admit) && input.players.contains(&o.actor) {
                    match sim.passport(&o.actor, &o.applicant, o.join, o.admit) {
                        Ok(id) => {
                            dirty = true;
                            format!("Citizenship request processed #{id}")
                        }
                        Err(e) => e,
                    }
                } else if o.teacher != 0 && input.players.contains(&o.actor) {
                    match sim.school(o.teacher, &o.dim, [o.x, o.y, o.z]) {
                        Ok(t) => {
                            dirty = true;
                            format!("School #{t}")
                        }
                        Err(e) => e,
                    }
                } else if !input.players.contains(&o.actor) {
                    "player offline".into()
                } else {
                    match tiles::apply(atlas, o) {
                        Ok(id) => {
                            atlas.last_order = Some(sovereign_core::territory::Receipt {
                                operation: o.operation.clone(),
                                target: id,
                                revision: atlas.revision,
                                action: if o.settle {
                                    "settle"
                                } else if o.join != 0 {
                                    "join"
                                } else {
                                    "found"
                                }
                                .into(),
                            });
                            dirty = true;
                            format!("OK #{id}")
                        }
                        Err(e) => e,
                    }
                };
            }
        }
        if (input.checkpoint || dirty) && done {
            sim.meta.checkpoint = input.game_tick;
            if let Some(db) = self.save.as_mut()
                && let Err(e) = db.checkpoint(sim)
            {
                // A failed fsync can leave either generation on disk.
                // Re-read it before allowing any further acknowledgments.
                self.sim = None;
                return Err(e);
            }
        }
        Ok(Stats {
            sale_status: sale_status as i32,
            census: (input.district != 0).then(|| sim.census(input.district)),
            profiles,
            tick: sim.meta.clock.tick,
            checkpoint: sim.meta.checkpoint,
            citizens: sim.meta.config.population + sim.living,
            players: sim.player_count(),
            nations: sim.meta.atlas.countries.len() as u32,
            settlements: sim.meta.atlas.towns.len() as u32,
            paused: input.paused,
            caught_up: done,
            generation: self.save.as_ref().map_or(0, |db| db.generation),
            result,
            citizenship: input.players.iter().map(|p| sim.citizenship(p)).collect(),
            tiles: if wallet.is_none() && input.people.is_empty() && input.district == 0 {
                tiles::page(&sim.meta.atlas, input.cursor)
            } else {
                vec![]
            },
            revision: sim.meta.atlas.revision,
            wallet,
        })
    }
    fn reply(&mut self, input: &Frame, connected: bool) -> Kind {
        if input.stats.is_some()
            || (input.kind() == Kind::Sync) != input.sync.is_some()
            || input.version != VERSION
            || input.request <= self.last
            || input.world.is_empty()
            || input.session.is_empty()
            || input.world.len() > 64
            || input.session.len() > 64
            || self
                .owner
                .as_ref()
                .is_some_and(|(w, s)| *w != input.world || *s != input.session)
        {
            return Kind::Reject;
        }
        let result = match (connected, input.kind()) {
            (false, Kind::Hello) => {
                self.owner
                    .get_or_insert_with(|| (input.world.clone(), input.session.clone()));
                Kind::Ready
            }
            (true, Kind::Sync) => Kind::Stats,
            (true, Kind::Ping) => Kind::Pong,
            (true, Kind::Stop) => Kind::Stopped,
            _ => return Kind::Reject,
        };
        self.last = input.request;
        result
    }
}

fn serve(mut stream: UnixStream, session: &mut Session) -> io::Result<bool> {
    let timeout = Some(Duration::from_secs(15));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut connected = false;
    loop {
        let mut frame = read_frame(&mut stream)?;
        let mut reply = session.reply(&frame, connected);
        let sync = frame.sync.take();
        frame.stats = None;
        if reply == Kind::Stats {
            match session.sync(&frame.world, &sync.unwrap()) {
                Ok(stats) => frame.stats = Some(stats),
                Err(e) => {
                    eprintln!("sync failed: {e}");
                    reply = Kind::Reject;
                }
            }
        }
        frame.kind = reply as i32;
        frame.version = VERSION;
        if reply == Kind::Reject {
            frame.world.clear();
            frame.session.clear();
        }
        let data = frame.encode_to_vec();
        stream.write_all(&(data.len() as u32).to_be_bytes())?;
        stream.write_all(&data)?;
        match reply {
            Kind::Stopped => return Ok(true),
            Kind::Reject => return Ok(false),
            Kind::Ready => eprintln!("core ready request={}", frame.request),
            _ => {}
        }
        connected = true;
    }
}

fn run(listener: UnixListener, detached: &AtomicBool) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let mut session = Session::default();
    if let Some(path) = std::env::args_os().nth(3) {
        session.save = Some(Save::open(std::path::Path::new(&path)).map_err(io::Error::other)?);
    }
    let mut idle = Instant::now();
    loop {
        if detached.load(Ordering::Relaxed) {
            return Ok(());
        }
        match listener.accept() {
            Ok((socket, _)) => {
                match serve(socket, &mut session) {
                    Ok(true) => return Ok(()),
                    Ok(false) => eprintln!("rejected frame"),
                    Err(e) => eprintln!("disconnected: {e}"),
                }
                idle = Instant::now();
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if idle.elapsed() >= Duration::from_secs(30) {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

fn main() -> io::Result<()> {
    if std::env::args_os().nth(1).is_some_and(|x| x == "cli") {
        sovereign_core::cli::main_cli();
        return Ok(());
    }
    let path = std::env::args_os()
        .nth(1)
        .ok_or_else(|| io::Error::other("usage: sovereign-core SOCKET"))?;
    let listener = UnixListener::bind(&path)?;
    eprintln!("core listening protocol={VERSION}");
    // A managed JVM holds the write end of stdin for the entire child lifetime.
    let detached = std::sync::Arc::new(AtomicBool::new(false));
    if std::env::args_os()
        .nth(2)
        .is_some_and(|arg| arg == "--managed")
    {
        let signal = detached.clone();
        std::thread::spawn(move || {
            if let Err(error) = io::copy(&mut io::stdin().lock(), &mut io::sink()) {
                eprintln!("parent pipe failed: {error}");
            }
            signal.store(true, Ordering::Relaxed);
        });
    }
    let result = run(listener, &detached);
    std::fs::remove_file(&path)?;
    if detached.load(Ordering::Relaxed) {
        eprintln!("parent pipe closed");
    }
    result?;
    eprintln!("core stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lost_response_and_clock_regression() {
        let mut session = Session::default();
        let mut sample = Sync {
            game_tick: 7000,
            checkpoint: true,
            players: vec!["11111111-2222-3333-4444-555555555555".into()],
            paused: false,
            ..Default::default()
        };
        assert!(!session.sync("a", &sample).unwrap().caught_up);
        assert!(!session.sync("a", &sample).unwrap().caught_up);
        let done = session.sync("a", &sample).unwrap();
        assert_eq!((done.players, done.checkpoint), (1, 7000));
        assert_eq!(session.sync("a", &sample).unwrap(), done);
        assert!(session.sync("b", &sample).is_err());
        sample.game_tick = 6999;
        assert!(session.sync("a", &sample).is_err());
    }
    #[test]
    fn framing() {
        for size in [0u32, 4097, u32::MAX] {
            assert_eq!(
                read_frame(&mut &size.to_be_bytes()[..]).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        assert!(read_frame(&mut &[0, 0, 0, 2, 1][..]).is_err());
        assert!(read_frame(&mut &[0, 0, 0, 1, 255][..]).is_err());
    }
    #[test]
    fn ordering_and_resumption() {
        let mut s = Session::default();
        let mut f = Frame {
            version: 1,
            request: 1,
            world: "w".into(),
            session: "s".into(),
            kind: Kind::Ping as i32,
            ..Default::default()
        };
        assert_eq!(s.reply(&f, false), Kind::Reject);
        f.kind = Kind::Hello as i32;
        f.version = 2;
        assert_eq!(s.reply(&f, false), Kind::Reject);
        f.version = 1;
        assert_eq!(s.reply(&f, false), Kind::Ready);
        assert_eq!(s.reply(&f, false), Kind::Reject);
        f.request = 2;
        f.session = "other".into();
        assert_eq!(s.reply(&f, false), Kind::Reject);
        f.session = "s".into();
        assert_eq!(s.reply(&f, false), Kind::Ready);
    }
}

#[test]
fn incompatible_generation_is_read_only() {
    let path = std::env::temp_dir().join(format!("checkpoint-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let mut session = Session {
        save: Some(Save::open(&path).unwrap()),
        ..Default::default()
    };
    let mut sample = Sync {
        game_tick: 20,
        checkpoint: true,
        ..Default::default()
    };
    let stats = session.sync("test", &sample).unwrap();
    assert_eq!(stats.citizens, 0);
    let original = std::fs::read(path.join("state")).unwrap();
    sample.acknowledged = stats.generation + 1;
    assert!(session.sync("test", &sample).is_err());
    sample.acknowledged = stats.generation;
    sample.game_tick = 19;
    assert!(session.sync("test", &sample).is_err());
    assert_eq!(std::fs::read(path.join("state")).unwrap(), original);
    drop(session);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn retry_after_persisted_order() {
    let path = std::env::temp_dir().join(format!("receipt-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let actor = "11111111-2222-3333-4444-555555555555".to_string();
    let dim = "m:flat".to_string();
    let input = Sync {
        game_tick: 20,
        players: vec![actor.clone()],
        surveys: vec![Survey {
            dim: dim.clone(),
            terrain: 1,
            ..Default::default()
        }],
        order: Some(Order {
            dim,
            actor,
            operation: "12345678-2222-3333-4444-555555555555".into(),
            settle: true,
            name: "Port".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    for _ in 0..2 {
        let mut session = Session {
            save: Some(Save::open(&path).unwrap()),
            ..Default::default()
        };
        let stats = session.sync("test", &input).unwrap();
        assert_eq!(stats.result, "OK #1");
        assert_eq!((stats.settlements, stats.generation), (1, 1));
    }
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn server_money_retry() {
    let path = std::env::temp_dir().join(format!("mint-{}", std::process::id()));
    let actor = "11111111-2222-3333-4444-555555555555".to_string();
    let mut input = Sync {
        game_tick: 20,
        players: vec![actor.clone()],
        order: Some(Order {
            actor,
            operation: "12345678-2222-3333-4444-555555555555".into(),
            money: Some(Money {
                action: money::Action::Issue as i32,
                transaction: 1,
                amount: 42,
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    for i in 0..3 {
        let mut session = Session {
            save: Some(Save::open(&path).unwrap()),
            ..Default::default()
        };
        let reply = session.sync("test", &input).unwrap();
        if i == 0 {
            assert!(reply.result.contains("requires creative"));
            input
                .order
                .as_mut()
                .unwrap()
                .money
                .as_mut()
                .unwrap()
                .operator_creative = true;
        } else {
            assert!(reply.result.contains("Total 42 available 42"))
        }
    }
    std::fs::remove_dir_all(path).unwrap();
}

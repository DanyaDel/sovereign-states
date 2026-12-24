use crate::{
    Result,
    cli::{Row, Snapshot},
    sim::Sim,
    store::Store,
};
use std::{
    fs::{self, File},
    io::{BufWriter, Seek, Write},
    path::{Path, PathBuf},
};

fn err(e: impl ToString) -> String {
    e.to_string()
}
pub struct Save {
    dir: PathBuf,
    _lock: File,
    recovered: bool,
    pub generation: u64,
    watermark: u64,
}
impl Save {
    pub fn open(path: &Path) -> Result<Self> {
        fs::create_dir_all(path).map_err(err)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.join("writer.lock"))
            .map_err(err)?;
        lock.try_lock().map_err(|e| format!("writer lock: {e}"))?;
        let mut watermark = 0;
        for name in ["journal.old", "journal"] {
            let path = path.join(name);
            if path.exists() {
                for line in fs::read_to_string(path).map_err(err)?.lines() {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                        watermark = watermark.max(v["generation"].as_u64().unwrap_or(0));
                    }
                }
            }
        }
        Ok(Self {
            watermark,
            dir: path.into(),
            _lock: lock,
            recovered: false,
            generation: 0,
        })
    }
    pub fn checkpoint(&mut self, s: &mut Sim) -> Result<()> {
        s.validate()?;
        if s.meta.ledger.active_len() >= 50000 {
            s.meta.ledger.archive(&self.dir)?;
        }
        self.commit(s)
    }
    pub fn exists(&self) -> bool {
        ["state", "previous"]
            .iter()
            .any(|f| self.dir.join(f).exists())
    }
    fn read(&mut self, name: &str) -> Result<Sim> {
        let path = self.dir.join(name);
        if path.metadata().map_err(err)?.len() > 512 * 1024 * 1024 {
            return Err("oversize".into());
        }
        let data = fs::read(path).map_err(err)?;
        if data.len() < 9
            || &data[..4] != b"SSIM"
            || crc32fast::hash(&data[8..]) != u32::from_le_bytes(data[4..8].try_into().unwrap())
        {
            return Err("checksum".into());
        }
        let snap: Snapshot = match data[8] {
            1..=4 => serde_json::from_slice(&data[9..]).map_err(err)?,
            _ => return Err("unsupported snapshot version".into()),
        };
        let mut db = Store::default();
        for (id, row) in snap.rows {
            match row {
                Row::Resident(p) => db.restore(id, *p)?,
                Row::Citizen(x) => db.restore(id, x)?,
                Row::Nation(x) => db.restore(id, x)?,
                Row::Region(x) => db.restore(id, x)?,
                Row::Settlement(x) => db.restore(id, x)?,
                Row::Household(x) => db.restore(id, x)?,
                Row::PlayerCitizen(x) => db.restore(id, x)?,
                Row::Ideology(x) => db.restore(id, *x)?,
            }
        }
        db.set_next(snap.next)?;
        let mut sim = Sim {
            living: 0,
            registry: Default::default(),
            meta: snap.meta,
            db,
        };
        sim.meta
            .ledger
            .restore(&self.dir)
            .map_err(|e| format!("ledger restore: {e}"))?;
        sim.meta.ledger.expire(sim.meta.clock.tick);
        sim.meta.trades.expire(sim.meta.clock.tick);
        sim.meta.trades.rebuild_markets(&sim.meta.companies)?;
        sim.meta.labor.rebuild_deliveries();
        sim.meta.labor.expire(sim.meta.clock.tick);
        sim.meta.atlas.rebuild()?;
        sim.rebuild_people()?;
        sim.validate()?;
        self.generation = snap.generation;
        Ok(sim)
    }
    pub fn load(&mut self) -> Result<Sim> {
        match self.read("state") {
            Ok(s) => {
                self.recovered = false;
                Ok(s)
            }
            Err(e) if e.starts_with("ledger restore:") || e == "unsupported snapshot version" => {
                Err(e)
            }
            Err(e) => {
                let backup = self
                    .read("previous")
                    .map_err(|b| format!("state: {e}, previous: {b}"))?;
                self.recovered = true;
                eprintln!("recovered previous checkpoint: {e}");
                Ok(backup)
            }
        }
    }
    fn record(&self, phase: &str, generation: u64, s: &Sim) -> Result<()> {
        let path = self.dir.join("journal");
        if path.metadata().is_ok_and(|m| m.len() > 1024 * 1024) {
            fs::rename(&path, self.dir.join("journal.old")).map_err(err)?;
        }
        let mut f = File::options()
            .create(true)
            .append(true)
            .open(path)
            .map_err(err)?;
        writeln!(f,"{}",serde_json::json!({"phase":phase,"generation":generation,"world":s.meta.world,"tick":s.meta.clock.tick,"revision":s.meta.atlas.revision,"last_order":s.meta.atlas.last_order})).map_err(err)?;
        f.sync_all().map_err(err)
    }
    pub fn commit(&mut self, s: &Sim) -> Result<()> {
        s.validate()?;
        let generation = self
            .generation
            .max(self.watermark)
            .checked_add(1)
            .ok_or("generation overflow")?;
        let mut snap = s.snapshot();
        snap.generation = generation;
        let tmp = self.dir.join("pending");
        let mut file = File::create(&tmp).map_err(err)?;
        file.write_all(b"SSIM\0\0\0\0").map_err(err)?;
        let mut out = Checked {
            file: &mut file,
            hash: crc32fast::Hasher::new(),
            len: 8,
        };
        {
            let mut writer = BufWriter::with_capacity(65536, &mut out);
            writer.write_all(&[4]).map_err(err)?;
            serde_json::to_writer(&mut writer, &snap).map_err(err)?;
            writer.flush().map_err(err)?;
        }
        let crc = out.hash.finalize();
        file.seek(std::io::SeekFrom::Start(4)).map_err(err)?;
        file.write_all(&crc.to_le_bytes()).map_err(err)?;
        file.sync_all().map_err(err)?;
        self.record("prepare", generation, s)?;
        self.watermark = generation;
        let current = self.dir.join("state");
        let prev = self.dir.join("previous");
        let dir = File::open(&self.dir).map_err(err)?;
        if !self.recovered && current.exists() {
            fs::rename(&current, &prev).map_err(err)?;
            dir.sync_all().map_err(err)?;
        }
        fs::rename(tmp, &current).map_err(err)?;
        dir.sync_all().map_err(err)?;
        self.generation = generation;
        self.record("commit", generation, s)?;
        self.recovered = false;
        Ok(())
    }
}
struct Checked<'a> {
    file: &'a mut File,
    hash: crc32fast::Hasher,
    len: usize,
}
impl Write for Checked<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.len + buf.len() > 512 * 1024 * 1024 {
            return Err(std::io::Error::other("oversize"));
        }
        let n = self.file.write(buf)?;
        self.hash.update(&buf[..n]);
        self.len += n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}
#[test]
fn roundtrip() {
    let path = std::env::temp_dir().join(format!("ss-roundtrip-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let mut save = Save::open(&path).unwrap();
    assert!(Save::open(&path).is_err());
    let mut s = Sim::new(Default::default(), "world".into()).unwrap();
    save.commit(&s).unwrap();
    let mut restored = save.load().unwrap();
    assert_eq!(save.generation, 1);
    fs::rename(path.join("state"), path.join("previous")).unwrap();
    assert_eq!(save.load().unwrap().meta.clock.tick, 0);
    save.commit(&s).unwrap();
    assert_eq!(save.generation, 2);
    for m in [&mut s, &mut restored] {
        m.advance(24000, 4096, false).unwrap();
    }
    assert_eq!(
        serde_json::to_vec(&s.snapshot()).unwrap(),
        serde_json::to_vec(&restored.snapshot()).unwrap()
    );
    save.commit(&s).unwrap();
    fs::write(path.join("state"), b"broken").unwrap();
    assert_eq!(save.load().unwrap().meta.clock.tick, 0);
    save.commit(&s).unwrap();
    assert_eq!(save.load().unwrap().meta.clock.tick, 24000);
    drop(save);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn migrate_v2() {
    let path = std::env::temp_dir().join(format!("legacy-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let mut save = Save::open(&path).unwrap();
    let s = Sim::new(Default::default(), "world".into()).unwrap();
    let mut json = serde_json::to_value(s.snapshot()).unwrap();
    for field in ["applications", "passports", "schools", "life", "ledger"] {
        json["meta"].as_object_mut().unwrap().remove(field);
    }
    let mut bytes = b"SSIM\0\0\0\0\x02".to_vec();
    serde_json::to_writer(&mut bytes, &json).unwrap();
    let crc = crc32fast::hash(&bytes[8..]);
    bytes[4..8].copy_from_slice(&crc.to_le_bytes());
    fs::write(path.join("state"), &bytes).unwrap();
    let mut sim = save.load().unwrap();
    assert!(sim.registry.is_empty());
    let v = crate::wire::Presence {
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        dim: "m:flat".into(),
        ..Default::default()
    };
    let id = sim.observe_person(&v).unwrap().0.id;
    save.commit(&sim).unwrap();
    assert_eq!(fs::read(path.join("previous")).unwrap(), bytes);
    assert_eq!(save.load().unwrap().observe_person(&v).unwrap().0.id, id);
    drop(save);
    fs::remove_dir_all(path).unwrap();
}

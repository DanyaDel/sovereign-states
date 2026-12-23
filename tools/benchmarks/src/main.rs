use bevy_ecs::prelude::*;
use bevy_tasks::{ComputeTaskPool, TaskPoolBuilder};
use rayon::prelude::*;
use std::{hint::black_box, time::Instant};

#[derive(Component)]
struct Id(u64);
#[derive(Component)]
struct Economy(i64);
#[derive(Component)]
struct Needs(u32);
#[derive(Component)]
struct Skill(u32);
type Row = (Id, Economy, Needs, Skill);
fn row(i: usize) -> Row {
    (
        Id(i as u64),
        Economy(i as i64 * 3),
        Needs((i % 997) as u32),
        Skill((i % 127) as u32),
    )
}

fn update(n: &mut Needs, s: &Skill) {
    n.0 = n.0.wrapping_mul(1664525).wrapping_add(s.0);
}
fn rss() -> u64 {
    std::fs::read_to_string("/proc/self/smaps_rollup")
        .unwrap()
        .lines()
        .find(|l| l.starts_with("Rss:"))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}

fn median(mut f: impl FnMut()) -> u128 {
    for _ in 0..4 {
        f();
    }
    let mut samples = [0; 31];
    for sample in &mut samples {
        let start = Instant::now();
        f();
        *sample = start.elapsed().as_nanos();
    }
    samples.sort_unstable();
    samples[15]
}
fn verify(id: &Id, money: &Economy, needs: &Needs, skill: &Skill) {
    let (_, expected, mut n, s) = row(id.0 as usize);
    for _ in 0..70 {
        update(&mut n, &s);
    }
    assert_eq!((money.0, needs.0, skill.0), (expected.0, n.0, s.0));
}
struct Stats {
    create: u128,
    rss: u64,
    seq: u128,
    par: u128,
    delete: u128,
}

fn bevy(n: usize) -> Stats {
    ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(4).build());
    let mut world = World::new();
    let baseline = world.entities().count_spawned();
    let base = rss();
    let start = Instant::now();
    let ids: Vec<_> = (0..n).map(|i| world.spawn(row(i)).id()).collect();
    let create = start.elapsed().as_nanos();
    let memory = rss().saturating_sub(base);
    let mut q = world.query::<(&mut Needs, &Skill)>();
    let seq = median(|| {
        for (mut a, b) in q.iter_mut(&mut world) {
            update(&mut a, b);
        }
        black_box(&world);
    });
    let par = median(|| {
        q.par_iter_mut(&mut world)
            .for_each(|(mut a, b)| update(&mut a, b));
        black_box(&world);
    });
    for (id, m, a, b) in world
        .query::<(&Id, &Economy, &Needs, &Skill)>()
        .iter(&world)
    {
        verify(id, m, a, b);
    }
    let start = Instant::now();
    for &id in &ids {
        assert!(world.despawn(id));
    }
    let delete = start.elapsed().as_nanos();
    assert_eq!(world.entities().count_spawned(), baseline);
    assert_eq!(world.query::<&Id>().iter(&world).count(), 0);
    Stats {
        create,
        rss: memory,
        seq,
        par,
        delete,
    }
}

fn hecs_run(n: usize) -> Stats {
    let mut world = hecs::World::new();
    let base = rss();
    let start = Instant::now();
    let ids: Vec<_> = (0..n).map(|i| world.spawn(row(i))).collect();
    let create = start.elapsed().as_nanos();
    let memory = rss().saturating_sub(base);
    let seq = median(|| {
        for (a, b) in world.query_mut::<(&mut Needs, &Skill)>() {
            update(a, b);
        }
        black_box(&world);
    });
    let par = median(|| {
        world
            .query_mut::<(&mut Needs, &Skill)>()
            .into_iter_batched(n.div_ceil(16) as u32)
            .par_bridge()
            .for_each(|batch| {
                for (a, b) in batch {
                    update(a, b);
                }
            });
        black_box(&world);
    });
    for (id, m, a, b) in world.query_mut::<(&Id, &Economy, &Needs, &Skill)>() {
        verify(id, m, a, b);
    }
    let start = Instant::now();
    for &id in &ids {
        world.despawn(id).unwrap();
    }
    let delete = start.elapsed().as_nanos();
    assert!(world.is_empty());
    Stats {
        create,
        rss: memory,
        seq,
        par,
        delete,
    }
}

fn soa(n: usize) -> Stats {
    let base = rss();
    let start = Instant::now();
    let mut ids = Vec::with_capacity(n);
    let mut money = Vec::with_capacity(n);
    let mut needs = Vec::with_capacity(n);
    let mut skills = Vec::with_capacity(n);
    let mut index = Vec::with_capacity(n);
    for i in 0..n {
        let (id, m, a, b) = row(i);
        ids.push(id);
        money.push(m);
        needs.push(a);
        skills.push(b);
        index.push(i);
    }
    black_box((&ids, &money, &needs, &skills, &index));
    let create = start.elapsed().as_nanos();
    let memory = rss().saturating_sub(base);
    let seq = median(|| {
        for (a, b) in needs.iter_mut().zip(&skills) {
            update(a, b);
        }
        black_box(&needs);
    });
    let par = median(|| {
        needs
            .par_iter_mut()
            .zip(&skills)
            .for_each(|(a, b)| update(a, b));
        black_box(&needs);
    });
    for i in 0..n {
        verify(&ids[i], &money[i], &needs[i], &skills[i]);
    }
    let start = Instant::now();
    for i in 0..n {
        let slot = std::mem::replace(&mut index[i], usize::MAX);
        assert_eq!(ids.swap_remove(slot).0, i as u64);
        money.swap_remove(slot);
        needs.swap_remove(slot);
        skills.swap_remove(slot);
        if slot < ids.len() {
            index[ids[slot].0 as usize] = slot;
        }
    }
    black_box((&ids, &money, &needs, &skills, &index));
    let delete = start.elapsed().as_nanos();
    assert!(ids.is_empty());
    Stats {
        create,
        rss: memory,
        seq,
        par,
        delete,
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n: usize = args[2].parse().unwrap();
    assert!((1000..=1_000_000).contains(&n));
    if args[1] == "mixed" {
        mixed(n);
        return;
    }
    let run = match args[1].as_str() {
        "bevy" => bevy,
        "hecs" => hecs_run,
        "soa" => soa,
        _ => panic!("expected bevy, hecs or soa"),
    };
    if args[1] != "bevy" {
        rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build_global()
            .unwrap();
    }
    let s = run(n);
    println!(
        "{},{},{},{},{},{},{}",
        args[1], n, s.rss, s.create, s.seq, s.par, s.delete
    );
}

fn mixed(n: usize) {
    struct Home(usize);
    struct Nationality(usize);
    struct Job(usize);
    struct Pending;
    let mut w = hecs::World::new();
    for i in 0..n {
        w.spawn((Id(i as u64), Home(i % 10), Nationality(i % 3), Job(i % 29)));
    }
    let before = rss();
    let t = Instant::now();
    let mut index = vec![hecs::Entity::DANGLING; n];
    for (e, id) in w.query_mut::<(hecs::Entity, &Id)>() {
        index[id.0 as usize] = e;
    }
    let index_ns = t.elapsed().as_nanos();
    let delta = rss().saturating_sub(before);
    let events: Vec<_> = (0..n).step_by(10).collect();
    let t = Instant::now();
    for &i in &events {
        w.insert_one(index[i], Pending).unwrap();
    }
    for (_, j) in w.query_mut::<(&Pending, &mut Job)>() {
        j.0 = (j.0 + 1) % 29;
    }
    for i in events {
        w.remove_one::<Pending>(index[i]).unwrap();
    }
    let event_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    let mut count = 0;
    for (id, h, c, j) in w.query_mut::<(&Id, &Home, &Nationality, &Job)>() {
        if h.0 == 0 && c.0 == 0 && j.0 == 1 {
            count += 1;
            black_box(id.0);
        }
    }
    let query_ns = t.elapsed().as_nanos();
    assert_eq!(count, n.div_ceil(870));
    for (i, e) in index.iter().enumerate() {
        assert_eq!(w.get::<&Id>(*e).unwrap().0, i as u64);
    }
    let peak = std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find(|l| l.starts_with("VmHWM:"))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .to_owned();
    println!("{n},{index_ns},{delta},{event_ns},{query_ns},{count},{peak}");
}

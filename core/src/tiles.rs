use crate::Tile;
use prost::Message;
use sovereign_core::territory::{Atlas, coords};
use std::ops::Bound::{Excluded, Unbounded};

pub fn page(a: &Atlas, after: u64) -> Vec<Tile> {
    let mut out = vec![];
    let mut bytes = 0;
    for (&revision, (d, k)) in a.changes.range((Excluded(after), Unbounded)).take(64) {
        let (x, z) = coords(*k);
        let c = &a.dimensions[d][k];
        let l = &c.land;
        let mut t = Tile {
            dim: d.clone(),
            x,
            z,
            height: c.height,
            terrain: c.terrain,
            revision,
            jurisdiction: l.jurisdiction.unwrap_or_default(),
            region: l.region.unwrap_or_default(),
            municipality: l.municipality.unwrap_or_default(),
            disputed: !l.claims.is_empty(),
            ..Default::default()
        };
        if let Some(id) = l.settlement {
            let town = &a.towns[&id];
            t.town = id;
            t.name = town.name.clone();
            t.block_x = town.x;
            t.block_z = town.z;
        }
        if let Some(id) = l.sovereignty {
            let n = &a.countries[&id];
            t.country = id;
            t.color = n.color;
            t.state = n.name.clone();
            t.capital = n.capital;
            t.seat = a.towns[&n.capital].name.clone();
            t.ideology = n.ideology.clone();
            t.polity = n.polity.clone();
        }
        bytes += t.encoded_len() + 4;
        if bytes > 3400 {
            break;
        }
        out.push(t)
    }
    out
}

pub fn apply(a: &mut Atlas, o: &crate::Order) -> sovereign_core::Result<u64> {
    let d = &o.dim;
    if o.settle {
        return a.settle(d, [o.x, o.y, o.z], o.name.clone(), o.actor.clone());
    }
    let t = a
        .cell(d, o.x.div_euclid(16), o.z.div_euclid(16))
        .and_then(|c| c.land.municipality)
        .ok_or("stand in a settlement")?;
    if o.join != 0 {
        a.join(t, o.join)?;
        return Ok(o.join);
    }
    a.found(
        t,
        o.name.clone(),
        o.color,
        o.ideology.clone(),
        o.polity.clone(),
    )
}

#[test]
fn pagination_and_delta() {
    let mut a = Atlas::default();
    let d = format!("test:{}", "v".repeat(120));
    for x in 0..100 {
        a.edit(&d, x, -22).unwrap().terrain = 1;
    }
    let mut cursor = 0;
    let mut count = 0;
    while cursor < a.revision {
        let batch = page(&a, cursor);
        assert!(batch.iter().map(|t| t.encoded_len() + 4).sum::<usize>() <= 3400);
        for tile in &batch {
            assert!(tile.revision > cursor);
            cursor = tile.revision;
        }
        count += batch.len();
        assert!(!batch.is_empty());
    }
    assert_eq!(count, 100);
    a.edit(&d, 10, -22).unwrap().height = 10;
    assert_eq!(page(&a, cursor).len(), 1);
}

#[test]
fn survival_rules() {
    let mut a = Atlas::default();
    let actor = "11111111-2222-3333-4444-555555555555";
    let mut o = crate::Order {
        actor: actor.into(),
        dim: "m:flat".into(),
        name: "West".into(),
        settle: true,
        ..Default::default()
    };
    assert!(apply(&mut a, &o).is_err());
    a.observe("m:flat", [0, 0, 0], 64, 1, false).unwrap();
    assert_eq!(apply(&mut a, &o).unwrap(), 1);
    assert!(apply(&mut a, &o).is_err());
    o.settle = false;
    assert!(apply(&mut a, &o).is_err());
    assert!(a.countries.is_empty());
}

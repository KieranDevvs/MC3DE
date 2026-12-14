//! `resources/city/<city>_peds.pck` (docs/formats/peds.md): the pedestrians' walk mesh (the pack root), the spawner's
//! constants (inline at root +0x24) and the body types with their animation groups (the pool's +0x18 list).

use anyhow::{Context, Result, bail};
use glam::Vec3;

/// A walk-mesh polygon (0x28 bytes): its vertex indices (+0x00, count +0x20), kind (+0x22), enabled byte (+0x23), its
/// spawn weight (+0x24) and the per-polygon spawn bytes { count, cap, max } (root +0x1C, 3 bytes each).
#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    pub vertices: Vec<u16>,
    /// Indices into the pack's portal edges (+0x10, count +0x21; FUN_005A0A48).
    pub edges: Vec<u16>,
    pub kind: u8,
    pub enabled: u8,
    pub count: u8,
    pub cap: u8,
    /// +0x24: the weight the density scales into the cap (FUN_0045E180: cap = min(max, (int)(weight · density +
    /// 0.75))); every pack's cap is that at density FUN_004B9918(3) with its max.
    pub weight: f32,
    /// The third byte (s8): the cap's maximum, none when negative (the reset FUN_0045E7C8 stores 0xFF).
    pub max: i8,
}

/// A body type (the pool's +0x18 list): its name (`SANmped01`) and its animation group's name (`mped01` / `fped01`,
/// the type's +0x40 → root +0x88), and +0x48 == 1, a female type (1 on every `fped` type, 0 on every `mped` one; the
/// dive's speech line FUN_00461260 picks the female pools by it).
#[derive(Clone, Debug, PartialEq)]
pub struct BodyType {
    pub name: String,
    pub group: String,
    pub female: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PedPack {
    pub vertices: Vec<Vec3>,
    pub polygons: Vec<Polygon>,
    /// The portal edges (root +0x10, count u16 +0x14; 6 bytes): vertices a and b and the polygon across.
    pub edges: Vec<[u16; 3]>,
    pub types: Vec<BodyType>,
    /// The spawned limit (root +0x54 = spawner +0x30; FUN_0045E3B0 replaces it with min(n, 50) at setup).
    pub limit: u32,
    /// Instances in the pool (root +0x60: two arrays, counts u16 +0x04 / +0x0C).
    pub pool: u32,
    /// The active list's capacity (root +0x98, u16 +0x0A).
    pub active_capacity: u32,
    /// Polygons the zone walk tests per update (zone object +0x1C).
    pub zone_step: u32,
    /// The candidate list's capacity (zone +0x14 → { →, u16 count, u16 capacity }): FUN_00500930 tests a polygon only
    /// while the list is below it, so it never grows (100).
    pub candidate_capacity: u32,
    /// The candidate window's step (spawner +0x18 range, +0x04 = spawner +0x1C).
    pub candidate_step: u32,
    /// The per-type look counters' initial bytes (spawner +0x34 →).
    pub look_counters: Vec<u8>,
    /// The active list's update window (root +0x98 +0x04 list, range +0x08): total and step (50 / 10 in every file;
    /// the reset keeps the total until the first removal sets it to the count).
    pub slice_total: u32,
    pub slice_step: u32,
}

impl PedPack {
    pub fn parse(d: &[u8]) -> Result<PedPack> {
        if d.len() < 0x180 {
            bail!("peds pack too small");
        }
        let u32_at = |o: usize| -> Result<u32> { Ok(u32::from_le_bytes(d.get(o..o + 4).context("peds pack: read past end")?.try_into()?)) };
        let u16_at = |o: usize| -> Result<usize> { Ok(u16::from_le_bytes(d.get(o..o + 2).context("peds pack: read past end")?.try_into()?) as usize) };
        let base = u32_at(0)?;
        let ptr = |o: usize| -> Result<usize> {
            let p = u32_at(o)?;
            if p < base || (p - base) as usize + 0x80 >= d.len() {
                bail!("peds pack: pointer {p:#x} at {o:#x} outside the pack");
            }
            Ok((p - base) as usize + 0x80)
        };
        let f32_at = |o: usize| -> Result<f32> { Ok(f32::from_bits(u32_at(o)?)) };
        let cstr = |o: usize| -> String { d[o..].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect() };
        const ROOT: usize = 0x80;
        let (vo, po, to) = (ptr(ROOT)?, ptr(ROOT + 8)?, ptr(ROOT + 0x1C)?);
        let vertices = (0..u16_at(ROOT + 4)?).map(|i| Ok(Vec3::new(f32_at(vo + 12 * i)?, f32_at(vo + 12 * i + 4)?, f32_at(vo + 12 * i + 8)?))).collect::<Result<Vec<_>>>()?;
        let polygons = (0..u16_at(ROOT + 0x0C)?)
            .map(|i| {
                let p = po + 0x28 * i;
                let n = *d.get(p + 0x20).context("peds pack: polygon past end")? as usize;
                let ne = d[p + 0x21] as usize;
                Ok(Polygon {
                    vertices: (0..n.min(8)).map(|k| u16_at(p + 2 * k).map(|v| v as u16)).collect::<Result<_>>()?,
                    edges: (0..ne.min(8)).map(|k| u16_at(p + 0x10 + 2 * k).map(|v| v as u16)).collect::<Result<_>>()?,
                    kind: d[p + 0x22],
                    enabled: d[p + 0x23],
                    count: d[to + 3 * i],
                    cap: d[to + 3 * i + 1],
                    weight: f32_at(p + 0x24)?,
                    max: d[to + 3 * i + 2] as i8,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let eo = ptr(ROOT + 0x10)?;
        let edges = (0..u16_at(ROOT + 0x14)?).map(|i| Ok([u16_at(eo + 6 * i)? as u16, u16_at(eo + 6 * i + 2)? as u16, u16_at(eo + 6 * i + 4)? as u16])).collect::<Result<Vec<_>>>()?;
        let spawner = ROOT + 0x24;
        let zone = ptr(spawner + 4)?;
        let table = ptr(ROOT + 0x60 + 0x18)?;
        let list = ptr(table)?;
        let types = (0..u16_at(table + 4)?)
            .map(|i| {
                let e = ptr(list + 4 * i)?;
                Ok(BodyType { name: cstr(ptr(e + 8)?), group: cstr(ptr(e + 0x40)? + 8), female: u32_at(e + 0x48)? == 1 })
            })
            .collect::<Result<Vec<_>>>()?;
        let counters = ptr(spawner + 0x34)?;
        Ok(PedPack {
            vertices,
            limit: u32_at(ROOT + 0x54)?,
            pool: (u16_at(ROOT + 0x64)? + u16_at(ROOT + 0x6C)?) as u32,
            active_capacity: u16_at(ROOT + 0x98 + 0x0A)? as u32,
            zone_step: u32_at(zone + 0x1C)?,
            candidate_capacity: u16_at(ptr(zone + 0x14)? + 6)? as u32,
            candidate_step: u32_at(spawner + 0x1C)?,
            look_counters: d[counters..counters + types.len()].to_vec(),
            slice_total: u32_at(ROOT + 0xA4)?,
            slice_step: u32_at(ROOT + 0xA8)?,
            types,
            polygons,
            edges,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn san_diego_pack_parses() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/city/sd_peds.pck");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let p = PedPack::parse(&bytes).unwrap();
        assert_eq!((p.vertices.len(), p.polygons.len(), p.edges.len()), (2293, 1178, 2166));
        // Every portal edge joins two valid vertices into a valid polygon, and each polygon lists its own edges.
        assert!(p.edges.iter().all(|e| (e[0] as usize) < p.vertices.len() && (e[1] as usize) < p.vertices.len() && (e[2] as usize) < p.polygons.len()));
        assert!(p.polygons.iter().all(|q| q.edges.iter().all(|&e| (e as usize) < p.edges.len())));
        assert_eq!((p.limit, p.pool, p.active_capacity, p.zone_step, p.candidate_step), (50, 50, 50, 10, 20));
        assert_eq!(p.candidate_capacity, 100);
        assert_eq!(p.look_counters, vec![13, 7, 0, 8]);
        assert_eq!((p.slice_total, p.slice_step), (50, 10));
        let names: Vec<_> = p.types.iter().map(|t| (t.name.as_str(), t.group.as_str())).collect();
        assert_eq!(names, vec![("SANmped01", "mped01"), ("SANmped02", "mped01"), ("SANfped01", "fped01"), ("SANfped02", "fped01")]);
        assert!(p.polygons.iter().all(|q| (3..=8).contains(&q.vertices.len()) && q.enabled == 1));
    }
}

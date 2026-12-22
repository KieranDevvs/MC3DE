//! The city's potentially-visible set (city.md "City root" +0x1C and "Visibility", R-06): the PVS object of the
//! resident city pack `resources/city/<city>_<time>_<weather>.pck` (fixup FUN_0025B988) with the cell grid it is laid
//! on (root +0x268..+0x278, the 40 m cells of DAT_00615B44) and the city bounds (+0x238 / +0x244). The run-time
//! selection FUN_0025A550 is `mc3::cityvis`.

use anyhow::{Context, Result, bail};
use glam::{Vec3, Vec4};

/// DAT_00615B44 (initialised data, never written): the light / PVS grid's cell size.
pub const CELL_SIZE: f32 = 40.0;

/// FUN_0025B168's height when the camera's cell has no list (0xC61C3C00).
pub const NO_CELL_HEIGHT: f32 = -9999.0;

/// A cell's list (PVS +0x14 → per cell { f32 height, u16 instance runs (bit 15: a delta against the cell at x − 1),
/// u16 placement runs, the run words }). A run word is a first index (& 0x3FFF) and a run of (word >> 14) + 1.
#[derive(Clone, Debug, PartialEq)]
pub struct CellList {
    pub height: f32,
    /// The first count as stored (bit 15 included).
    pub instance_count: u16,
    pub placement_count: u16,
    /// `instance_count & 0x7FFF` instance run words, then `placement_count` placement run words.
    pub words: Vec<u16>,
}

impl CellList {
    pub fn delta(&self) -> bool {
        self.instance_count & 0x8000 != 0
    }
}

/// The PVS object and its grid.
#[derive(Clone, Debug, PartialEq)]
pub struct CityPvs {
    /// Root +0x238 / +0x244: the city bounds (FUN_00258D38 tests x and z strictly inside).
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    /// Root +0x268: the cell count; +0x26C / +0x270: the grid's width and height; +0x274 / +0x278: the cell of the
    /// grid's first column / row (FUN_00257C10 subtracts them).
    pub cells: i32,
    pub width: i32,
    pub height: i32,
    pub origin: [i32; 2],
    /// Every instance grid record's bounding sphere (PVS +0x08, vt+0x10 / +0x14: the instance object's centre
    /// +0x2C, the record's radius +0x18).
    pub instances: Vec<Vec4>,
    /// Every placement record's sphere (PVS +0x0C: world centre +0x50, radius +0x18); None for a null pointer.
    pub placements: Vec<Option<Vec4>>,
    /// +0x18: has cell lists.
    pub has_cells: bool,
    /// +0x10: per cell, its member instances and placements (12-byte records: s16 counts, pointers to s16 indices),
    /// which the fallback walk adds (FUN_0025B718).
    pub members: Vec<(Vec<u16>, Vec<u16>)>,
    /// +0x14: per cell, its list (None for a null pointer).
    pub lists: Vec<Option<CellList>>,
    /// +0x38 (per view): the blend between +0x48 and +0x44 for the fallback radius after a PVS frame.
    pub blend: [f32; 2],
    /// +0x40 byte: the camera above its cell's height + `margin` leaves the PVS.
    pub height_gate: bool,
    /// +0x44 / +0x48: the fallback radius's lower / upper bounds (650 / 1100).
    pub radius_min: f32,
    pub radius_max: f32,
    /// +0x4C byte: the PVS is used (else the fallback always).
    pub use_pvs: bool,
    /// +0x60: the height margin (10).
    pub margin: f32,
    /// +0x7104 (per view): the fallback radius (800 in the packs).
    pub radius: [f32; 2],
    /// +0x711C / +0x7120: the radius's shrink and grow steps (40 / 10).
    pub shrink: f32,
    pub grow: f32,
    /// +0x710C / +0x7110: the frame times in ms below which the radius grows and above which it shrinks (34 / 40 in
    /// the packs: FUN_0025AFF8's 17 / 20 · 60 / rate for the race's rate 30).
    pub fast_ms: f32,
    pub slow_ms: f32,
}

impl CityPvs {
    /// Reads the PVS of a city pack (root at 0x80, word 0 = the load address of file offset 0x80).
    pub fn parse(data: &[u8]) -> Result<CityPvs> {
        let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
        let u32_at = |o: usize| -> Result<u32> { Ok(u32::from_le_bytes(data.get(o..o + 4).context("read past the end")?.try_into().unwrap())) };
        let i32_at = |o: usize| -> Result<i32> { Ok(u32_at(o)? as i32) };
        let u16_at = |o: usize| -> Result<u16> { Ok(u16::from_le_bytes(data.get(o..o + 2).context("read past the end")?.try_into().unwrap())) };
        let f32_at = |o: usize| -> Result<f32> { Ok(f32::from_bits(u32_at(o)?)) };
        let byte = |o: usize| -> Result<u8> { data.get(o).copied().context("read past the end") };
        let at = |p: u32| -> Result<usize> {
            let off = p.checked_sub(base).context("pointer below the pack base")? as usize + 0x80;
            if off >= data.len() {
                bail!("pointer {p:#x} outside the pack");
            }
            Ok(off)
        };
        let root = 0x80;
        let vec3 = |o: usize| -> Result<Vec3> { Ok(Vec3::new(f32_at(o)?, f32_at(o + 4)?, f32_at(o + 8)?)) };
        let pvs = at(u32_at(root + 0x1C)?).context("no PVS (root +0x1C)")?;
        let (ni, np) = (u32_at(pvs)? as usize, u32_at(pvs + 4)? as usize);
        let (ia, pa) = (at(u32_at(pvs + 8)?)?, at(u32_at(pvs + 12)?)?);
        let mut instances = Vec::with_capacity(ni);
        for i in 0..ni {
            let rec = at(u32_at(ia + 4 * i)?)?;
            let obj = at(u32_at(rec + 0x0C)?)?;
            instances.push(vec3(obj + 0x2C)?.extend(f32_at(rec + 0x18)?));
        }
        let mut placements = Vec::with_capacity(np);
        for i in 0..np {
            let p = u32_at(pa + 4 * i)?;
            placements.push(if p == 0 { None } else {
                let rec = at(p)?;
                Some(vec3(rec + 0x50)?.extend(f32_at(rec + 0x18)?))
            });
        }
        let cells = i32_at(root + 0x268)?;
        let n = cells.max(0) as usize;
        let mut members = Vec::with_capacity(n);
        if u32_at(pvs + 0x10)? != 0 {
            let recs = at(u32_at(pvs + 0x10)?)?;
            for c in 0..n {
                let o = recs + 12 * c;
                let list = |count: i16, p: u32| -> Result<Vec<u16>> {
                    if count <= 0 || p == 0 {
                        return Ok(Vec::new());
                    }
                    let a = at(p)?;
                    (0..count as usize).map(|k| u16_at(a + 2 * k)).collect()
                };
                members.push((list(u16_at(o)? as i16, u32_at(o + 4)?)?, list(u16_at(o + 2)? as i16, u32_at(o + 8)?)?));
            }
        }
        let mut lists = Vec::with_capacity(n);
        if u32_at(pvs + 0x14)? != 0 {
            let ptrs = at(u32_at(pvs + 0x14)?)?;
            for c in 0..n {
                let p = u32_at(ptrs + 4 * c)?;
                lists.push(if p == 0 { None } else {
                    let o = at(p)?;
                    let (a, b) = (u16_at(o + 4)?, u16_at(o + 6)?);
                    let words = ((a & 0x7FFF) as usize + b as usize, o + 8);
                    Some(CellList { height: f32_at(o)?, instance_count: a, placement_count: b, words: (0..words.0).map(|k| u16_at(words.1 + 2 * k)).collect::<Result<_>>()? })
                });
            }
        }
        Ok(CityPvs {
            bounds_min: vec3(root + 0x238)?,
            bounds_max: vec3(root + 0x244)?,
            cells,
            width: i32_at(root + 0x26C)?,
            height: i32_at(root + 0x270)?,
            origin: [i32_at(root + 0x274)?, i32_at(root + 0x278)?],
            instances,
            placements,
            has_cells: byte(pvs + 0x18)? != 0,
            members,
            lists,
            blend: [f32_at(pvs + 0x38)?, f32_at(pvs + 0x3C)?],
            height_gate: byte(pvs + 0x40)? != 0,
            radius_min: f32_at(pvs + 0x44)?,
            radius_max: f32_at(pvs + 0x48)?,
            use_pvs: byte(pvs + 0x4C)? != 0,
            margin: f32_at(pvs + 0x60)?,
            radius: [f32_at(pvs + 0x7104)?, f32_at(pvs + 0x7108)?],
            shrink: f32_at(pvs + 0x711C)?,
            grow: f32_at(pvs + 0x7120)?,
            fast_ms: f32_at(pvs + 0x710C)?,
            slow_ms: f32_at(pvs + 0x7110)?,
        })
    }

    /// FUN_00258D38: the point is strictly inside the city bounds in x and z.
    pub fn inside(&self, p: Vec3) -> bool {
        self.bounds_min.x < p.x && p.x < self.bounds_max.x && self.bounds_min.z < p.z && p.z < self.bounds_max.z
    }

    /// FUN_00257C78 / FUN_00257C10: the grid cell (x, z) of a point (floor of the coordinate / 40, less the origin).
    pub fn cell_of(&self, p: Vec3) -> (i32, i32) {
        ((p.x / CELL_SIZE).floor() as i32 - self.origin[0], (p.z / CELL_SIZE).floor() as i32 - self.origin[1])
    }

    /// FUN_00257CF0 → FUN_00257D20: the centre of cell (x, z) at height 0.
    pub fn cell_centre(&self, x: i32, z: i32) -> Vec3 {
        let h = CELL_SIZE * 0.5;
        Vec3::new((x + self.origin[0]) as f32 * CELL_SIZE + h, 0.0, (z + self.origin[1]) as f32 * CELL_SIZE + h)
    }

    /// FUN_0025B120: the cell index, or −1 outside; x and z may equal the width / height (the bounds test is ≤), so
    /// x = width reaches the next row's first cell.
    pub fn cell_index(&self, x: i32, z: i32) -> i32 {
        if 0 <= x && x <= self.width && 0 <= z && z <= self.height { z * self.width + x } else { -1 }
    }

    /// FUN_0025B168: the cell's height and list; (−9999, None) without cells, outside the grid or for a null list.
    pub fn cell(&self, x: i32, z: i32) -> (f32, Option<&CellList>) {
        if !self.has_cells {
            return (NO_CELL_HEIGHT, None);
        }
        let i = self.cell_index(x, z);
        if i >= self.cells || i < 0 {
            // FUN_0025B168 compares the index (−1 included) with the count only; −1 would read the pointer before
            // the array, which the grid's bounds never let the camera reach (the city bounds lie inside the grid).
            return (NO_CELL_HEIGHT, None);
        }
        match self.lists.get(i as usize).and_then(|l| l.as_ref()) {
            Some(l) => (l.height, Some(l)),
            None => (NO_CELL_HEIGHT, None),
        }
    }
}

/// Expands run words into indices (FUN_0025A550: index = word & 0x3FFF, then (word >> 14) more).
pub fn expand(words: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    for &w in words {
        let first = w & 0x3FFF;
        for k in 0..=(w >> 14) {
            out.push(first + k);
        }
    }
    out
}

/// FUN_0025A550's merge of a delta cell's list with its neighbour's (x − 1): each neighbour index is looked up by a
/// forward scan of the cell's own (ascending) list; a match removes both (the own entry becomes 0xFFFF), otherwise
/// the index is appended. So the result is the symmetric difference, own entries first. 0xFFFF entries are kept,
/// as in the game's buffer; the walk skips them.
pub fn merge(own: &[u16], neighbour: &[u16]) -> Vec<u16> {
    let mut buf = own.to_vec();
    let n = own.len();
    let mut j = 0;
    for &v in neighbour {
        if j < n {
            while j < n && buf[j] < v {
                j += 1;
            }
            if j < n && buf[j] == v {
                buf[j] = 0xFFFF;
                j += 1;
                continue;
            }
        }
        buf.push(v);
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_expand_and_deltas_cancel() {
        // 5..7 (a run of three), 20.
        assert_eq!(expand(&[0x8005, 20]), vec![5, 6, 7, 20]);
        // Shared entries leave both lists; the neighbour's others are appended.
        assert_eq!(merge(&[2, 5, 9], &[1, 5, 12]), vec![2, 0xFFFF, 9, 1, 12]);
        assert_eq!(merge(&[], &[3, 4]), vec![3, 4]);
        assert_eq!(merge(&[3, 4], &[]), vec![3, 4]);
    }

    #[test]
    fn atlanta_pvs() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/city/atlanta_midnight_clear.pck");
        let Ok(data) = crate::fs::read(p) else { return };
        let pvs = CityPvs::parse(&data).unwrap();
        assert_eq!((pvs.instances.len(), pvs.placements.len()), (651, 3608));
        assert_eq!((pvs.cells, pvs.width, pvs.height, pvs.origin), (3968, 64, 62, [-33, -34]));
        assert_eq!((pvs.radius_min, pvs.radius_max, pvs.radius, pvs.margin), (650.0, 1100.0, [800.0, 800.0], 10.0));
        assert_eq!((pvs.shrink, pvs.grow, pvs.use_pvs, pvs.height_gate), (40.0, 10.0, true, true));
        assert_eq!((pvs.fast_ms, pvs.slow_ms, pvs.blend), (34.0, 40.0, [0.0, 0.0]));
        assert_eq!(pvs.lists.iter().flatten().count(), 2158);
        // No delta cell's neighbour is itself a delta.
        for (i, l) in pvs.lists.iter().enumerate() {
            if l.as_ref().is_some_and(|l| l.delta()) {
                assert!(!pvs.lists[i - 1].as_ref().is_some_and(|n| n.delta()));
            }
        }
    }
}

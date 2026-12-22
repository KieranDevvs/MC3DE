//! Car damage zones (`tune/vehicle/customdata/<car>/<car>.damage`), read by the car constructor FUN_002C55A0
//! (keywords at 0x648390: `damage`, `num_zones`, `zone`, `num_subzones`, `zonebounds`, `num_window_zones`):
//! - `num_zones n` (car +0x1830), then per zone `zone i`, `num_subzones k` and k sub-zones of a face normal (vec3) and
//!   a UV rectangle (vec2 min, vec2 max) — the zone records are 0xAC bytes from +0x1834, sub-zones 7 words each;
//! - `zonebounds`, then per zone `zone i` and a box (vec3 min, vec3 max); the reader also stores the centre and the
//!   radius (half the diagonal) and its square (records 0x40 bytes from +0x2300);
//! - `num_window_zones m` (+0x2720), then window zones in the same form, each sub-zone with a UV transform
//!   initialised to (0, 0, 1, 1).
//! Lines starting with `;` are comments (the files' first line).

#[cfg(test)]
use crate::fs::OnDisk as _;
use anyhow::{Context, Result, bail};
use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubZone {
    pub normal: Vec3,
    pub uv_min: Vec2,
    pub uv_max: Vec2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub subzones: Vec<SubZone>,
    /// The `zonebounds` box (min, max), for body zones.
    pub bounds: Option<(Vec3, Vec3)>,
}

impl Zone {
    /// Centre and radius as the reader derives them (half the box diagonal).
    pub fn sphere(&self) -> Option<(Vec3, f32)> {
        self.bounds.map(|(lo, hi)| ((lo + hi) * 0.5, (hi - lo).length() * 0.5))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Damage {
    pub zones: Vec<Zone>,
    pub window_zones: Vec<Zone>,
}

pub fn parse(text: &str) -> Result<Damage> {
    let words: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with(';')).flat_map(str::split_whitespace).collect();
    let mut i = 0;
    let next = |i: &mut usize| -> Result<&str> {
        let w = *words.get(*i).context("unexpected end of .damage")?;
        *i += 1;
        Ok(w)
    };
    let expect = |i: &mut usize, k: &str| -> Result<()> {
        let w = next(i)?;
        if w != k {
            bail!("{k:?} expected, found {w:?}");
        }
        Ok(())
    };
    let num = |i: &mut usize| -> Result<f32> {
        let w = next(i)?;
        w.parse::<f32>().with_context(|| format!("number expected, found {w:?}"))
    };
    let count = |i: &mut usize| -> Result<usize> {
        let w = next(i)?;
        w.parse::<usize>().with_context(|| format!("count expected, found {w:?}"))
    };
    let zones = |i: &mut usize, n: usize| -> Result<Vec<Zone>> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            expect(i, "zone")?;
            count(i)?;
            expect(i, "num_subzones")?;
            let k = count(i)?;
            let mut subzones = Vec::with_capacity(k);
            for _ in 0..k {
                let normal = Vec3::new(num(i)?, num(i)?, num(i)?);
                let uv_min = Vec2::new(num(i)?, num(i)?);
                let uv_max = Vec2::new(num(i)?, num(i)?);
                subzones.push(SubZone { normal, uv_min, uv_max });
            }
            out.push(Zone { subzones, bounds: None });
        }
        Ok(out)
    };
    expect(&mut i, "num_zones")?;
    let n = count(&mut i)?;
    let mut body = zones(&mut i, n)?;
    expect(&mut i, "zonebounds")?;
    for z in &mut body {
        expect(&mut i, "zone")?;
        count(&mut i)?;
        let lo = Vec3::new(num(&mut i)?, num(&mut i)?, num(&mut i)?);
        let hi = Vec3::new(num(&mut i)?, num(&mut i)?, num(&mut i)?);
        z.bounds = Some((lo, hi));
    }
    expect(&mut i, "num_window_zones")?;
    let m = count(&mut i)?;
    let window_zones = zones(&mut i, m)?;
    Ok(Damage { zones: body, window_zones })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections() {
        let d = parse("; comment\nnum_zones 1\nzone 0\nnum_subzones 1\n0 1 0\n0.25 0.5\n0.5 0.9\nzonebounds\nzone 0\n-1 0 -2 1 1 0\nnum_window_zones 0\n").unwrap();
        assert_eq!(d.zones[0].subzones[0].uv_max, Vec2::new(0.5, 0.9));
        let (c, r) = d.zones[0].sphere().unwrap();
        assert_eq!(c, Vec3::new(0.0, 0.5, -1.0));
        assert!((r - 1.5).abs() < 1e-6);
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every `.damage` parses.
    #[test]
    fn every_damage_parses() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle/customdata");
        if !dir.on_disk() {
            return;
        }
        let mut n = 0;
        for car in crate::fs::read_dir(&dir).unwrap().flatten() {
            for f in crate::fs::read_dir(car.path()).into_iter().flatten().flatten() {
                if f.path().extension().is_some_and(|x| x == "damage") {
                    parse(&crate::overlay::read_to_string(f.path()).unwrap()).unwrap_or_else(|e| panic!("{}: {e:#}", f.path().display()));
                    n += 1;
                }
            }
        }
        assert!(n >= 79, "{n} .damage files");
    }
}

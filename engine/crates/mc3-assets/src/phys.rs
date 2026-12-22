//! Physics archetypes (`tune/phys/*.phys`, `tune/rider/*.phys`; version 100): traffic-vehicle bodies
//! (`<vehicle>_bound.phys`), peds and ragdolls. The reader (keyword table at 0x66D4C0..0x66D5A0):
//! - FUN_004D8B20: `version:`, `type:` (`PHYS` or `DAMP`), `boundsource:` (`file` / `local`), then `TypeFlags:`
//!   +0x10, `IncludeFlags:` +0x14, `PropertyFlags:` +0x18 (u16);
//! - FUN_004D9020: `mass:` +0x1C (or `density:`: mass = bound volume (vt+0x5C) × density × 1000; with neither,
//!   the volume × DAT_00619EE0 × 1000), +0x20 = 1 / mass; `angInertia:` +0x24 (vec3), or `inertiaBox:` (x, y, z)
//!   giving mass / 12 · (y² + z², x² + z², x² + y²), or the bound's own inertia (vt+0x60) × `inertiaScale:`;
//!   `gravityFactor:` +0x3C;
//! - FUN_004D95B8 (type `DAMP`): a `damping { … }` block of `linearC:` +0x40, `linearV:` +0x4C, `linearV2:` +0x58,
//!   `angularC:` +0x64, `angularV:` +0x70, `angularV2:` +0x7C (vec3 each; present flags +0x88..+0x8D).

#[cfg(test)]
use crate::fs::OnDisk as _;
use anyhow::{Context, Result, bail};
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mass {
    Given(f32),
    /// Mass = bound volume × density × 1000.
    Density(f32),
    /// Neither keyword: bound volume × DAT_00619EE0 × 1000.
    Default,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inertia {
    Given(Vec3),
    /// `inertiaBox:` box extents (the inertia is mass / 12 · (y² + z², x² + z², x² + y²)).
    Box(Vec3),
    /// The bound's own inertia for the mass, × `inertiaScale:` (1 when absent).
    FromBound { scale: f32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Damping {
    pub linear_c: Option<Vec3>,
    pub linear_v: Option<Vec3>,
    pub linear_v2: Option<Vec3>,
    pub angular_c: Option<Vec3>,
    pub angular_v: Option<Vec3>,
    pub angular_v2: Option<Vec3>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Archetype {
    /// `PHYS` or `DAMP`.
    pub kind: String,
    /// `boundsource: file <name>` (the name) or `local` (an inline bound, not kept).
    pub bound_source: Option<String>,
    pub type_flags: Option<u32>,
    pub include_flags: Option<u32>,
    pub property_flags: Option<u16>,
    pub mass: Mass,
    pub inertia: Inertia,
    pub gravity_factor: Option<f32>,
    pub damping: Option<Damping>,
}

impl Inertia {
    /// The angular inertia for a mass, when it does not depend on the bound.
    pub fn resolve(&self, mass: f32) -> Option<Vec3> {
        match *self {
            Inertia::Given(v) => Some(v),
            Inertia::Box(b) => Some(mass / 12.0 * Vec3::new(b.y * b.y + b.z * b.z, b.x * b.x + b.z * b.z, b.x * b.x + b.y * b.y)),
            Inertia::FromBound { .. } => None,
        }
    }
}

/// Parses a `.phys` file.
pub fn parse(text: &str) -> Result<Archetype> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut i = 0;
    let next = |i: &mut usize| -> Result<&str> {
        let w = *words.get(*i).context("unexpected end of .phys")?;
        *i += 1;
        Ok(w)
    };
    let num = |i: &mut usize| -> Result<f32> {
        let w = next(i)?;
        w.parse::<f32>().with_context(|| format!("number expected, found {w:?}"))
    };
    let vec3 = |i: &mut usize| -> Result<Vec3> { Ok(Vec3::new(num(i)?, num(i)?, num(i)?)) };
    let int = |i: &mut usize| -> Result<u32> {
        let w = next(i)?;
        let v = if let Some(h) = w.strip_prefix("0x") { u32::from_str_radix(h, 16) } else { w.parse::<u32>() };
        v.with_context(|| format!("integer expected, found {w:?}"))
    };
    let mut a = Archetype {
        kind: String::new(),
        bound_source: None,
        type_flags: None,
        include_flags: None,
        property_flags: None,
        mass: Mass::Default,
        inertia: Inertia::FromBound { scale: 1.0 },
        gravity_factor: None,
        damping: None,
    };
    let mut inertia_scale = None;
    while i < words.len() {
        match next(&mut i)? {
            "version:" => {
                next(&mut i)?;
            }
            "type:" => a.kind = next(&mut i)?.to_string(),
            // `boundsource: file <name>` names the bound file; `local` is followed by an inline `{ … }` bound
            // (FUN_004D8B20 compares the word with "file" / "local").
            "boundsource:" => match next(&mut i)? {
                "file" => a.bound_source = Some(next(&mut i)?.to_string()),
                "local" => {
                    if next(&mut i)? != "{" {
                        bail!("boundsource local: '{{' expected");
                    }
                    let mut depth = 1;
                    while depth > 0 {
                        match next(&mut i)? {
                            "{" => depth += 1,
                            "}" => depth -= 1,
                            _ => {}
                        }
                    }
                    a.bound_source = Some("local".into());
                }
                other => bail!("boundsource: unknown {other:?}"),
            },
            "TypeFlags:" => a.type_flags = Some(int(&mut i)?),
            "IncludeFlags:" => a.include_flags = Some(int(&mut i)?),
            "PropertyFlags:" => a.property_flags = Some(int(&mut i)? as u16),
            "mass:" => a.mass = Mass::Given(num(&mut i)?),
            "density:" => {
                let d = num(&mut i)?;
                if !matches!(a.mass, Mass::Given(_)) {
                    a.mass = Mass::Density(d);
                }
            }
            "angInertia:" => a.inertia = Inertia::Given(vec3(&mut i)?),
            "inertiaBox:" => {
                let b = vec3(&mut i)?;
                if !matches!(a.inertia, Inertia::Given(_)) {
                    a.inertia = Inertia::Box(b);
                }
            }
            "inertiaScale:" => inertia_scale = Some(num(&mut i)?),
            "gravityFactor:" => a.gravity_factor = Some(num(&mut i)?),
            "damping" => {
                if next(&mut i)? != "{" {
                    bail!("damping: '{{' expected");
                }
                let mut d = Damping::default();
                loop {
                    let key = next(&mut i)?;
                    let slot = match key {
                        "}" => break,
                        "linearC:" => &mut d.linear_c,
                        "linearV:" => &mut d.linear_v,
                        "linearV2:" => &mut d.linear_v2,
                        "angularC:" => &mut d.angular_c,
                        "angularV:" => &mut d.angular_v,
                        "angularV2:" => &mut d.angular_v2,
                        other => bail!("damping: unknown key {other}"),
                    };
                    *slot = Some(vec3(&mut i)?);
                }
                a.damping = Some(d);
            }
            other => bail!("unknown .phys key {other:?}"),
        }
    }
    if let (Inertia::FromBound { .. }, Some(s)) = (a.inertia, inertia_scale) {
        a.inertia = Inertia::FromBound { scale: s };
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fields() {
        let a = parse("version: 100\ntype: PHYS\n\nmass: 10000.000000 \nangInertia: 1 2 3\n").unwrap();
        assert_eq!(a.mass, Mass::Given(10000.0));
        assert_eq!(a.inertia.resolve(10000.0), Some(Vec3::new(1.0, 2.0, 3.0)));
        let b = parse("version: 100\ntype: PHYS\nmass: 12\ninertiaBox: 1 2 3\n").unwrap();
        assert_eq!(b.inertia.resolve(12.0), Some(Vec3::new(13.0, 10.0, 5.0)));
        let d = parse("version: 100\ntype: DAMP\nmass: 25\ndamping {\n linearC: 0.1 0.2 0.3\n angularV2: 1 1 1\n}\n").unwrap();
        assert_eq!(d.damping.unwrap().linear_c, Some(Vec3::new(0.1, 0.2, 0.3)));
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every `.phys` parses.
    #[test]
    fn every_phys_parses() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        if !root.on_disk() {
            return;
        }
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in crate::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.dir_on_disk() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("phys")) {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&root, &mut files);
        for f in &files {
            parse(&crate::overlay::read_to_string(f).unwrap()).unwrap_or_else(|e| panic!("{}: {e:#}", f.display()));
        }
        assert!(files.len() >= 35, "{} .phys files", files.len());
    }
}

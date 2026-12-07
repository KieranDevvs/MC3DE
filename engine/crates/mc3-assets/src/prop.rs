//! Prop types from the prop packs (`resources/prop/*.pck`): memory images whose word 0 is the load address of file
//! offset 0x80 and whose word at 0x80 points to the prop type (FUN_003950A8 layout). See docs/formats/city.md
//! ("Object light rig"). Only the name and the point-light definitions are read here.

use anyhow::{Context, Result, bail};
use glam::{Vec3, Vec4};

/// A point-light definition (tune vtable 0x635A60, 0xB0 bytes; registration FUN_00595B18).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightDef {
    /// `type` +0x0C.
    pub kind: i32,
    /// `intensity` +0x10: the strength exponent (capped at 50 by the rig) and ambient weight.
    pub intensity: f32,
    /// Range +0x14 (not a tune key; the constructor's 20).
    pub range: f32,
    /// The template's `matrix:` vectors +0x18 / +0x24 (position, presumably direction).
    pub position: Vec3,
    pub direction: Vec3,
    pub color: Vec4,
    pub glow_color: Vec4,
    pub cone_color: Vec4,
    pub flare_color: Vec4,
    pub reflection_color: Vec4,
    pub draw_glow: bool,
    pub draw_cone: bool,
    pub draw_flare: bool,
    pub decay_rate: f32,
    pub spot_angle: f32,
    pub spot_dropoff: f32,
    pub glow_offset: f32,
    pub cone_size: f32,
    pub cone_intensity: f32,
    pub cone_offset: f32,
    pub flare_offset: f32,
    pub flare_size: f32,
    /// +0x80: bit 0 flashing (the glow and flare colours × a cosine, FUN_00259FA0), bit 1 directional (the glow
    /// record's facing test, FUN_00252300).
    pub flags: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropType {
    pub name: String,
    pub lights: Vec<LightDef>,
}

struct Image<'a> {
    data: &'a [u8],
    base: u32,
}

impl Image<'_> {
    fn u32(&self, off: usize) -> Result<u32> {
        let b = self.data.get(off..off + 4).context("read past the end of the pack")?;
        Ok(u32::from_le_bytes(b.try_into().unwrap()))
    }
    fn f32(&self, off: usize) -> Result<f32> {
        Ok(f32::from_bits(self.u32(off)?))
    }
    fn vec3(&self, off: usize) -> Result<Vec3> {
        Ok(Vec3::new(self.f32(off)?, self.f32(off + 4)?, self.f32(off + 8)?))
    }
    fn vec4(&self, off: usize) -> Result<Vec4> {
        Ok(Vec4::new(self.f32(off)?, self.f32(off + 4)?, self.f32(off + 8)?, self.f32(off + 12)?))
    }
    fn byte(&self, off: usize) -> Result<u8> {
        self.data.get(off).copied().context("read past the end of the pack")
    }
    /// File offset of a pointer (`ptr − base + 0x80`).
    fn at(&self, ptr: u32) -> Result<usize> {
        let off = ptr.checked_sub(self.base).context("pointer below the pack base")? as usize + 0x80;
        if off >= self.data.len() {
            bail!("pointer {ptr:#x} outside the pack");
        }
        Ok(off)
    }
}

impl PropType {
    pub fn parse(data: &[u8]) -> Result<PropType> {
        let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
        let img = Image { data, base };
        let t = img.at(img.u32(0x80)?)?;
        let name_at = img.at(img.u32(t + 0x08)?)?;
        let name: String = data[name_at..].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
        let count = img.byte(t + 0x97)? as i8;
        let mut lights = Vec::new();
        if count > 0 {
            let defs = img.at(img.u32(t + 0xB0)?)?;
            for i in 0..count as usize {
                let d = defs + i * 0xB0;
                lights.push(light_def(&img, d)?);
            }
        }
        Ok(PropType { name, lights })
    }
}

/// Read one 0xB0-byte definition at file offset `d`.
fn light_def(img: &Image, d: usize) -> Result<LightDef> {
    Ok(LightDef {
        kind: img.u32(d + 0x0C)? as i32,
        intensity: img.f32(d + 0x10)?,
        range: img.f32(d + 0x14)?,
        position: img.vec3(d + 0x18)?,
        direction: img.vec3(d + 0x24)?,
        color: img.vec4(d + 0x30)?,
        glow_color: img.vec4(d + 0x40)?,
        cone_color: img.vec4(d + 0x50)?,
        flare_color: img.vec4(d + 0x60)?,
        reflection_color: img.vec4(d + 0x70)?,
        draw_glow: img.byte(d + 0x81)? != 0,
        draw_cone: img.byte(d + 0x82)? != 0,
        draw_flare: img.byte(d + 0x83)? != 0,
        decay_rate: img.f32(d + 0x84)?,
        spot_angle: img.f32(d + 0x88)?,
        spot_dropoff: img.f32(d + 0x8C)?,
        glow_offset: img.f32(d + 0x90)?,
        cone_size: img.f32(d + 0x94)?,
        cone_intensity: img.f32(d + 0x98)?,
        cone_offset: img.f32(d + 0x9C)?,
        flare_offset: img.f32(d + 0xA0)?,
        flare_size: img.f32(d + 0xA4)?,
        flags: img.byte(d + 0x80)?,
    })
}

/// A light already placed in the city (the 0x24-byte instance, FUN_0025A368): world position +0x00, direction
/// +0x10 (the glow record's z row), definition +0x1C, light-grid cell +0x20, flags +0x22 (bit 0 active, bit 2 glow
/// drawn, bit 3 the glow queued last frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedLight {
    pub position: Vec3,
    pub direction: Vec3,
    pub cell: i16,
    pub flags: u8,
    pub def: LightDef,
}

/// Where each prop class keeps its pre-built light instances (the FUN_00390610 call in the class fixups of the
/// jump table 0x65BA70): class 0 +0x14 (FUN_00391CD8), 2 +0x2C (FUN_00397960), 9 / 10 / 23 / 24 +0x18 (the base
/// FUN_0038B840), 16 +0x80 (FUN_00397AE0), 20 +0xB0 (FUN_00391918). Lit types only occur in these classes in the
/// shipped libraries.
fn light_array_offset(class: usize) -> Option<usize> {
    match class {
        0 => Some(0x14),
        2 => Some(0x2C),
        9 | 10 | 23 | 24 => Some(0x18),
        16 => Some(0x80),
        20 => Some(0xB0),
        _ => None,
    }
}

/// Where a lit prop's world matrix comes from (its class vt+0x24).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// Row-vector rows x, y, z and the origin: classes 2 / 16 (FUN_003977C0: the XYZ Euler angles at +0x20 and the
    /// position at +0x14), 9 / 10 / 23 / 24 (0x5C32C0) and 20 (FUN_005C4300): a 4 × 3 matrix inline at +0x30.
    Fixed([Vec3; 4]),
    /// Class 0 (FUN_00391A70): identity x / y rows, the z row and origin of the first light whose flags +0x22 have
    /// bits 3 (queued last frame) and 0 (active), else of light 0.
    FirstLight,
}

/// A placed prop with lights (the props the prop manager collects, FUN_0038CB68): its placement, its type's
/// bounding sphere (centre +0xA4, radius +0xA0) and draw distance (+0x9C: radius · 25 clamped to 100..800 by the
/// template loader FUN_00395410), its enabled bit (instance +8 bit 7) and its light instances.
#[derive(Clone, Debug, PartialEq)]
pub struct LitProp {
    pub placement: Placement,
    pub centre: Vec3,
    pub radius: f32,
    pub draw_distance: f32,
    pub enabled: bool,
    pub lights: Vec<PlacedLight>,
}

impl LitProp {
    /// The world matrix rows (x, y, z, origin) for this frame.
    pub fn rows(&self) -> [Vec3; 4] {
        match self.placement {
            Placement::Fixed(m) => m,
            Placement::FirstLight => {
                let l = self.lights.iter().find(|l| l.flags & 8 != 0 && l.flags & 1 != 0).or(self.lights.first());
                let (z, o) = l.map_or((Vec3::Z, Vec3::ZERO), |l| (l.direction, l.position));
                [Vec3::X, Vec3::Y, z, o]
            }
        }
    }

    /// FUN_0038EDE0: the type's sphere centre through the rows.
    pub fn world_centre(&self) -> Vec3 {
        let [x, y, z, o] = self.rows();
        x * self.centre.x + y * self.centre.y + z * self.centre.z + o
    }
}

/// FUN_00240040's rotation rows from XYZ Euler angles (city.md "Prop passes").
fn euler_rows(a: Vec3) -> [Vec3; 3] {
    let (sx, cx) = a.x.sin_cos();
    let (sy, cy) = a.y.sin_cos();
    let (sz, cz) = a.z.sin_cos();
    [
        Vec3::new(cy * cz, cy * sz, -sy),
        Vec3::new(sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy),
        Vec3::new(cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy),
    ]
}

/// A city props library `resources/prop/<city>_<time>_<weather>[_garage]_props.pck` (fixup FUN_00394240): 29
/// class lists (count +0x10 + 4k, pointer array +0x84 + 4k) of placed instances, each pointing to its prop type
/// at +0x0C. Only the pre-built lights are read.
pub fn library_lights(data: &[u8]) -> Result<Vec<PlacedLight>> {
    Ok(library_lit_props(data)?.into_iter().flat_map(|p| p.lights).collect())
}

/// The library's lit props (see `library_lights`), with their placement, sphere and draw distance.
pub fn library_lit_props(data: &[u8]) -> Result<Vec<LitProp>> {
    let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
    let img = Image { data, base };
    let root = 0x80;
    let mut props = Vec::new();
    for class in 0..29 {
        let count = img.u32(root + 0x10 + 4 * class)? as i32;
        let array = img.u32(root + 0x84 + 4 * class)?;
        if count <= 0 || array == 0 {
            continue;
        }
        let array = img.at(array)?;
        for i in 0..count as usize {
            let inst = img.at(img.u32(array + 4 * i)?)?;
            let ty = img.u32(inst + 0x0C)?;
            if ty == 0 {
                continue;
            }
            let n = img.byte(img.at(ty)? + 0x97)? as i8;
            if n <= 0 {
                continue;
            }
            let Some(off) = light_array_offset(class) else { bail!("lit prop in class {class} without a known light array") };
            let records = img.u32(inst + off)?;
            if records == 0 {
                continue;
            }
            let records = img.at(records)?;
            let mut lights = Vec::new();
            for j in 0..n as usize {
                let rec = records + j * 0x24;
                let def = light_def(&img, img.at(img.u32(rec + 0x1C)?)?)?;
                lights.push(PlacedLight {
                    position: img.vec3(rec)?,
                    direction: img.vec3(rec + 0x10)?,
                    cell: img.u32(rec + 0x20)? as u16 as i16,
                    flags: img.byte(rec + 0x22)?,
                    def,
                });
            }
            let placement = match class {
                0 => Placement::FirstLight,
                2 | 16 => {
                    let [x, y, z] = euler_rows(img.vec3(inst + 0x20)?);
                    Placement::Fixed([x, y, z, img.vec3(inst + 0x14)?])
                }
                9 | 10 | 20 | 23 | 24 => Placement::Fixed([img.vec3(inst + 0x30)?, img.vec3(inst + 0x3C)?, img.vec3(inst + 0x48)?, img.vec3(inst + 0x54)?]),
                _ => bail!("lit prop in class {class} without a known matrix"),
            };
            let t = img.at(ty)?;
            props.push(LitProp {
                placement,
                centre: img.vec3(t + 0xA4)?,
                radius: img.f32(t + 0xA0)?,
                draw_distance: img.f32(t + 0x9C)?,
                enabled: img.byte(inst + 8)? & 0x80 != 0,
                lights,
            });
        }
    }
    Ok(props)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_type_name_and_lights() {
        let base = 0x0680_0000u32;
        let ptr = |off: usize| base + off as u32 - 0x80;
        let mut d = vec![0u8; 0x300];
        d[..4].copy_from_slice(&base.to_le_bytes());
        d[0x80..0x84].copy_from_slice(&ptr(0x90).to_le_bytes());
        d[0x98..0x9C].copy_from_slice(&ptr(0x180).to_le_bytes());
        d[0x180..0x186].copy_from_slice(b"flare\0");
        d[0x90 + 0x97] = 1;
        d[0x90 + 0xB0..0x90 + 0xB4].copy_from_slice(&ptr(0x200).to_le_bytes());
        let mut put = |off: usize, v: f32| d[0x200 + off..0x204 + off].copy_from_slice(&v.to_le_bytes());
        put(0x10, 50.0);
        put(0x14, 20.0);
        put(0x30, 1.0);
        put(0x34, 0.8);
        let t = PropType::parse(&d).unwrap();
        assert_eq!(t.name, "flare");
        assert_eq!(t.lights.len(), 1);
        let l = t.lights[0];
        assert_eq!((l.intensity, l.range, l.color.y), (50.0, 20.0, 0.8));
    }

    #[test]
    fn reads_library_lights() {
        let base = 0x0680_0000u32;
        let ptr = |off: usize| base + off as u32 - 0x80;
        let mut d = vec![0u8; 0x600];
        let w = |d: &mut Vec<u8>, off: usize, v: u32| d[off..off + 4].copy_from_slice(&v.to_le_bytes());
        w(&mut d, 0, base);
        // Class 2: one instance at 0x200 whose type (0x280) has one light; records at 0x400, definition at 0x480.
        w(&mut d, 0x80 + 0x10 + 8, 1);
        w(&mut d, 0x80 + 0x84 + 8, ptr(0x1F0));
        w(&mut d, 0x1F0, ptr(0x200));
        w(&mut d, 0x200 + 0x0C, ptr(0x280));
        d[0x280 + 0x97] = 1;
        w(&mut d, 0x200 + 0x2C, ptr(0x400));
        w(&mut d, 0x400, (-643.5f32).to_bits());
        w(&mut d, 0x404, 10.0f32.to_bits());
        w(&mut d, 0x41C, ptr(0x480));
        w(&mut d, 0x420, 0x0005_00E1);
        w(&mut d, 0x480 + 0x10, 2.0f32.to_bits());
        let l = library_lights(&d).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].position.x, l[0].position.y, l[0].cell, l[0].flags), (-643.5, 10.0, 225, 5));
        assert_eq!(l[0].def.intensity, 2.0);
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every library reads without error.
    #[test]
    fn reads_extracted_libraries() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        let mut total = 0;
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with("_props.pck") {
                let lights = library_lights(&crate::overlay::read(e.path()).unwrap()).unwrap_or_else(|err| panic!("{name}: {err:#}"));
                assert!(lights.iter().all(|l| l.def.range == 20.0), "{name}");
                total += lights.len();
            }
        }
        eprintln!("{total} placed lights");
    }
}

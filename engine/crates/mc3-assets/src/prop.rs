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
                lights.push(LightDef {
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
                });
            }
        }
        Ok(PropType { name, lights })
    }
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
}

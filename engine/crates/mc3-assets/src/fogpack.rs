//! Particle fog: `resources/city/<city>_<time>_<weather>_fog.pck` (FUN_001D3708, fixup FUN_001D41A0). See
//! docs/formats/weather.md ("Particle fog"). Memory image: word 0 = the load address of file offset 0x80.

use anyhow::{Context, Result, bail};
use glam::Vec3;

/// One fog particle (0x18 bytes): position and packed colour (r, g, b, a bytes in memory order).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogParticle {
    pub position: Vec3,
    pub rgba: [u8; 4],
}

/// A fog volume (a `pfog` tune object, vtable 0x623F88).
#[derive(Clone, Debug, PartialEq)]
pub struct FogVolume {
    pub alpha: f32,
    pub particle_size: f32,
    pub additive: bool,
    pub lit_fog: bool,
    pub tint: Vec3,
    pub emissive: f32,
    pub near: f32,
    pub far: f32,
    pub centre: Vec3,
    pub box_min: Vec3,
    pub box_max: Vec3,
    pub radii: [f32; 2],
    pub enabled: bool,
    /// Index into the pack's texture list (+0xA4).
    pub texture: u32,
    pub particles: Vec<FogParticle>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FogPack {
    /// Root +0x14: volumes farther than this are not drawn; particles fade over its last 50 m.
    pub max_distance: f32,
    pub texture_count: u16,
    pub volumes: Vec<FogVolume>,
}

impl FogPack {
    pub fn parse(data: &[u8]) -> Result<FogPack> {
        let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
        let u32_at = |o: usize| -> Result<u32> { Ok(u32::from_le_bytes(data.get(o..o + 4).context("read past the end")?.try_into().unwrap())) };
        let f32_at = |o: usize| -> Result<f32> { Ok(f32::from_bits(u32_at(o)?)) };
        let vec3 = |o: usize| -> Result<Vec3> { Ok(Vec3::new(f32_at(o)?, f32_at(o + 4)?, f32_at(o + 8)?)) };
        let byte = |o: usize| -> Result<u8> { data.get(o).copied().context("read past the end") };
        let at = |p: u32| -> Result<usize> {
            let off = p.checked_sub(base).context("pointer below the pack base")? as usize + 0x80;
            if off >= data.len() {
                bail!("pointer {p:#x} outside the pack");
            }
            Ok(off)
        };
        let root = 0x80;
        let texture_count = u16::from_le_bytes([byte(root + 4)?, byte(root + 5)?]);
        let count = u32_at(root + 0x10)? as i32;
        let max_distance = f32_at(root + 0x14)?;
        let mut volumes = Vec::new();
        if count > 0 {
            let array = at(u32_at(root + 8)?)?;
            for i in 0..count as usize {
                let v = at(u32_at(array + 4 * i)?)?;
                let n = u32_at(v + 0xAC)? as i32;
                let mut particles = Vec::with_capacity(n.max(0) as usize);
                if n > 0 {
                    let p = at(u32_at(v + 0xB4)?)?;
                    for k in 0..n as usize {
                        let o = p + k * 0x18;
                        particles.push(FogParticle { position: vec3(o)?, rgba: u32_at(o + 0x0C)?.to_le_bytes() });
                    }
                }
                volumes.push(FogVolume {
                    alpha: f32_at(v + 0x0C)?,
                    particle_size: f32_at(v + 0x14)?,
                    additive: byte(v + 0x20)? != 0,
                    lit_fog: byte(v + 0x22)? != 0,
                    tint: vec3(v + 0x24)?,
                    emissive: f32_at(v + 0x30)?,
                    near: f32_at(v + 0x34)?,
                    far: f32_at(v + 0x38)?,
                    centre: vec3(v + 0x64)?,
                    box_min: vec3(v + 0x70)?,
                    box_max: vec3(v + 0x80)?,
                    radii: [f32_at(v + 0x90)?, f32_at(v + 0x98)?],
                    enabled: byte(v + 0xA0)? != 0,
                    texture: u32_at(v + 0xA4)?,
                    particles,
                });
            }
        }
        Ok(FogPack { max_distance, texture_count, volumes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_volumes_and_particles() {
        let base = 0x0680_0000u32;
        let ptr = |off: usize| base + off as u32 - 0x80;
        let mut d = vec![0u8; 0x400];
        let w = |d: &mut Vec<u8>, o: usize, v: u32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        w(&mut d, 0, base);
        d[0x84] = 1;
        w(&mut d, 0x88, ptr(0x100));
        w(&mut d, 0x90, 1);
        w(&mut d, 0x94, 500.0f32.to_bits());
        w(&mut d, 0x100, ptr(0x120));
        let v = 0x120;
        w(&mut d, v + 0x0C, 0.25f32.to_bits());
        w(&mut d, v + 0x14, 22.0f32.to_bits());
        w(&mut d, v + 0x34, 15.0f32.to_bits());
        w(&mut d, v + 0x38, 75.0f32.to_bits());
        d[v + 0xA0] = 1;
        w(&mut d, v + 0xAC, 1);
        w(&mut d, v + 0xB4, ptr(0x300));
        w(&mut d, 0x300, 10.0f32.to_bits());
        w(&mut d, 0x30C, 0x80C1_B5B3);
        let p = FogPack::parse(&d).unwrap();
        assert_eq!((p.max_distance, p.texture_count, p.volumes.len()), (500.0, 1, 1));
        let v = &p.volumes[0];
        assert_eq!((v.alpha, v.particle_size, v.near, v.far, v.enabled), (0.25, 22.0, 15.0, 75.0, true));
        assert_eq!(v.particles[0].position.x, 10.0);
        assert_eq!(v.particles[0].rgba, [0xB3, 0xB5, 0xC1, 0x80]);
    }

    #[test]
    fn reads_extracted_packs() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/city");
        let Ok(entries) = crate::fs::read_dir(&dir) else { return };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with("_fog.pck") {
                let p = FogPack::parse(&crate::overlay::read(e.path()).unwrap()).unwrap_or_else(|err| panic!("{name}: {err:#}"));
                assert!(p.volumes.iter().all(|v| v.particles.len() <= 1024), "{name}");
            }
        }
    }
}

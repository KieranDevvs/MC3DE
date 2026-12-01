//! `ANI1` channel animations (cutscene `cscamera.anim` and actor `.anim`), read by FUN_00457A38 → FUN_004574B8:
//! - header: `"ANI1"`, u32 flags (bit 0 loop, bit 7 = six extra values per frame, sign bit = a vec3 after each
//!   frame), u32 frame count (object +4), u32 values per frame (+6), then three floats (+0x0C, +0x10, +0x14);
//! - per frame (FUN_00458840): `values` floats (+6 more with flag 0x80), then a vec3 when the sign bit is set.
//! The cutscene cameras carry 10 values per frame (e.g. position, rotation, 35 = the field of view, then two unused
//! 0xCDCDCDCD fill words); what each value drives is the cutscene player's (F-51, not traced).

use anyhow::{Result, bail};

#[derive(Clone, Debug, PartialEq)]
pub struct Anim {
    pub flags: u32,
    pub header: [f32; 3],
    /// Per frame: the values, then the optional vec3 (sign-bit flag) appended.
    pub frames: Vec<Vec<f32>>,
    pub values_per_frame: usize,
}

impl Anim {
    pub fn looping(&self) -> bool {
        self.flags & 1 != 0
    }
}

pub fn parse(data: &[u8]) -> Result<Anim> {
    if data.len() < 0x1C || &data[0..4] != b"ANI1" {
        bail!("not an ANI1 animation");
    }
    let u32_at = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    let f32_at = |o: usize| f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    let flags = u32_at(4);
    let count = u32_at(8) as usize & 0xFFFF;
    let values = u32_at(12) as usize & 0xFFFF;
    let per = values + if flags & 0x80 != 0 { 6 } else { 0 };
    let extra = if (flags as i32) < 0 { 3 } else { 0 };
    let header = [f32_at(16), f32_at(20), f32_at(24)];
    let need = 0x1C + count * (per + extra) * 4;
    if data.len() < need {
        bail!("ANI1: {} bytes, {need} needed for {count} frames of {} floats", data.len(), per + extra);
    }
    let frames = (0..count)
        .map(|f| {
            let base = 0x1C + f * (per + extra) * 4;
            (0..per + extra).map(|k| f32_at(base + 4 * k)).collect()
        })
        .collect();
    Ok(Anim { flags, header, frames, values_per_frame: per })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_header_and_frames() {
        let mut d = b"ANI1".to_vec();
        for v in [1u32, 2, 2] {
            d.extend(v.to_le_bytes());
        }
        for v in [0.5f32, 1.0, 2.0, 10.0, 11.0, 20.0, 21.0] {
            d.extend(v.to_le_bytes());
        }
        let a = parse(&d).unwrap();
        assert!(a.looping());
        assert_eq!(a.frames, vec![vec![10.0, 11.0], vec![20.0, 21.0]]);
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every cutscene `.anim` that starts with
    /// `ANI1` and has exactly the bytes its header describes.
    #[test]
    fn every_cutscene_anim_parses() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/cutscene");
        if !root.exists() {
            return;
        }
        fn walk(dir: &std::path::Path, n: &mut usize) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, n);
                } else if p.extension().is_some_and(|x| x == "anim") {
                    let data = std::fs::read(&p).unwrap();
                    let a = parse(&data).unwrap_or_else(|e| panic!("{}: {e:#}", p.display()));
                    let extra = if (a.flags as i32) < 0 { 3 } else { 0 };
                    assert_eq!(data.len(), 0x1C + a.frames.len() * (a.values_per_frame + extra) * 4, "{}", p.display());
                    *n += 1;
                }
            }
        }
        let mut n = 0;
        walk(&root, &mut n);
        assert!(n >= 465, "{n} .anim files");
    }
}

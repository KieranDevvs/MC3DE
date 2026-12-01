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

/// A cast-wide `ianD` animation (`cast.ian`, FUN_003138A8 → FUN_00313AA8): one frame holds every actor's values in
/// order (`counts` per actor, e.g. the camera's 10 then an actor's 105).
#[derive(Clone, Debug, PartialEq)]
pub struct CastAnim {
    pub counts: Vec<usize>,
    pub frames: Vec<Vec<f32>>,
}

/// Parses `ianD`: `"ianD"`, u32 actors, u32 frames, u32 values per frame, u32 fixed-point shift, u32 values per
/// actor, a u32 file offset per frame, then the frames. Each frame is a 2-bit code per value (four per byte, low bits
/// first), then per value: 3 = a new i32, 2 = an i16 delta, 1 = an i8 delta, 0 = unchanged (deltas are scaled by the
/// play direction, +1 forward); the value is the integer / 2^shift.
pub fn parse_ian(data: &[u8]) -> Result<CastAnim> {
    if data.len() < 20 || &data[0..4] != b"ianD" {
        bail!("not an ianD animation");
    }
    let rd = |o: usize| -> Result<u32> { Ok(u32::from_le_bytes(data.get(o..o + 4).ok_or_else(|| anyhow::anyhow!("ianD truncated"))?.try_into().unwrap())) };
    let actors = rd(4)? as usize;
    let frames = rd(8)? as usize;
    let total = rd(12)? as usize;
    let shift = rd(16)?;
    let counts = (0..actors).map(|k| rd(20 + 4 * k).map(|v| v as usize)).collect::<Result<Vec<_>>>()?;
    if counts.iter().sum::<usize>() != total {
        bail!("ianD: actor counts {counts:?} do not add up to {total}");
    }
    let mut pos = 20 + 4 * actors + 4 * frames;
    let scale = 1.0 / (1u64 << shift) as f32;
    let mut ints = vec![0i32; total];
    let mut out = Vec::with_capacity(frames);
    let byte = |p: usize| -> Result<u8> { data.get(p).copied().ok_or_else(|| anyhow::anyhow!("ianD truncated")) };
    for f in 0..frames {
        if rd(20 + 4 * actors + 4 * f)? as usize != pos {
            bail!("ianD: frame {f} offset mismatch");
        }
        let mut codes = Vec::with_capacity(total + 3);
        for _ in 0..total.div_ceil(4) {
            let b = byte(pos)?;
            pos += 1;
            codes.extend([b & 3, (b >> 2) & 3, (b >> 4) & 3, b >> 6]);
        }
        for (i, v) in ints.iter_mut().enumerate() {
            match codes[i] {
                3 => {
                    *v = rd(pos)? as i32;
                    pos += 4;
                }
                2 => {
                    *v += i16::from_le_bytes([byte(pos)?, byte(pos + 1)?]) as i32;
                    pos += 2;
                }
                1 => {
                    *v += byte(pos)? as i8 as i32;
                    pos += 1;
                }
                _ => {}
            }
        }
        out.push(ints.iter().map(|&v| v as f32 * scale).collect());
    }
    if pos != data.len() {
        bail!("ianD: {} bytes left after {frames} frames", data.len() - pos);
    }
    Ok(CastAnim { counts, frames: out })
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

    /// The shipped `cast.ian` files decode to their exact length (data present only).
    #[test]
    fn cast_ian_decodes() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/cutscene/racestart_13l_puffy_2c_1/cast.ian");
        let Ok(data) = std::fs::read(&p) else { return };
        let a = parse_ian(&data).unwrap();
        assert_eq!(a.counts, vec![10, 105]);
        assert_eq!(a.frames.len(), 465);
        assert_eq!(a.frames[0][6], 35.0);
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every cutscene `.anim` (all 465) is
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

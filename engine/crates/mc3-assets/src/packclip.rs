//! Compiled animation clips embedded in a `.pck` (class tag 0x7AE048): the bike rider's clips in
//! `vp_<bike>/<bike>_g.pck` and the vehicle's clip table (tag 0x7A1CD8 at pack root +0x4C) the rider reads as
//! (rider +0xA0) (F-19, anim.md "Compiled clips in packs"; the C# `PackClip`).
//!
//! Pointers are stored addresses: file offset = stored − word 0 + 0x80.
//! ```text
//! clip: +0x00 tag, +0x04 u16 frames, +0x06 u16 channels, +0x08 u16 flags (bit 12: curve clip, none in the packs),
//!       +0x18 → sampled data, +0x24 → name
//! data: +0x00 u16 channels, +0x02 u8 tracks, +0x04 → u8 map[channels] (0xFF constant), +0x08 → f32 base[],
//!       +0x0C → f32 scale[], +0x10 → u16 data[frames][tracks]
//! value[c] = base[c] + (map[c] == 0xFF ? 0 : scale[c] · data[frame · tracks + map[c]])   (FUN_004591D0)
//! ```

use anyhow::{bail, Context, Result};

pub const TAG: u32 = 0x7AE048;
pub const TABLE_TAG: u32 = 0x7A1CD8;
/// FUN_002E5B90 / FUN_002E5BA8: the table holds 17 request clips (+4 + 4·r) then 41 state clips (+0x48 + 4·s).
pub const REQUESTS: usize = 17;
pub const STATES: usize = 41;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub name: String,
    /// File offset of the clip object.
    pub offset: usize,
    pub frames: usize,
    pub channels: usize,
    pub tracks: usize,
    pub map: Vec<u8>,
    pub base: Vec<f32>,
    pub scale: Vec<f32>,
    pub data: Vec<u16>,
}

fn u16_at(d: &[u8], o: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(d.get(o..o + 2).context("short pack")?.try_into()?))
}

fn u32_at(d: &[u8], o: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(d.get(o..o + 4).context("short pack")?.try_into()?))
}

fn f32_at(d: &[u8], o: usize) -> Result<f32> {
    Ok(f32::from_bits(u32_at(d, o)?))
}

/// The file offset a stored pointer at `o` names, when it lies in the file.
fn points(d: &[u8], o: usize) -> Option<usize> {
    let p = u32_at(d, o).ok()? as i64;
    let at = p - u32_at(d, 0).ok()? as i64 + 0x80;
    (0x80..d.len() as i64).contains(&at).then_some(at as usize)
}

impl Clip {
    /// The clip object at file offset `o`.
    pub fn read(d: &[u8], o: usize) -> Result<Clip> {
        let frames = u16_at(d, o + 4)? as usize;
        let channels = u16_at(d, o + 6)? as usize;
        if u16_at(d, o + 8)? >> 12 & 1 != 0 {
            bail!("curve clip at {o:#x}");
        }
        let name_at = points(d, o + 0x24).context("clip name")?;
        let end = d[name_at..].iter().position(|&b| b == 0).context("clip name end")?;
        let name = String::from_utf8_lossy(&d[name_at..name_at + end]).into_owned();
        let s = points(d, o + 0x18).context("clip data")?;
        if u16_at(d, s)? as usize != channels {
            bail!("clip {name}: channel counts differ");
        }
        let tracks = d[s + 2] as usize;
        let (map, base, scale) = (points(d, s + 4).context("map")?, points(d, s + 8).context("base")?, points(d, s + 12).context("scale")?);
        // A clip whose every channel is constant has no tracks and no data.
        let data = if frames * tracks == 0 { 0 } else { points(d, s + 16).context("data")? };
        let map: Vec<u8> = d.get(map..map + channels).context("map")?.to_vec();
        if let Some(m) = map.iter().find(|&&m| m != 0xFF && m as usize >= tracks) {
            bail!("clip {name}: track {m} ≥ {tracks}");
        }
        let base = (0..channels).map(|c| f32_at(d, base + 4 * c)).collect::<Result<Vec<_>>>()?;
        let scale = (0..channels).map(|c| f32_at(d, scale + 4 * c)).collect::<Result<Vec<_>>>()?;
        let data = (0..frames * tracks).map(|i| u16_at(d, data + 2 * i)).collect::<Result<Vec<_>>>()?;
        Ok(Clip { name, offset: o, frames, channels, tracks, map, base, scale, data })
    }

    /// FUN_00457BE0 → FUN_004591D0: writes one frame's values over this clip's own channels only, so a longer buffer
    /// keeps its values past them (eldiablo_r's 102-channel impact_legflail leaves toe_r as it was).
    pub fn sample_into(&self, frame: usize, out: &mut [f32]) {
        let f = frame.min(self.frames.saturating_sub(1));
        for c in 0..self.channels.min(out.len()) {
            let m = self.map[c];
            out[c] = if m == 0xFF { self.base[c] } else { self.base[c] + self.scale[c] * self.data[f * self.tracks + m as usize] as f32 };
        }
    }
}

/// Every sampled clip in a pack, in stored order (a tag match whose data and name pointers lie in the file).
pub fn read_all(d: &[u8]) -> Result<Vec<Clip>> {
    let mut out = Vec::new();
    let mut o = 0x80;
    while o + 0x30 <= d.len() {
        if u32_at(d, o)? == TAG && points(d, o + 0x18).is_some() && points(d, o + 0x24).is_some() {
            out.push(Clip::read(d, o)?);
        }
        o += 4;
    }
    Ok(out)
}

/// The vehicle's clip table (pack root +0x4C → tag 0x7A1CD8, 58 pointers): each entry an index into `clips`
/// ([`read_all`]'s order), None where the slot is empty. Empty when the pack has no table (every car but the bikes).
pub fn read_table(d: &[u8], clips: &[Clip]) -> Vec<Option<usize>> {
    let Some(t) = points(d, 0x80 + 0x4C) else { return Vec::new() };
    if u32_at(d, t).ok() != Some(TABLE_TAG) {
        return Vec::new();
    }
    (0..REQUESTS + STATES)
        .map(|i| {
            let at = points(d, t + 4 + 4 * i)?;
            clips.iter().position(|c| c.offset == at)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ducati_pack_holds_the_rider_clips_and_table() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/vehicle/vp_ducati_999r_04/vp_ducati_999r_04_g.pck");
        let Ok(d) = std::fs::read(&path) else { return };
        let clips = read_all(&d).unwrap();
        assert_eq!(clips.len(), 42);
        assert_eq!(clips[0].name, "vp_ducati_999r_04_steer_stop");
        assert_eq!((clips[0].frames, clips[0].channels), (5, 105));
        let t = read_table(&d, &clips);
        assert_eq!(t.len(), 58);
        // Requests 0..16 are clips 0..16; state 1 idle_sit, 6 reset, 7..9 empty.
        assert!((0..17).all(|r| t[r] == Some(r)));
        assert!(clips[t[REQUESTS + 1].unwrap()].name.ends_with("idle_sit"));
        assert!(clips[t[REQUESTS + 6].unwrap()].name.ends_with("reset"));
        assert!(t[REQUESTS + 7..REQUESTS + 10].iter().all(|e| e.is_none()));
        let mut v = vec![0.0; 105];
        clips[0].sample_into(0, &mut v);
        assert!(v.iter().all(|x| x.is_finite() && x.abs() < 8.5));
    }
}

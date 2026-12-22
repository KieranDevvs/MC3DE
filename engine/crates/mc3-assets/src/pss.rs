//! The disc's movies as they are (`VIDEO/*.PSS`, docs/formats/movies.md): an MPEG-2 program stream with the video on stream
//! 0xE0 and IMA ADPCM sound on private stream 1. The browser build (PC-09, PC-only) plays them from here; the desktop has
//! `mc3de movies` convert them (`src/MC3DE.Formats/Imaging/Pss.cs`, which this follows).

use anyhow::{Result, ensure};

/// The sound's rate, in stereo (FUN_003A15D8).
pub const RATE: u32 = 48000;

/// The video's elementary stream and the sound's bytes.
pub fn demux(d: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let (mut video, mut sound) = (Vec::with_capacity(d.len()), Vec::new());
    let mut o = 0;
    while o + 14 <= d.len() {
        ensure!(d[o..o + 3] == [0, 0, 1], "bad start code at {o:#x}");
        match d[o + 3] {
            0xB9 => break,
            0xBA => {
                o += 14 + (d[o + 13] & 7) as usize;
                continue;
            }
            _ => {}
        }
        let end = o + 6 + u16::from_be_bytes([d[o + 4], d[o + 5]]) as usize;
        if let id @ (0xE0 | 0xBD) = d[o + 3] {
            let Some(p) = d.get(o + 9 + d[o + 8] as usize..end) else { break };
            if id == 0xE0 {
                video.extend_from_slice(p);
            } else {
                // FUN_003A29C0: 4 bytes before each packet's sound, and the SShd and SSbd headers in the first.
                let first = sound.is_empty();
                if first {
                    ensure!(p.len() >= 44 && &p[4..8] == b"SShd", "no SShd");
                    let rate = u32::from_le_bytes(p[16..20].try_into()?);
                    ensure!(rate == 12000, "sound rate {rate}: only 12000, the ADPCM form, is known");
                }
                sound.extend_from_slice(p.get(if first { 44 } else { 4 }..).unwrap_or(&[]));
            }
        }
        o = end;
    }
    Ok((video, sound))
}

#[rustfmt::skip]
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130,
    143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282,
    1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// FUN_003A15D8 and FUN_003A2350: 0x100-byte blocks of 0x40 left, 0x40 right, twice, as interleaved stereo samples.
pub fn pcm(sound: &[u8]) -> Vec<i16> {
    let mut state = [(0i32, 0i32); 2];
    let mut out = vec![0; sound.len() / 0x100 * 512];
    for (block, out) in sound.chunks_exact(0x100).zip(out.chunks_exact_mut(512)) {
        for (part, bytes) in block.chunks_exact(0x40).enumerate() {
            let (sample, index) = &mut state[part & 1];
            for i in 0..128 {
                let code = if i & 1 == 0 { bytes[i / 2] >> 4 } else { bytes[i / 2] & 15 };
                let step = STEPS[*index as usize];
                let size = (step >> 3) + [4, 2, 1].iter().zip([step, step >> 1, step >> 2]).map(|(bit, s)| if code & bit != 0 { s } else { 0 }).sum::<i32>();
                *index = (*index + [-1, -1, -1, -1, 2, 4, 6, 8][(code & 7) as usize]).clamp(0, 88);
                *sample = (*sample + if code & 8 != 0 { -size } else { size }).clamp(-0x8000, 0x7FFF);
                out[(part / 2 * 128 + i) * 2 + (part & 1)] = *sample as i16;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(id: u8, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![0, 0, 1, id];
        p.extend(((payload.len() + 3) as u16).to_be_bytes());
        p.extend([0x80, 0, 0]);
        p.extend(payload);
        p
    }

    #[test]
    fn video_and_sound_come_apart() {
        let mut head = vec![0xFF, 0xA0, 0, 0];
        head.extend(b"SShd");
        for v in [0x18u32, 1, 12000, 2, 0x200, !0, !0] {
            head.extend(v.to_le_bytes());
        }
        head.extend(b"SSbd\0\x01\0\0");
        head.extend([0x70; 0x80]);
        let mut d = vec![0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 1, 0x89, 0xC3, 0xF8];
        d.extend(packet(0xE0, &[1, 2, 3, 4, 5]));
        d.extend(packet(0xBD, &head));
        d.extend(packet(0xE0, &[6, 7]));
        d.extend(packet(0xBD, &[&[0xFF, 0xA0, 0, 0][..], &[0x70; 0x80]].concat()));
        d.extend([0, 0, 1, 0xB9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let (video, sound) = demux(&d).unwrap();
        assert_eq!(video, [1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(sound, [0x70; 0x100]);
        // Code 7 from step 7: 0 + 7 + 3 + 1, then code 0 from step 16 (index 8): 16 >> 3.
        let pcm = pcm(&sound);
        assert_eq!((pcm.len(), &pcm[..4]), (512, &[11, 11, 13, 13][..]));
    }

    #[test]
    fn other_sound_is_refused() {
        assert!(demux(&packet(0xBD, &[0; 60])).is_err());
        assert!(demux(&[1; 20]).is_err());
    }
}

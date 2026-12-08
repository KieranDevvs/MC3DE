//! The race editor's user races: the memory card's `file01` (savegame.md, race.md "User races").
#![allow(dead_code, reason = "the race editor (X-22) and the card writer (X-21) are not ported yet")]

use anyhow::{bail, Result};

/// The records saved (15 per city page).
pub const COUNT: usize = 75;
/// One record's size.
pub const RECORD: usize = 0xDC;
/// The checkpoints a record holds (the 0xC0-byte body at +0x1A).
pub const CHECKPOINTS: usize = 32;
/// The file: a 6-byte header (u16 version 5, u16 record size, u16 1) and the records.
pub const FILE_SIZE: usize = 6 + COUNT * RECORD;

/// One packed checkpoint (6 bytes; the sixth is unused).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Checkpoint {
    /// The road edge (DAT_0061B170 +0x3C + 0x14 · edge).
    pub edge: u16,
    /// The position along the edge, / 255.
    pub pos: u8,
    /// The half-width a (the marker radius is a + a/3, or a + 5 from 15).
    pub width: u8,
    /// The marker height c.
    pub height: u8,
}

/// One user race (0xDC bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserRace {
    /// +0x00, at most 17 characters.
    pub name: String,
    /// +0x12: 0 SD, 1 ATL, 2 DET, 3 TOK.
    pub city: u8,
    /// +0x13: time of day 0..2.
    pub time: u8,
    /// +0x14: weather 0..2.
    pub weather: u8,
    /// +0x15: 7, 4 or 0x14.
    pub race_type: u8,
    /// +0x16: traffic 0..3.
    pub traffic: u8,
    /// +0x17: pedestrians.
    pub peds: u8,
    /// +0x18 (count) and +0x1A.
    pub checkpoints: Vec<Checkpoint>,
    /// +0xDA.
    pub laps: u8,
}

impl UserRace {
    /// FUN_00315D00's record: time 1, weather 0, type 7, traffic 2, pedestrians 3, no checkpoints, one lap.
    pub fn blank(name: String, city: u8) -> Self {
        UserRace { name, city, time: 1, weather: 0, race_type: 7, traffic: 2, peds: 3, checkpoints: Vec::new(), laps: 1 }
    }

    pub fn to_bytes(&self) -> [u8; RECORD] {
        let mut b = [0u8; RECORD];
        let n = self.name.as_bytes();
        let n = &n[..n.len().min(17)];
        b[..n.len()].copy_from_slice(n);
        b[0x12] = self.city;
        b[0x13] = self.time;
        b[0x14] = self.weather;
        b[0x15] = self.race_type;
        b[0x16] = self.traffic;
        b[0x17] = self.peds;
        b[0x18] = self.checkpoints.len().min(CHECKPOINTS) as u8;
        for (i, c) in self.checkpoints.iter().take(CHECKPOINTS).enumerate() {
            let o = 0x1A + 6 * i;
            b[o..o + 2].copy_from_slice(&c.edge.to_le_bytes());
            b[o + 2] = c.pos;
            b[o + 3] = c.width;
            b[o + 4] = c.height;
        }
        b[0xDA] = self.laps;
        b
    }

    pub fn from_bytes(b: &[u8]) -> Self {
        let end = b[..0x12].iter().position(|&c| c == 0).unwrap_or(0x12);
        let count = (b[0x18] as usize).min(CHECKPOINTS);
        let checkpoints = (0..count)
            .map(|i| {
                let o = 0x1A + 6 * i;
                Checkpoint { edge: u16::from_le_bytes([b[o], b[o + 1]]), pos: b[o + 2], width: b[o + 3], height: b[o + 4] }
            })
            .collect();
        UserRace {
            name: String::from_utf8_lossy(&b[..end]).into_owned(),
            city: b[0x12],
            time: b[0x13],
            weather: b[0x14],
            race_type: b[0x15],
            traffic: b[0x16],
            peds: b[0x17],
            checkpoints,
            laps: b[0xDA],
        }
    }
}

/// The 75 saved races.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserRaces(pub Vec<UserRace>);

impl Default for UserRaces {
    /// FUN_00315D00: records 0..59 `<city> <n>` by group of 15 (n = 0..14), records 60..74 `N <n>` (n = 1..15) in
    /// city 0.
    fn default() -> Self {
        const CITIES: [&str; 4] = ["SD ", "ATL ", "DET ", "TOK "];
        let mut v = Vec::with_capacity(COUNT);
        for i in 0..60 {
            v.push(UserRace::blank(format!("{}{}", CITIES[i / 15], i % 15), (i / 15) as u8));
        }
        for n in 1..=15 {
            v.push(UserRace::blank(format!("N {n}"), 0));
        }
        UserRaces(v)
    }
}

impl UserRaces {
    pub fn to_file(&self) -> Vec<u8> {
        let mut f = Vec::with_capacity(FILE_SIZE);
        for w in [5u16, RECORD as u16, 1] {
            f.extend_from_slice(&w.to_le_bytes());
        }
        for r in &self.0 {
            f.extend_from_slice(&r.to_bytes());
        }
        f
    }

    pub fn from_file(f: &[u8]) -> Result<Self> {
        if f.len() < FILE_SIZE {
            bail!("file01 is {} bytes, expected {FILE_SIZE}", f.len());
        }
        let w = |i: usize| u16::from_le_bytes([f[2 * i], f[2 * i + 1]]);
        if w(0) != 5 || w(1) != RECORD as u16 {
            bail!("file01 header {} / {:#x}, expected 5 / 0xDC", w(0), w(1));
        }
        Ok(UserRaces((0..COUNT).map(|i| UserRace::from_bytes(&f[6 + i * RECORD..6 + (i + 1) * RECORD])).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_round_trip() {
        let mut u = UserRaces::default();
        assert_eq!(u.0.len(), COUNT);
        assert_eq!(u.0[0].name, "SD 0");
        assert_eq!(u.0[59].name, "TOK 14");
        assert_eq!(u.0[59].city, 3);
        assert_eq!(u.0[74].name, "N 15");
        u.0[3].checkpoints = vec![Checkpoint { edge: 513, pos: 128, width: 25, height: 150 }; 2];
        u.0[3].laps = 10;
        let f = u.to_file();
        assert_eq!(f.len(), 16_506);
        assert_eq!(&f[..6], &[5, 0, 0xDC, 0, 1, 0]);
        let r = 6 + 3 * RECORD;
        assert_eq!(f[r + 0x18], 2);
        assert_eq!(&f[r + 0x1A..r + 0x1F], &[1, 2, 128, 25, 150]);
        assert_eq!(f[r + 0xDA], 10);
        assert_eq!(UserRaces::from_file(&f).unwrap(), u);
    }
}

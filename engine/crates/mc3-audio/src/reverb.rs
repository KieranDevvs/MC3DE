//! The global reverb: SPU2 core 1's effect unit as the game's IOP modules drive it (audio.md "Global reverb").
//!
//! AUDVAG is loaded with `R` (FUN_0056A440's fifth argument, 1 from FUN_002064F8), so its init (0xF48) disables core
//! 0's effect (SCREAM export 17, type 0) and routes core 0's whole output into core 1's effect input (export 86: core
//! 1 MMIX |= 3); every depth and type command lands on core 1. A type command (EE 0x100F → 0xC28, applied by 0xCC0)
//! sets the core's effect attributes through libsd (`sceSdSetEffectAttr`, LIBSD.IRX 0xC2C: [`PRESETS`], the work
//! area [`AREA`] below the end address 0x1FFFFF, EVOL = the stored depth), clears the work area and enables the
//! effect; a depth command (0x100E → 0xE3C → SCREAM export 18, 0xA49C) writes EVOL. The effect itself is the sound
//! chip's (the PS1 SPU's reverb, kept by the SPU2, as PCSX2's `V_Core::DoReverb` runs it): the left and right
//! halves on alternate 48 kHz samples, the work-area position advancing after each right half.

/// libsd's effect presets (LIBSD.IRX 0x4A90 + mode · 0x44: a u32 mask, 0, then these 32 registers). Order (psx-spx
/// "SPU Reverb Registers"): dAPF1, dAPF2, vIIR, vCOMB1..4, vWALL, vAPF1, vAPF2, mLSAME, mRSAME, mLCOMB1, mRCOMB1,
/// mLCOMB2, mRCOMB2, dLSAME, dRSAME, mLDIFF, mRDIFF, mLCOMB3, mRCOMB3, mLCOMB4, mRCOMB4, dLDIFF, dRDIFF, mLAPF1,
/// mRAPF1, mLAPF2, mRAPF2, vLIN, vRIN. Modes: 0 off, 1 room, 2 studio A, 3 studio B, 4 studio C, 5 hall, 6 space,
/// 7 echo, 8 delay, 9 pipe.
pub const PRESETS: [[u16; 32]; 10] = [
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [
        0x007D, 0x005B, 0x6D80, 0x54B8, 0xBED0, 0x0000, 0x0000, 0xBA80, 0x5800, 0x5300, 0x04D6, 0x0333, 0x03F0, 0x0227, 0x0374, 0x01EF, 0x0336,
        0x01B7, 0x0335, 0x01B6, 0x0334, 0x01B5, 0x0334, 0x01B5, 0x0334, 0x01B5, 0x01B4, 0x0136, 0x00B8, 0x005C, 0x8000, 0x8000,
    ],
    [
        0x0033, 0x0025, 0x70F0, 0x4FA8, 0xBCE0, 0x4410, 0xC0F0, 0x9C00, 0x5280, 0x4EC0, 0x03E4, 0x031B, 0x03A4, 0x02AF, 0x0372, 0x0266, 0x031C,
        0x025D, 0x025C, 0x018E, 0x022F, 0x0135, 0x01D2, 0x00B7, 0x018F, 0x00B5, 0x00B4, 0x0080, 0x004C, 0x0026, 0x8000, 0x8000,
    ],
    [
        0x00B1, 0x007F, 0x70F0, 0x4FA8, 0xBCE0, 0x4510, 0xBEF0, 0xB4C0, 0x5280, 0x4EC0, 0x0904, 0x076B, 0x0824, 0x065F, 0x07A2, 0x0616, 0x076C,
        0x05ED, 0x05EC, 0x042E, 0x050F, 0x0305, 0x0462, 0x02B7, 0x042F, 0x0265, 0x0264, 0x01B2, 0x0100, 0x0080, 0x8000, 0x8000,
    ],
    [
        0x00E3, 0x00A9, 0x6F60, 0x4FA8, 0xBCE0, 0x4510, 0xBEF0, 0xA680, 0x5680, 0x52C0, 0x0DFB, 0x0B58, 0x0D09, 0x0A3C, 0x0BD9, 0x0973, 0x0B59,
        0x08DA, 0x08D9, 0x05E9, 0x07EC, 0x04B0, 0x06EF, 0x03D2, 0x05EA, 0x031D, 0x031C, 0x0238, 0x0154, 0x00AA, 0x8000, 0x8000,
    ],
    [
        0x01A5, 0x0139, 0x6000, 0x5000, 0x4C00, 0xB800, 0xBC00, 0xC000, 0x6000, 0x5C00, 0x15BA, 0x11BB, 0x14C2, 0x10BD, 0x11BC, 0x0DC1, 0x11C0,
        0x0DC3, 0x0DC0, 0x09C1, 0x0BC4, 0x07C1, 0x0A00, 0x06CD, 0x09C2, 0x05C1, 0x05C0, 0x041A, 0x0274, 0x013A, 0x8000, 0x8000,
    ],
    [
        0x033D, 0x0231, 0x7E00, 0x5000, 0xB400, 0xB000, 0x4C00, 0xB000, 0x6000, 0x5400, 0x1ED6, 0x1A31, 0x1D14, 0x183B, 0x1BC2, 0x16B2, 0x1A32,
        0x15EF, 0x15EE, 0x1055, 0x1334, 0x0F2D, 0x11F6, 0x0C5D, 0x1056, 0x0AE1, 0x0AE0, 0x07A2, 0x0464, 0x0232, 0x8000, 0x8000,
    ],
    [
        0x0003, 0x0003, 0x7FFF, 0x7FFF, 0x0000, 0x0000, 0x0000, 0x8100, 0x0000, 0x0000, 0x1FFD, 0x0FFD, 0x1009, 0x0009, 0x0000, 0x0000, 0x1009,
        0x0009, 0x1FFF, 0x1FFF, 0x1FFE, 0x1FFE, 0x1FFE, 0x1FFE, 0x1FFE, 0x1FFE, 0x1008, 0x1004, 0x0008, 0x0004, 0x8000, 0x8000,
    ],
    [
        0x0003, 0x0003, 0x7FFF, 0x7FFF, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x1FFD, 0x0FFD, 0x1009, 0x0009, 0x0000, 0x0000, 0x1009,
        0x0009, 0x1FFF, 0x1FFF, 0x1FFE, 0x1FFE, 0x1FFE, 0x1FFE, 0x1FFE, 0x1FFE, 0x1008, 0x1004, 0x0008, 0x0004, 0x8000, 0x8000,
    ],
    [
        0x0017, 0x0013, 0x70F0, 0x4FA8, 0xBCE0, 0x4510, 0xBEF0, 0x8500, 0x5F80, 0x54C0, 0x0371, 0x02AF, 0x02E5, 0x01DF, 0x02B0, 0x01D7, 0x0358,
        0x026A, 0x01D6, 0x011E, 0x012D, 0x00B1, 0x011F, 0x0059, 0x01A0, 0x00E3, 0x0058, 0x0040, 0x0028, 0x0014, 0x8000, 0x8000,
    ],
];

/// The work area per mode in 8-byte units (LIBSD.IRX 0x4A68): ESA = EEA − (size · 8 − 1) (0xD08..0xD24).
pub const AREA: [u32; 10] = [0x2, 0x4D8, 0x3E8, 0x908, 0xDFC, 0x15BC, 0x1ED8, 0x3008, 0x3008, 0x780];

const APF1: usize = 0;
const APF2: usize = 1;
const IIR: usize = 2;
const COMB: usize = 3;
const WALL: usize = 7;
const VAPF1: usize = 8;
const VAPF2: usize = 9;
const LSAME: usize = 10;
const LCOMB1: usize = 12;
const LCOMB2: usize = 14;
const DLSAME: usize = 16;
const LDIFF: usize = 18;
const LCOMB3: usize = 20;
const LCOMB4: usize = 22;
const DLDIFF: usize = 24;
const LAPF1: usize = 26;
const LAPF2: usize = 28;
const LIN: usize = 30;

/// The SPU2's 39-tap half-band filter in front of and behind the half-rate effect (the hardware's table, psx-spx
/// "Reverb Buffer Resampling"; the order of the windows as PCSX2 runs it, the agreed reference).
const FIR: [i32; 39] = [
    -1, 0, 2, 0, -10, 0, 35, 0, -103, 0, 266, 0, -616, 0, 1332, 0, -2960, 0, 10246, 16384, 10246, 0, -2960, 0, 1332, 0, -616, 0, 266, 0, -103, 0,
    35, 0, -10, 0, 2, 0, -1,
];

/// The depth command's EVOL: the EE sends trunc((depth − 1) · 5000) (FUN_003C84A8, f32), AUDVAG 0x170C turns it
/// back into (x + 5000) · 0x7FFF / 5000 (an integer quotient).
pub fn evol_from_depth(depth: f32) -> i16 {
    let x = ((depth - 1.0) * 5000.0) as i32;
    ((x + 5000) * 0x7FFF / 5000) as i16
}

/// Core 1's effect unit.
pub struct Reverb {
    /// The effect registers as written (all zero until the first type command: AUDVAG's init never sets core 1's).
    regs: [u16; 32],
    /// The work area, in 16-bit words.
    area: Vec<i16>,
    pos: usize,
    /// The core attribute's effect-enable bit: with it clear the unit still runs but writes nothing back.
    pub enabled: bool,
    /// The effect return volume (EVOLL / EVOLR).
    pub evol: [i16; 2],
    /// The last output per side.
    out: [i32; 2],
    /// The last 64 inputs and raw outputs per side (0 on the other side's samples), the next written at `at_sample`.
    down: [[i32; 64]; 2],
    up: [[i32; 64]; 2],
    at_sample: usize,
    /// Which side the next sample runs (left on even samples).
    right: bool,
}

impl Default for Reverb {
    fn default() -> Self {
        Reverb { regs: [0; 32], area: vec![0; AREA[0] as usize * 4], pos: 0, enabled: false, evol: [0; 2], out: [0; 2], down: [[0; 64]; 2], up: [[0; 64]; 2], at_sample: 0, right: false }
    }
}

impl Reverb {
    /// AUDVAG 0xCC0 for a type command: the effect off, the type's attributes (registers, work area, EVOL = `evol`),
    /// the work area cleared, the effect on. Types 6..8 are refused by 0xC28 (the area reserved at init, SCREAM export
    /// 69 with type 5, is too small for them) and change nothing; so is anything past 9.
    pub fn set_type(&mut self, mode: u32, evol: i16) -> bool {
        if (6..=8).contains(&mode) || mode > 9 {
            return false;
        }
        self.regs = PRESETS[mode as usize];
        self.area = vec![0; AREA[mode as usize] as usize * 4];
        self.pos = 0;
        self.out = [0; 2];
        self.evol = [evol; 2];
        self.enabled = true;
        true
    }

    /// The working registers: an address register is written × 4 (libsd 0x110: 8-byte units to 16-bit words).
    fn addr(&self, reg: usize) -> i64 {
        self.regs[reg] as i64 * 4
    }

    fn vol(&self, reg: usize) -> i32 {
        self.regs[reg] as i16 as i32
    }

    fn at(&self, offset: i64) -> usize {
        (self.pos as i64 + offset).rem_euclid(self.area.len() as i64) as usize
    }

    /// The 39 samples before `end` in `ring` through the filter (× `scale`, a tap at most 0x7FFF), clamped.
    fn fir(ring: &[i32; 64], end: usize, scale: i32) -> i32 {
        let sum: i64 = FIR.iter().enumerate().map(|(i, &c)| ring[(end + 64 - FIR.len() + i) & 63] as i64 * (c * scale).min(0x7FFF) as i64).sum();
        ((sum >> 15) as i32).clamp(-0x8000, 0x7FFF)
    }

    /// One 48 kHz sample with the core's effect input (left, right as 16-bit values): runs this sample's side on the
    /// filtered input and returns both sides' filtered output, before EVOL.
    pub fn tick(&mut self, input: [i32; 2]) -> [i32; 2] {
        let mul = |a: i32, b: i32| (a * b) >> 15;
        let clamp = |x: i32| x.clamp(-0x8000, 0x7FFF);
        let r = usize::from(self.right);
        for (ring, x) in self.down.iter_mut().zip(input) {
            ring[self.at_sample] = clamp(x);
        }
        let fed = Self::fir(&self.down[r], self.at_sample, 1);
        // The right side reads the right registers (one past the left), its diffusion the left source.
        let same_src = self.at(self.addr(DLSAME + r));
        let same_dst = self.at(self.addr(LSAME + r));
        let same_prv = self.at(self.addr(LSAME + r) - 1);
        let diff_src = self.at(self.addr(DLDIFF + 1 - r));
        let diff_dst = self.at(self.addr(LDIFF + r));
        let diff_prv = self.at(self.addr(LDIFF + r) - 1);
        let combs = [LCOMB1, LCOMB2, LCOMB3, LCOMB4].map(|c| self.at(self.addr(c + r)));
        let apf1_dst = self.at(self.addr(LAPF1 + r));
        let apf1_src = self.at(self.addr(LAPF1 + r) - self.addr(APF1));
        let apf2_dst = self.at(self.addr(LAPF2 + r));
        let apf2_src = self.at(self.addr(LAPF2 + r) - self.addr(APF2));
        let m = |i: usize| self.area[i] as i32;
        let input = mul(self.vol(LIN + r), fed);
        let (iir, wall) = (self.vol(IIR), self.vol(WALL));
        let same = mul(iir, input + mul(wall, m(same_src)) - m(same_prv)) + m(same_prv);
        let diff = mul(iir, input + mul(wall, m(diff_src)) - m(diff_prv)) + m(diff_prv);
        let mut out = (0..4).map(|k| mul(self.vol(COMB + k), m(combs[k]))).sum::<i32>();
        let apf1 = out - mul(self.vol(VAPF1), m(apf1_src));
        out = m(apf1_src) + mul(self.vol(VAPF1), apf1);
        let apf2 = out - mul(self.vol(VAPF2), m(apf2_src));
        out = m(apf2_src) + mul(self.vol(VAPF2), apf2);
        if self.enabled {
            self.area[same_dst] = clamp(same) as i16;
            self.area[diff_dst] = clamp(diff) as i16;
            self.area[apf1_dst] = clamp(apf1) as i16;
            self.area[apf2_dst] = clamp(apf2) as i16;
        }
        self.up[r][self.at_sample] = clamp(out);
        self.up[1 - r][self.at_sample] = 0;
        self.at_sample = (self.at_sample + 1) & 63;
        self.out = [0, 1].map(|s| Self::fir(&self.up[s], self.at_sample, 2));
        if self.right {
            self.pos = (self.pos + 1) % self.area.len();
        }
        self.right = !self.right;
        self.out
    }

    /// The output after EVOL, as −1..1 per side.
    pub fn output(&self) -> [f32; 2] {
        [0, 1].map(|s| ((self.out[s] * self.evol[s] as i32) >> 15) as f32 / 32768.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_commands_give_the_iop_volume() {
        // 0.86 → trunc(−699.99993) = −699 → 4301 · 32767 / 5000 = 28186; the set-up's 0.01 → 327.
        assert_eq!(evol_from_depth(0.86), 28186);
        assert_eq!(evol_from_depth(0.01), 327);
        assert_eq!(evol_from_depth(0.0), 0);
        assert_eq!(evol_from_depth(1.0), 0x7FFF);
    }

    #[test]
    fn the_filter_passes_lows_and_stops_highs() {
        // Unity in the pass band (the taps sum to 0x8000 within the table's rounding), nothing at the half rate's fold.
        assert_eq!(FIR.iter().sum::<i32>(), 32766);
        let gain = |f: f64| {
            let ring: [i32; 64] = std::array::from_fn(|i| (16000.0 * (std::f64::consts::TAU * f * i as f64).cos()) as i32);
            (39..64).map(|e| Reverb::fir(&ring, e, 1).abs()).max().unwrap() as f64 / 16000.0
        };
        assert!((gain(1000.0 / 48000.0) - 1.0).abs() < 0.02, "1 kHz");
        assert!(gain(20000.0 / 48000.0) < 0.02, "20 kHz");
    }

    #[test]
    fn room_echoes_an_impulse_and_off_is_silent() {
        let mut r = Reverb::default();
        assert!(r.tick([0x4000, 0x4000]).iter().all(|&s| s == 0), "never set up: no output");
        assert!(!r.set_type(6, 0x7FFF), "space is refused");
        assert!(r.set_type(1, 0x7FFF));
        assert_eq!(r.area.len(), 0x4D8 * 4);
        let mut heard = 0;
        for n in 0..48000 {
            let x = if n < 2 { 0x4000 } else { 0 };
            let out = r.tick([x, x]);
            if out[0] != 0 {
                heard += 1;
            }
        }
        assert!(heard > 1000, "the room keeps sounding after the impulse ({heard})");
        // The tail decays: after a few seconds of silence nothing is left.
        for _ in 0..48000 * 4 {
            r.tick([0, 0]);
        }
        assert!(r.tick([0, 0]).iter().all(|s| s.abs() <= 1), "only the shifts' rounding down is left");
    }
}

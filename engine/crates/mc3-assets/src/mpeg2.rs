//! An MPEG-2 video decoder for the disc's movies (docs/formats/movies.md): what those 106 streams use of ISO/IEC 13818-2,
//! namely Main profile 4:2:0 interlaced frame pictures (I, P and B) with frame and field prediction. Anything else is an
//! error. PC-09 (PC-only) needs it: a web page has no ffmpeg to make `.mjv` files with, and browsers do not play MPEG-2.

use anyhow::{Result, bail, ensure};
use std::sync::OnceLock;

/// Codes of up to 16 bits, looked up by the next 10 bits, or 16 where those are not enough. An entry is value << 8 | length.
struct Vlc {
    short: Vec<u32>,
    long: Vec<u32>,
}

impl Vlc {
    fn new(codes: impl IntoIterator<Item = (u32, u32, u32)>) -> Vlc {
        let mut long = vec![0; 1 << 16];
        for (code, len, value) in codes {
            let at = (code << (16 - len)) as usize;
            long[at..at + (1 << (16 - len))].fill(value << 8 | len);
        }
        let short = (0..1 << 10).map(|i| long[i << 6]).map(|e| if e & 0xFF <= 10 { e } else { 0 }).collect();
        Vlc { short, long }
    }
}

const EOB: u32 = 0xFFFF;
const ESC: u32 = 0xFFFE;

struct Tables {
    /// B.14 (non-intra) and B.15 (intra_vlc_format 1), values run << 8 | level.
    ac: [Vlc; 2],
    dc: [Vlc; 2],
    address: Vlc,
    /// B.2 to B.4 by picture type 1..3, values of the `QUANT`.. bits.
    kind: [Vlc; 3],
    pattern: Vlc,
    motion: Vlc,
}

const QUANT: u32 = 1;
const FORWARD: u32 = 2;
const BACKWARD: u32 = 4;
const PATTERN: u32 = 8;
const INTRA: u32 = 16;

/// The levels each run has a code for, runs 0..31, in the order of `B14` and `B15`.
const LEVELS: [u32; 32] = [40, 18, 5, 4, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1];

#[rustfmt::skip]
const B14: [(u32, u32); 111] = [
    (0x3, 2), (0x4, 4), (0x5, 5), (0x6, 7), (0x26, 8), (0x21, 8), (0xA, 10), (0x1D, 12), (0x18, 12), (0x13, 12), (0x10, 12),
    (0x1A, 13), (0x19, 13), (0x18, 13), (0x17, 13), (0x1F, 14), (0x1E, 14), (0x1D, 14), (0x1C, 14), (0x1B, 14), (0x1A, 14),
    (0x19, 14), (0x18, 14), (0x17, 14), (0x16, 14), (0x15, 14), (0x14, 14), (0x13, 14), (0x12, 14), (0x11, 14), (0x10, 14),
    (0x18, 15), (0x17, 15), (0x16, 15), (0x15, 15), (0x14, 15), (0x13, 15), (0x12, 15), (0x11, 15), (0x10, 15),
    (0x3, 3), (0x6, 6), (0x25, 8), (0xC, 10), (0x1B, 12), (0x16, 13), (0x15, 13), (0x1F, 15), (0x1E, 15), (0x1D, 15),
    (0x1C, 15), (0x1B, 15), (0x1A, 15), (0x19, 15), (0x13, 16), (0x12, 16), (0x11, 16), (0x10, 16),
    (0x5, 4), (0x4, 7), (0xB, 10), (0x14, 12), (0x14, 13),
    (0x7, 5), (0x24, 8), (0x1C, 12), (0x13, 13),
    (0x6, 5), (0xF, 10), (0x12, 12),
    (0x7, 6), (0x9, 10), (0x12, 13),
    (0x5, 6), (0x1E, 12), (0x14, 16),
    (0x4, 6), (0x15, 12), (0x7, 7), (0x11, 12), (0x5, 7), (0x11, 13), (0x27, 8), (0x10, 13), (0x23, 8), (0x1A, 16),
    (0x22, 8), (0x19, 16), (0x20, 8), (0x18, 16), (0xE, 10), (0x17, 16), (0xD, 10), (0x16, 16), (0x8, 10), (0x15, 16),
    (0x1F, 12), (0x1A, 12), (0x19, 12), (0x17, 12), (0x16, 12), (0x1F, 13), (0x1E, 13), (0x1D, 13), (0x1C, 13), (0x1B, 13),
    (0x1F, 16), (0x1E, 16), (0x1D, 16), (0x1C, 16), (0x1B, 16),
];

#[rustfmt::skip]
const B15: [(u32, u32); 111] = [
    (0x2, 2), (0x6, 3), (0x7, 4), (0x1C, 5), (0x1D, 5), (0x5, 6), (0x4, 6), (0x7B, 7), (0x7C, 7), (0x23, 8), (0x22, 8),
    (0xFA, 8), (0xFB, 8), (0xFE, 8), (0xFF, 8), (0x1F, 14), (0x1E, 14), (0x1D, 14), (0x1C, 14), (0x1B, 14), (0x1A, 14),
    (0x19, 14), (0x18, 14), (0x17, 14), (0x16, 14), (0x15, 14), (0x14, 14), (0x13, 14), (0x12, 14), (0x11, 14), (0x10, 14),
    (0x18, 15), (0x17, 15), (0x16, 15), (0x15, 15), (0x14, 15), (0x13, 15), (0x12, 15), (0x11, 15), (0x10, 15),
    (0x2, 3), (0x6, 5), (0x79, 7), (0x27, 8), (0x20, 8), (0x16, 13), (0x15, 13), (0x1F, 15), (0x1E, 15), (0x1D, 15),
    (0x1C, 15), (0x1B, 15), (0x1A, 15), (0x19, 15), (0x13, 16), (0x12, 16), (0x11, 16), (0x10, 16),
    (0x5, 5), (0x7, 7), (0xFC, 8), (0xC, 10), (0x14, 13),
    (0x7, 5), (0x26, 8), (0x1C, 12), (0x13, 13),
    (0x6, 6), (0xFD, 8), (0x12, 12),
    (0x7, 6), (0x4, 9), (0x12, 13),
    (0x6, 7), (0x1E, 12), (0x14, 16),
    (0x4, 7), (0x15, 12), (0x5, 7), (0x11, 12), (0x78, 7), (0x11, 13), (0x7A, 7), (0x10, 13), (0x21, 8), (0x1A, 16),
    (0x25, 8), (0x19, 16), (0x24, 8), (0x18, 16), (0x5, 9), (0x17, 16), (0x7, 9), (0x16, 16), (0xD, 10), (0x15, 16),
    (0x1F, 12), (0x1A, 12), (0x19, 12), (0x17, 12), (0x16, 12), (0x1F, 13), (0x1E, 13), (0x1D, 13), (0x1C, 13), (0x1B, 13),
    (0x1F, 16), (0x1E, 16), (0x1D, 16), (0x1C, 16), (0x1B, 16),
];

/// B.1, increments 1..33; the escape (34) adds 33.
#[rustfmt::skip]
const ADDRESS: [(u32, u32); 34] = [
    (0x1, 1), (0x3, 3), (0x2, 3), (0x3, 4), (0x2, 4), (0x3, 5), (0x2, 5), (0x7, 7), (0x6, 7), (0xB, 8), (0xA, 8), (0x9, 8),
    (0x8, 8), (0x7, 8), (0x6, 8), (0x17, 10), (0x16, 10), (0x15, 10), (0x14, 10), (0x13, 10), (0x12, 10), (0x23, 11),
    (0x22, 11), (0x21, 11), (0x20, 11), (0x1F, 11), (0x1E, 11), (0x1D, 11), (0x1C, 11), (0x1B, 11), (0x1A, 11), (0x19, 11),
    (0x18, 11), (0x8, 11),
];

/// B.9, patterns 0..63 (0 is not allowed in 4:2:0).
#[rustfmt::skip]
const PATTERNS: [(u32, u32); 64] = [
    (0x1, 9), (0xB, 5), (0x9, 5), (0xD, 6), (0xD, 4), (0x17, 7), (0x13, 7), (0x1F, 8), (0xC, 4), (0x16, 7), (0x12, 7),
    (0x1E, 8), (0x13, 5), (0x1B, 8), (0x17, 8), (0x13, 8), (0xB, 4), (0x15, 7), (0x11, 7), (0x1D, 8), (0x11, 5), (0x19, 8),
    (0x15, 8), (0x11, 8), (0xF, 6), (0xF, 8), (0xD, 8), (0x3, 9), (0xF, 5), (0xB, 8), (0x7, 8), (0x7, 9), (0xA, 4),
    (0x14, 7), (0x10, 7), (0x1C, 8), (0xE, 6), (0xE, 8), (0xC, 8), (0x2, 9), (0x10, 5), (0x18, 8), (0x14, 8), (0x10, 8),
    (0xE, 5), (0xA, 8), (0x6, 8), (0x6, 9), (0x12, 5), (0x1A, 8), (0x16, 8), (0x12, 8), (0xD, 5), (0x9, 8), (0x5, 8),
    (0x5, 9), (0xC, 5), (0x8, 8), (0x4, 8), (0x4, 9), (0x7, 3), (0xA, 5), (0x8, 5), (0xC, 6),
];

/// B.10, motion codes 0..16 without their sign bit.
#[rustfmt::skip]
const MOTION: [(u32, u32); 17] = [
    (0x1, 1), (0x1, 2), (0x1, 3), (0x1, 4), (0x3, 6), (0x5, 7), (0x4, 7), (0x3, 7), (0xB, 9), (0xA, 9), (0x9, 9), (0x11, 10),
    (0x10, 10), (0xF, 10), (0xE, 10), (0xD, 10), (0xC, 10),
];

fn counted(codes: &[(u32, u32)], first: u32) -> Vlc {
    Vlc::new(codes.iter().zip(first..).map(|(&(code, len), v)| (code, len, v)))
}

fn ac(codes: &[(u32, u32); 111], end: (u32, u32)) -> Vlc {
    let values = (0u32..).zip(LEVELS).flat_map(|(run, n)| (1..=n).map(move |level| run << 8 | level));
    Vlc::new(codes.iter().zip(values).map(|(&(code, len), v)| (code, len, v)).chain([(end.0, end.1, EOB), (1, 6, ESC)]))
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| Tables {
        ac: [ac(&B14, (2, 2)), ac(&B15, (6, 4))],
        dc: [
            counted(&[(4, 3), (0, 2), (1, 2), (5, 3), (6, 3), (0xE, 4), (0x1E, 5), (0x3E, 6), (0x7E, 7), (0xFE, 8), (0x1FE, 9), (0x1FF, 9)], 0),
            counted(&[(0, 2), (1, 2), (2, 2), (6, 3), (0xE, 4), (0x1E, 5), (0x3E, 6), (0x7E, 7), (0xFE, 8), (0x1FE, 9), (0x3FE, 10), (0x3FF, 10)], 0),
        ],
        address: counted(&ADDRESS, 1),
        kind: [
            Vlc::new([(1, 1, INTRA), (1, 2, INTRA | QUANT)]),
            Vlc::new([
                (1, 1, FORWARD | PATTERN), (1, 2, PATTERN), (1, 3, FORWARD), (3, 5, INTRA), (2, 5, FORWARD | PATTERN | QUANT),
                (1, 5, PATTERN | QUANT), (1, 6, INTRA | QUANT),
            ]),
            Vlc::new([
                (2, 2, FORWARD | BACKWARD), (3, 2, FORWARD | BACKWARD | PATTERN), (2, 3, BACKWARD), (3, 3, BACKWARD | PATTERN),
                (2, 4, FORWARD), (3, 4, FORWARD | PATTERN), (3, 5, INTRA), (2, 5, FORWARD | BACKWARD | PATTERN | QUANT),
                (3, 6, FORWARD | PATTERN | QUANT), (2, 6, BACKWARD | PATTERN | QUANT), (1, 6, INTRA | QUANT),
            ]),
        ],
        pattern: counted(&PATTERNS, 0),
        motion: counted(&MOTION, 0),
    })
}

/// Scan orders 0 (zigzag) and 1 (alternate, figure 7-3): raster position by coefficient.
#[rustfmt::skip]
const SCAN: [[u8; 64]; 2] = [
    [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28,
     35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63],
    [0, 8, 16, 24, 1, 9, 2, 10, 17, 25, 32, 40, 48, 56, 57, 49, 41, 33, 26, 18, 3, 11, 4, 12, 19, 27, 34, 42, 50, 58, 35, 43,
     51, 59, 20, 28, 5, 13, 6, 14, 21, 29, 36, 44, 52, 60, 37, 45, 53, 61, 22, 30, 7, 15, 23, 31, 38, 46, 54, 62, 39, 47, 55, 63],
];

/// The default intra matrix, in zigzag order.
#[rustfmt::skip]
const INTRA_MATRIX: [u8; 64] = [
    8, 16, 16, 19, 16, 19, 22, 22, 22, 22, 22, 22, 26, 24, 26, 27, 27, 27, 26, 26, 26, 26, 27, 27, 27, 29, 29, 29, 34, 34, 34, 29,
    29, 29, 27, 27, 29, 29, 32, 32, 34, 34, 37, 38, 37, 35, 35, 34, 35, 38, 38, 40, 40, 40, 48, 48, 46, 46, 56, 56, 58, 69, 69, 83,
];

/// quantiser_scale by code with q_scale_type 1.
const NONLINEAR: [i32; 32] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 40, 44, 48, 52, 56, 64, 72, 80, 88, 96, 104, 112];

/// Reads bits, first bit highest; zeros past the end.
#[derive(Clone)]
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// The next 32 bits, at the top.
    #[inline]
    fn peek(&self) -> u32 {
        let i = self.at >> 3;
        let word = match self.data.get(i..i + 8) {
            Some(b) => u64::from_be_bytes(b.try_into().unwrap()),
            None => (0..8).fold(0, |w, k| w << 8 | u64::from(self.data.get(i + k).copied().unwrap_or(0))),
        };
        (word << (self.at & 7) >> 32) as u32
    }

    /// `n` bits, 1..=32.
    #[inline]
    fn get(&mut self, n: u32) -> u32 {
        let v = self.peek() >> (32 - n);
        self.at += n as usize;
        v
    }

    #[inline]
    fn flag(&mut self) -> bool {
        self.get(1) == 1
    }

    #[inline]
    fn vlc(&mut self, t: &Vlc) -> Result<u32> {
        let next = self.peek();
        let mut e = t.short[(next >> 22) as usize];
        if e == 0 {
            e = t.long[(next >> 16) as usize];
            ensure!(e != 0, "bad code at bit {}", self.at);
        }
        self.at += (e & 0xFF) as usize;
        Ok(e >> 8)
    }
}

/// One picture's planes: luma, then the two chroma planes at half size.
#[derive(Clone, Default)]
pub struct Picture {
    pub planes: [Vec<u8>; 3],
    /// Its place among the shown pictures; None before anything is in it.
    pub shown: Option<usize>,
}

/// A coded picture of the stream: its header's offset and its place among the shown pictures.
#[derive(Clone, Copy, Debug)]
struct Coded {
    offset: usize,
    shown: usize,
    /// 1 I, 2 P, 3 B.
    kind: u32,
}

/// A whole elementary stream, decoded picture by picture.
pub struct Video {
    data: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub fps: (u32, u32),
    coded: Vec<Coded>,
    /// The coded picture to decode next.
    next: usize,
    /// The older and the newer reference, and the last B picture.
    pictures: [Picture; 3],
    /// Intra and non-intra matrices in raster order.
    matrix: [[u8; 64]; 2],
}

/// What the picture's headers say.
struct Header {
    kind: u32,
    f_code: [[u32; 2]; 2],
    dc_precision: u32,
    frame_only: bool,
    nonlinear: bool,
    intra_table: usize,
    alternate: usize,
}

/// (code, offset after it) of the next start code from `at`.
fn start_code(d: &[u8], mut at: usize) -> Option<(u8, usize)> {
    while at + 4 <= d.len() {
        match d[at + 2] {
            0 => at += 1,
            1 if d[at] == 0 && d[at + 1] == 0 => return Some((d[at + 3], at + 4)),
            _ => at += 3,
        }
    }
    None
}

impl Video {
    pub fn new(data: Vec<u8>) -> Result<Video> {
        let (mut width, mut height, mut fps) = (0, 0, (30000, 1001));
        let mut matrix = [[16; 64]; 2];
        let mut coded: Vec<Coded> = Vec::new();
        let (mut at, mut group) = (0, 0);
        while let Some((code, o)) = start_code(&data, at) {
            at = o;
            let mut b = Bits { data: &data, at: o * 8 };
            match code {
                0xB3 => {
                    let size = (b.get(12) as usize, b.get(12) as usize);
                    ensure!(size.0 > 0 && size.1 > 0 && (width == 0 || size == (width, height)), "video size {size:?}");
                    (width, height) = size;
                    b.get(4);
                    fps = [(24000, 1001), (24, 1), (25, 1), (30000, 1001), (30, 1), (50, 1), (60000, 1001), (60, 1)][(b.get(4) as usize).clamp(1, 8) - 1];
                    b.get(30); // bit rate, marker, buffer size, constrained flag
                    for (n, m) in matrix.iter_mut().enumerate() {
                        let own = b.flag();
                        for i in 0..64 {
                            m[SCAN[0][i] as usize] = if own { b.get(8) as u8 } else { [INTRA_MATRIX[i], 16][n] };
                        }
                    }
                }
                0xB8 => group = coded.len(),
                0 => {
                    let shown = group + b.get(10) as usize;
                    coded.push(Coded { offset: o, shown, kind: b.get(3) });
                }
                _ => {}
            }
        }
        ensure!(width % 16 == 0 && height % 32 == 0 && !coded.is_empty(), "no video, or one of {width} x {height}");
        let mut order: Vec<_> = coded.iter().map(|c| c.shown).collect();
        order.sort_unstable();
        ensure!(order.iter().copied().eq(0..coded.len()), "pictures missing from the stream");
        let blank = Picture { planes: [vec![16; width * height], vec![128; width * height / 4], vec![128; width * height / 4]], shown: None };
        Ok(Video { data, width, height, fps, coded, next: 0, pictures: [blank.clone(), blank.clone(), blank], matrix })
    }

    /// Picture `i` as RGBA8, by the conversion the PS2's IPU does for the game's stills (`Imaging/Ipu.cs`): each chroma
    /// sample colours its 2 x 2 pixels.
    pub fn rgba(&mut self, i: usize) -> Result<Vec<u8>> {
        let (width, height) = (self.width, self.height);
        let [luma, cb, cr] = &self.picture(i)?.planes;
        let mut out = vec![255; width * height * 4];
        for (y, line) in out.chunks_exact_mut(width * 4).enumerate() {
            let chroma = y / 2 * (width / 2)..(y / 2 + 1) * (width / 2);
            let pixels = line.chunks_exact_mut(8).zip(luma[y * width..].chunks_exact(2));
            for ((o, l), (&cb, &cr)) in pixels.zip(cb[chroma.clone()].iter().zip(&cr[chroma])) {
                let (cb, cr) = (i32::from(cb) - 128, i32::from(cr) - 128);
                // 1.596, -0.813 and -0.391, 2.018, and 1.164 for the luma, in 1/65536.
                let add = [104595 * cr, -53281 * cr - 25625 * cb, 132252 * cb];
                for (o, &l) in o.chunks_exact_mut(4).zip(l) {
                    let l = (i32::from(l) - 16) * 76284 + 0x8000;
                    for (o, a) in o.iter_mut().zip(add) {
                        *o = ((l + a) >> 16).clamp(0, 255) as u8;
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn len(&self) -> usize {
        self.coded.len()
    }

    pub fn is_empty(&self) -> bool {
        self.coded.is_empty()
    }

    /// Picture `i` in the order they are shown. Asking for them in order decodes each once.
    pub fn picture(&mut self, i: usize) -> Result<&Picture> {
        ensure!(i < self.len(), "no picture {i}");
        if !self.pictures.iter().any(|p| p.shown == Some(i)) {
            let target = self.coded.iter().position(|c| c.shown == i).unwrap_or(0);
            // B pictures shown before their group's I picture lean on the group before, so start from that one.
            let mut starts = (0..=target).rev().filter(|&c| self.coded[c].kind == 1);
            let start = starts.find(|&c| self.coded[c].shown <= i).unwrap_or(0);
            if target < self.next || start > self.next {
                self.next = start;
            }
            while self.next <= target {
                let c = self.next;
                self.next += 1;
                if c < target && self.coded[c].kind == 3 {
                    continue; // nothing is predicted from a B picture
                }
                self.decode(c).map_err(|e| e.context(format!("picture {c}")))?;
            }
        }
        Ok(self.pictures.iter().find(|p| p.shown == Some(i)).expect("just decoded"))
    }

    fn decode(&mut self, n: usize) -> Result<()> {
        let end = self.coded.get(n + 1).map_or(self.data.len(), |c| c.offset - 4);
        let data = &self.data[..end];
        let mut b = Bits { data, at: self.coded[n].offset * 8 };
        b.get(10);
        let mut h = Header { kind: b.get(3), f_code: [[0; 2]; 2], dc_precision: 0, frame_only: false, nonlinear: false, intra_table: 0, alternate: 0 };
        ensure!((1..=3).contains(&h.kind), "picture type {}", h.kind);
        let to = if h.kind == 3 {
            2
        } else {
            self.pictures.swap(0, 1);
            1
        };
        let mut out = std::mem::take(&mut self.pictures[to]);
        out.shown = None;
        let mut at = self.coded[n].offset;
        let mut extended = false;
        let mut done = Ok(());
        while let Some((code, o)) = start_code(data, at) {
            at = o;
            let mut b = Bits { data, at: o * 8 };
            match code {
                0xB5 if b.get(4) == 8 => {
                    for f in h.f_code.as_flattened_mut() {
                        *f = b.get(4);
                    }
                    h.dc_precision = b.get(2);
                    let structure = b.get(2);
                    b.get(1); // top field first
                    h.frame_only = b.flag();
                    let concealment = b.flag();
                    h.nonlinear = b.flag();
                    h.intra_table = b.get(1) as usize;
                    h.alternate = b.get(1) as usize;
                    extended = true;
                    if structure != 3 || concealment {
                        done = Err(anyhow::anyhow!("field pictures or concealment vectors"));
                        break;
                    }
                }
                1..=0xAF if extended => {
                    let slice = Slice {
                        b, h: &h, t: tables(), matrix: &self.matrix, refs: [&self.pictures[0], &self.pictures[if h.kind == 3 { 1 } else { 0 }]],
                        out: &mut out, width: self.width, height: self.height, scale: 0, dc: [0; 3], pmv: [[[0; 2]; 2]; 2],
                    };
                    done = slice.decode(code as usize - 1);
                    if done.is_err() {
                        break;
                    }
                }
                _ => {}
            }
        }
        out.shown = Some(self.coded[n].shown);
        self.pictures[to] = out;
        done
    }
}

/// A prediction's vectors: whole frame, or one per field of the block with the field it reads.
#[derive(Clone, Copy)]
enum Motion {
    Frame([i32; 2]),
    Field([(usize, [i32; 2]); 2]),
}

struct Slice<'a> {
    b: Bits<'a>,
    h: &'a Header,
    t: &'static Tables,
    matrix: &'a [[u8; 64]; 2],
    refs: [&'a Picture; 2],
    out: &'a mut Picture,
    width: usize,
    height: usize,
    scale: i32,
    dc: [i32; 3],
    /// Predicted vectors [first or second][forward or backward][x, y].
    pmv: [[[i32; 2]; 2]; 2],
}

impl Slice<'_> {
    fn decode(mut self, row: usize) -> Result<()> {
        let columns = self.width / 16;
        ensure!(row * 16 < self.height, "slice {row}");
        self.set_scale();
        while self.b.flag() {
            self.b.get(8);
        }
        self.reset_dc();
        let mut mb = row * columns;
        let end = mb + columns;
        let mut first = true;
        let mut last = FORWARD;
        // The slice ends at 23 zero bits.
        while self.b.peek() >> 9 != 0 {
            let mut step = 0;
            loop {
                let n = self.b.vlc(&self.t.address)? as usize;
                step += n.min(33);
                if n < 34 {
                    break;
                }
            }
            ensure!(mb + step <= end, "macroblock past its row");
            if !first && step > 1 {
                self.reset_dc();
                if self.h.kind != 3 {
                    self.pmv = Default::default();
                    last = FORWARD;
                }
                for _ in 1..step {
                    self.predict(mb % columns, row, last, self.pmv[0].map(Motion::Frame));
                    mb += 1;
                }
            } else {
                mb += step - 1;
            }
            first = false;
            last = self.macroblock(mb % columns, row)?;
            mb += 1;
        }
        Ok(())
    }

    fn set_scale(&mut self) {
        let code = self.b.get(5);
        self.scale = if self.h.nonlinear { NONLINEAR[code as usize] } else { 2 * code as i32 };
    }

    fn reset_dc(&mut self) {
        self.dc = [128 << self.h.dc_precision; 3];
    }

    /// One macroblock; its prediction directions, for the skipped ones after it.
    fn macroblock(&mut self, x: usize, y: usize) -> Result<u32> {
        let kind = self.b.vlc(&self.t.kind[self.h.kind as usize - 1])?;
        let mut by_field = false;
        if kind & (FORWARD | BACKWARD) != 0 && !self.h.frame_only {
            by_field = match self.b.get(2) {
                1 => true,
                2 => false,
                t => bail!("motion type {t}"),
            };
        }
        let field_dct = !self.h.frame_only && kind & (INTRA | PATTERN) != 0 && self.b.flag();
        if kind & QUANT != 0 {
            self.set_scale();
        }
        if kind & INTRA != 0 {
            self.pmv = Default::default();
            for block in 0..6 {
                let f = self.intra(block)?;
                self.put(x, y, block, field_dct, f, false);
            }
            return Ok(FORWARD);
        }
        self.reset_dc();
        let mut motion = [Motion::Frame([0; 2]); 2];
        for (s, m) in motion.iter_mut().enumerate() {
            if kind & [FORWARD, BACKWARD][s] != 0 {
                *m = self.vectors(s, by_field)?;
            }
        }
        let mut ways = kind & (FORWARD | BACKWARD);
        if ways == 0 {
            // A P macroblock without a vector: the same place.
            self.pmv = Default::default();
            ways = FORWARD;
        }
        self.predict(x, y, ways, motion);
        if kind & PATTERN != 0 {
            let pattern = self.b.vlc(&self.t.pattern)?;
            for block in 0..6 {
                if pattern & 32 >> block != 0 {
                    let f = self.inter()?;
                    self.put(x, y, block, field_dct, f, true);
                }
            }
        }
        Ok(ways)
    }

    fn vectors(&mut self, s: usize, by_field: bool) -> Result<Motion> {
        if !by_field {
            let v = self.vector(0, s, false)?;
            self.pmv[1][s] = v;
            return Ok(Motion::Frame(v));
        }
        let mut both = [(0, [0; 2]); 2];
        for (r, one) in both.iter_mut().enumerate() {
            *one = (self.b.get(1) as usize, self.vector(r, s, true)?);
        }
        Ok(Motion::Field(both))
    }

    /// 7.6.3.1: the code's difference to the prediction, wrapped to the picture's range. A field's vertical prediction is
    /// kept in frame lines.
    fn vector(&mut self, r: usize, s: usize, by_field: bool) -> Result<[i32; 2]> {
        let mut v = [0; 2];
        for t in 0..2 {
            let field = t == 1 && by_field;
            let bits = self.h.f_code[s][t].wrapping_sub(1);
            ensure!(bits < 9, "vector range");
            let code = self.b.vlc(&self.t.motion)? as i32;
            let mut delta = 0;
            if code != 0 {
                let minus = self.b.flag();
                delta = ((code - 1) << bits) + 1 + if bits > 0 { self.b.get(bits) as i32 } else { 0 };
                if minus {
                    delta = -delta;
                }
            }
            let before = self.pmv[r][s][t] >> i32::from(field);
            let half = 16 << bits;
            v[t] = (before + delta + half).rem_euclid(2 * half) - half;
            self.pmv[r][s][t] = v[t] << i32::from(field);
        }
        Ok(v)
    }

    /// 7.6: the prediction from one reference, or the mean of both.
    fn predict(&mut self, x: usize, y: usize, ways: u32, motion: [Motion; 2]) {
        let mut mean = false;
        for s in 0..2 {
            if ways & [FORWARD, BACKWARD][s] == 0 {
                continue;
            }
            for plane in 0..3 {
                let c = usize::from(plane > 0);
                let (stride, rows, size) = (self.width >> c, self.height >> c, 16 >> c);
                let (px, py) = (x * size, y * size);
                let source = &self.refs[s].planes[plane];
                let out = &mut self.out.planes[plane][py * stride + px..];
                // Chroma vectors are half the luma's, towards zero.
                let own = |v: [i32; 2]| if c == 1 { [v[0] / 2, v[1] / 2] } else { v };
                match motion[s] {
                    Motion::Frame(v) => copy(source, stride, [stride, rows], [px, py], own(v), out, stride, [size, size], mean),
                    Motion::Field(both) => {
                        for (field, (from, v)) in both.into_iter().enumerate() {
                            copy(&source[from * stride..], 2 * stride, [stride, rows / 2], [px, py / 2], own(v), &mut out[field * stride..], 2 * stride, [size, size / 2], mean);
                        }
                    }
                }
            }
            mean = true;
        }
    }

    fn intra(&mut self, block: usize) -> Result<[i32; 64]> {
        let plane = block.saturating_sub(3);
        let size = self.b.vlc(&self.t.dc[usize::from(plane > 0)])?;
        if size > 0 {
            let v = self.b.get(size) as i32;
            self.dc[plane] += if v >> (size - 1) != 0 { v } else { v + 1 - (1 << size) };
        }
        let mut f = [0; 64];
        f[0] = self.dc[plane] << (3 - self.h.dc_precision);
        self.coefficients(&mut f, 1, true)?;
        Ok(f)
    }

    fn inter(&mut self) -> Result<[i32; 64]> {
        let mut f = [0; 64];
        let mut from = 0;
        // As a block's first code, `1` means run 0, level 1 (elsewhere `10` is the end and `11` that).
        let next = self.b.peek();
        if next >> 31 == 1 {
            self.b.at += 2;
            let v = (3 * i32::from(self.matrix[1][0]) * self.scale) >> 5;
            f[0] = if next >> 30 & 1 == 1 { -v } else { v };
            from = 1;
        }
        self.coefficients(&mut f, from, false)?;
        Ok(f)
    }

    /// The coefficients from `at` in scan order, scaled (7.4), with the mismatch control.
    fn coefficients(&mut self, f: &mut [i32; 64], mut at: usize, intra: bool) -> Result<()> {
        let table = &self.t.ac[if intra { self.h.intra_table } else { 0 }];
        let matrix = &self.matrix[usize::from(!intra)];
        let scan = &SCAN[self.h.alternate];
        loop {
            let (run, level) = match self.b.vlc(table)? {
                EOB => break,
                ESC => {
                    let v = self.b.get(18);
                    (v >> 12, ((v << 20) as i32) >> 20)
                }
                v => (v >> 8, if self.b.flag() { -((v & 0xFF) as i32) } else { (v & 0xFF) as i32 }),
            };
            at += run as usize;
            ensure!(at < 64, "coefficient past the block");
            let to = scan[at] as usize;
            let odd = if intra { 0 } else { level.signum() };
            f[to] = ((2 * level + odd) * i32::from(matrix[to]) * self.scale / 32).clamp(-2048, 2047);
            at += 1;
        }
        if f.iter().sum::<i32>() & 1 == 0 {
            f[63] ^= 1;
        }
        Ok(())
    }

    /// Transforms a block and puts it in the picture, or adds it to the prediction there.
    fn put(&mut self, x: usize, y: usize, block: usize, field_dct: bool, mut f: [i32; 64], add: bool) {
        inverse_dct(&mut f);
        let plane = block.saturating_sub(3);
        let width = if plane > 0 { self.width / 2 } else { self.width };
        let (at, stride) = match plane {
            0 if field_dct => ((y * 16 + block / 2) * width + x * 16 + block % 2 * 8, 2 * width),
            0 => ((y * 16 + block / 2 * 8) * width + x * 16 + block % 2 * 8, width),
            _ => (y * 8 * width + x * 8, width),
        };
        for (row, line) in f.chunks_exact(8).enumerate() {
            let out = &mut self.out.planes[plane][at + row * stride..][..8];
            for (o, &v) in out.iter_mut().zip(line) {
                *o = if add { i32::from(*o) + v } else { v }.clamp(0, 255) as u8;
            }
        }
    }
}

/// A `size` block of `source` (`columns` x `rows`) moved by `v` half pixels from `at`; places outside read the edge. With `mean` it is averaged
/// into what `out` holds.
#[allow(clippy::too_many_arguments)]
fn copy(source: &[u8], stride: usize, [columns, rows]: [usize; 2], at: [usize; 2], v: [i32; 2], out: &mut [u8], out_stride: usize, size: [usize; 2], mean: bool) {
    let (x, y) = (at[0] as i32 + (v[0] >> 1), at[1] as i32 + (v[1] >> 1));
    let (right, down) = ((v[0] & 1) as usize, (v[1] & 1) as usize);
    let mut edge = [0; 17 * 17];
    let inside = x >= 0 && y >= 0 && x as usize + size[0] + right <= columns && y as usize + size[1] + down <= rows;
    let (from, step) = if inside {
        (&source[y as usize * stride + x as usize..], stride)
    } else {
        for r in 0..=size[1] {
            for c in 0..=size[0] {
                let (cy, cx) = ((y + r as i32).clamp(0, rows as i32 - 1), (x + c as i32).clamp(0, columns as i32 - 1));
                edge[r * 17 + c] = source[cy as usize * stride + cx as usize];
            }
        }
        (&edge[..], 17)
    };
    for r in 0..size[1] {
        let a = &from[r * step..][..size[0] + right];
        let b = &from[(r + down) * step..][..size[0] + right];
        let o = &mut out[r * out_stride..][..size[0]];
        let each = |o: &mut u8, p: u32| *o = if mean { (u32::from(*o) + p).div_ceil(2) } else { p } as u8;
        match (right, down) {
            (0, 0) => o.iter_mut().zip(a).for_each(|(o, &p)| each(o, p.into())),
            (1, 0) => o.iter_mut().zip(a.windows(2)).for_each(|(o, p)| each(o, (u32::from(p[0]) + u32::from(p[1])).div_ceil(2))),
            (0, _) => o.iter_mut().zip(a.iter().zip(b)).for_each(|(o, (&p, &q))| each(o, (u32::from(p) + u32::from(q)).div_ceil(2))),
            _ => o.iter_mut().zip(a.windows(2).zip(b.windows(2))).for_each(|(o, (p, q))| {
                each(o, (u32::from(p[0]) + u32::from(p[1]) + u32::from(q[0]) + u32::from(q[1]) + 2) >> 2)
            }),
        }
    }
}

/// cos(i π / 16) · √2 · 2^14, the fourth one less, which keeps a flat block's rows exact.
const COS: [i32; 8] = [0, 22725, 21407, 19266, 16383, 12873, 8867, 4520];

/// The eight outputs' sums for the inputs `f`, before their shift.
#[inline]
fn dct_line(f: [i32; 8], round: i32) -> [i32; 8] {
    let [_, w1, w2, w3, w4, w5, w6, w7] = COS;
    let (even, odd) = (w4 * f[0] + round, w4 * f[4]);
    let a = [even + odd + w2 * f[2] + w6 * f[6], even - odd + w6 * f[2] - w2 * f[6], even - odd - w6 * f[2] + w2 * f[6], even + odd - w2 * f[2] - w6 * f[6]];
    let b = [
        w1 * f[1] + w3 * f[3] + w5 * f[5] + w7 * f[7],
        w3 * f[1] - w7 * f[3] - w1 * f[5] - w5 * f[7],
        w5 * f[1] - w1 * f[3] + w7 * f[5] + w3 * f[7],
        w7 * f[1] - w5 * f[3] + w3 * f[5] - w1 * f[7],
    ];
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3], a[3] - b[3], a[2] - b[2], a[1] - b[1], a[0] - b[0]]
}

/// The inverse DCT (annex A) in fixed point: rows, then columns.
fn inverse_dct(f: &mut [i32; 64]) {
    for row in f.chunks_exact_mut(8) {
        if row[1..].iter().all(|&v| v == 0) {
            let v = row[0] << 3;
            row.fill(v);
        } else {
            let line = dct_line(row.try_into().unwrap(), 1 << 10);
            row.iter_mut().zip(line).for_each(|(o, v)| *o = v >> 11);
        }
    }
    for c in 0..8 {
        let line = dct_line(std::array::from_fn(|r| f[r * 8 + c]), 32 * COS[4]);
        for r in 0..8 {
            f[r * 8 + c] = line[r] >> 20;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No code is the start of another, and the coefficient tables use up the code space but for the codes the standard forbids.
    #[test]
    fn the_code_tables_are_prefix_free() {
        for codes in [&B14[..], &B15, &ADDRESS, &PATTERNS, &MOTION] {
            for (i, a) in codes.iter().enumerate() {
                for b in &codes[i + 1..] {
                    let n = a.1.min(b.1);
                    assert_ne!(a.0 >> (a.1 - n), b.0 >> (b.1 - n), "{a:x?} {b:x?}");
                }
            }
        }
        assert_eq!(LEVELS.iter().sum::<u32>(), 111);
    }

    #[test]
    fn flat_and_single_cosine_blocks_transform_to_their_values() {
        let mut f = [0; 64];
        f[0] = 8 * 100;
        inverse_dct(&mut f);
        assert_eq!(f, [100; 64]);
        let mut f = [0; 64];
        (f[1], f[8]) = (400, -240);
        let mut want = [0; 64];
        for (i, w) in want.iter_mut().enumerate() {
            let wave = |n: usize| ((2 * n + 1) as f64 * std::f64::consts::PI / 16.0).cos() * 0.5 * 0.125f64.sqrt();
            *w = (400.0 * wave(i % 8) - 240.0 * wave(i / 8)).round() as i32;
        }
        inverse_dct(&mut f);
        assert!(f.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1), "{f:?}");
    }

    #[test]
    fn half_pixels_round_up_and_places_outside_read_the_edge() {
        let source: Vec<u8> = (0..32 * 32).map(|i| (i % 32) as u8 * 3).collect();
        let mut out = vec![0; 256];
        copy(&source, 32, [32, 32], [8, 8], [3, 1], &mut out, 16, [8, 8], false);
        assert_eq!(&out[..4], &[29, 32, 35, 38]);
        copy(&source, 32, [32, 32], [0, 0], [-8, -8], &mut out, 16, [8, 8], false);
        assert_eq!(&out[..8], &[0, 0, 0, 0, 0, 3, 6, 9]);
        out.fill(10);
        copy(&source, 32, [32, 32], [8, 8], [0, 0], &mut out, 16, [8, 8], true);
        assert_eq!(&out[..2], &[17, 19]);
    }
}

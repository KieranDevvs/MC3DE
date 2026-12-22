//! The front end's Flash packs (`flash/*.pck`; docs/formats/flash.md): memory images (header {base, version 6, 1,
//! size}) of converted Flash movies that the game fixes up with FUN_0020B840 / FUN_0020B860. Every object starts with
//! a kind byte; pointers are absolute in the packing tool's address space. This module reads the root, the character
//! table, frames and their records, place records, and decodes textures (bitmaps and font pages).

use anyhow::{bail, Result};

/// A character of the root's table (+0x10, count u16 +0x2A): its id, kind byte (1 shape, 2 sprite, 3 button,
/// 4 bitmap, 5 font, 6 static text, 7 edit text) and address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Character {
    pub id: u16,
    pub kind: u8,
    pub address: u32,
}

/// A frame record (FUN_00213320, by its kind byte): 0 place, 1 place with clip events, 2 remove, 3 do action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: u8,
    pub address: u32,
}

/// A place record (FUN_00212D20): depth u16 +0x0C, character id u16 +0x0E (None for 0xFFFF: modify the clip at the
/// depth), the matrix (a, b, c, d, tx, ty) from the s16 values at +0x10 (flags byte +1: bit 0 a scale pair, bit 1 a
/// rotate / skew pair, both / 256; then the translation in twips × 0.05) and the 8-byte colour transform at +0x14.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub depth: u16,
    pub character: Option<u16>,
    pub matrix: Option<[f32; 6]>,
    pub color: Option<[i8; 8]>,
}

/// A decoded texture (RGBA, 8 bits per channel, alpha scaled from the PS2 range).
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A texture object's GS sampling (`FlashPack::sampling`): wrap per axis (repeat, else clamp) and the filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampling {
    pub repeat_u: bool,
    pub repeat_v: bool,
    pub bilinear: bool,
}

pub struct FlashPack {
    data: Vec<u8>,
    pub base: u32,
    pub size: u32,
    /// The stage rectangle (x min, x max, y min, y max; root +0x18..+0x24) and the frame rate (u16 +0x28, 8.8).
    pub stage: [f32; 4],
    pub frame_rate: f32,
    pub characters: Vec<Character>,
}

impl FlashPack {
    pub fn parse(data: Vec<u8>) -> Result<FlashPack> {
        if data.len() < 0x80 + 0x30 {
            bail!("Flash pack too small");
        }
        let w = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
        let (base, version, size) = (w(0), w(4), w(0x0C));
        if version != 6 || data[0x80] != 0 {
            bail!("not a Flash pack (version {version}, root kind {})", data[0x80]);
        }
        let mut pack = FlashPack { data, base, size, stage: [0.0; 4], frame_rate: 0.0, characters: Vec::new() };
        pack.stage = [pack.f32(base + 0x18)?, pack.f32(base + 0x1C)?, pack.f32(base + 0x20)?, pack.f32(base + 0x24)?];
        pack.frame_rate = pack.u16(base + 0x28)? as f32 / 256.0;
        let table = pack.u32(base + 0x10)?;
        for id in 1..pack.u16(base + 0x2A)? {
            let p = pack.u32(table + 4 * id as u32)?;
            if p != 0 {
                pack.characters.push(Character { id, kind: pack.u8(p)?, address: p });
            }
        }
        Ok(pack)
    }

    pub fn contains(&self, a: u32) -> bool {
        a >= self.base && a < self.base.wrapping_add(self.size)
    }
    fn offset(&self, a: u32, n: usize) -> Result<usize> {
        let o = a.wrapping_sub(self.base) as usize + 0x80;
        if !self.contains(a) || o + n > self.data.len() {
            bail!("address {a:#x} outside the pack");
        }
        Ok(o)
    }
    pub fn bytes(&self, a: u32, n: usize) -> Result<&[u8]> {
        let o = self.offset(a, n)?;
        Ok(&self.data[o..o + n])
    }
    pub fn u8(&self, a: u32) -> Result<u8> {
        Ok(self.bytes(a, 1)?[0])
    }
    pub fn u16(&self, a: u32) -> Result<u16> {
        Ok(u16::from_le_bytes(self.bytes(a, 2)?.try_into()?))
    }
    pub fn s16(&self, a: u32) -> Result<i16> {
        Ok(self.u16(a)? as i16)
    }
    pub fn u32(&self, a: u32) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(a, 4)?.try_into()?))
    }
    pub fn f32(&self, a: u32) -> Result<f32> {
        Ok(f32::from_bits(self.u32(a)?))
    }
    /// A NUL-terminated string (UTF-8).
    pub fn cstr(&self, a: u32) -> Result<String> {
        let mut out = Vec::new();
        let mut p = a;
        while out.len() < 4096 {
            let b = self.u8(p)?;
            if b == 0 {
                break;
            }
            out.push(b);
            p += 1;
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    pub fn character(&self, id: u16) -> Option<Character> {
        self.characters.iter().copied().find(|c| c.id == id)
    }
    pub fn character_at(&self, address: u32) -> Option<Character> {
        self.characters.iter().copied().find(|c| c.address == address)
    }

    /// A sprite's (or the root's) frame count (u16 +0x08).
    pub fn frame_count(&self, sprite: u32) -> Result<u16> {
        self.u16(sprite + 8)
    }

    /// A frame's records (+0x0C → 8-byte frames whose +4 is the first record; records link through +4;
    /// FUN_0020FA60 / FUN_002116B0).
    pub fn frame(&self, sprite: u32, frame: u16) -> Result<Vec<Record>> {
        let mut out = Vec::new();
        if frame >= self.frame_count(sprite)? {
            return Ok(out);
        }
        let array = self.u32(sprite + 0x0C)?;
        if array == 0 {
            return Ok(out);
        }
        let mut r = self.u32(array + 8 * frame as u32 + 4)?;
        while r != 0 && out.len() < 100_000 {
            out.push(Record { kind: self.u8(r)?, address: r });
            r = self.u32(r + 4)?;
        }
        Ok(out)
    }

    pub fn place(&self, record: u32) -> Result<Place> {
        let flags = self.u8(record + 1)?;
        let m = self.u32(record + 0x10)?;
        let matrix = if m == 0 {
            None
        } else {
            let mut k = m;
            let (mut a, mut d, mut b, mut c) = (1.0, 1.0, 0.0, 0.0);
            if flags & 1 != 0 {
                a = self.s16(k)? as f32 / 256.0;
                d = self.s16(k + 2)? as f32 / 256.0;
                k += 4;
            }
            if flags & 2 != 0 {
                b = self.s16(k)? as f32 / 256.0;
                c = self.s16(k + 2)? as f32 / 256.0;
                k += 4;
            }
            Some([a, b, c, d, self.s16(k)? as f32 * 0.05, self.s16(k + 2)? as f32 * 0.05])
        };
        let cx = self.u32(record + 0x14)?;
        let color = if cx == 0 { None } else { Some(self.bytes(cx, 8)?.iter().map(|&b| b as i8).collect::<Vec<_>>().try_into().unwrap()) };
        let id = self.u16(record + 0x0E)?;
        Ok(Place { depth: self.u16(record + 0x0C)?, character: (id != 0xFFFF).then_some(id), matrix, color })
    }

    /// The bitmaps of at most `size` pixels a side that decode, by address.
    pub fn bitmaps(&self, size: u32) -> impl Iterator<Item = (u32, Texture)> + '_ {
        self.characters.iter().filter(|c| c.kind == 4).filter_map(|c| Some((c.address, self.bitmap(*c).ok()?))).filter(move |(_, t)| t.width <= size && t.height <= size)
    }

    /// A bitmap character (kind 4): +0x08 the texture object, +0x28 its texels (the inline image record +0x20's +8).
    pub fn bitmap(&self, c: Character) -> Result<Texture> {
        if c.kind != 4 {
            bail!("character {} is not a bitmap", c.id);
        }
        self.texture(self.u32(c.address + 8)?, Some(self.u32(c.address + 0x28)?))
    }

    /// An engine texture object (FUN_0052C838: TEX0 at +0x40, the CLUT record at +0x90 with its entries from +0x10,
    /// the image record at +0x94 whose +8 is the first level's texels). The image record's u16 +0x30 is 0x0101 for
    /// texels stored for an upload as PSMCT32 (swizzled), else the native format code (linear); PSMT8 CLUTs are
    /// CSM1-ordered (256 entries), PSMT4 ones linear (16). Alpha is PS2-range (0x80 = opaque).
    /// The GS sampling a texture object sends with itself: FUN_00320368 (the shape and glyph draws' texture set,
    /// DAT_0070F1BC) references its packet at +0x10, a GIFtag (A+D, NLOOP 5) then TEX1_1, CLAMP_1, TEX0_1, MIPTBP1_1
    /// and MIPTBP2_1. Returned: CLAMP_1's WMS / WMT (bits 0..1 / 2..3; 0 is repeat) and TEX1_1's MMAG (bit 5,
    /// bilinear). Every bitmap and font page of the shipped packs has CLAMP_1 0 and TEX1_1 0xFC800000120 (MMAG 1, MMIN
    /// 4, MXL 0: bilinear on level 0).
    pub fn sampling(&self, tex: u32) -> Result<Sampling> {
        let q = |a: u32| -> Result<u64> { Ok(u64::from_le_bytes(self.bytes(a, 8)?.try_into()?)) };
        let (mut clamp, mut tex1) = (None, None);
        for i in 0..(q(tex + 0x10)? & 0x7FFF) as u32 {
            let (data, reg) = (q(tex + 0x20 + 16 * i)?, q(tex + 0x28 + 16 * i)? & 0xFF);
            match reg {
                0x08 => clamp = Some(data),
                0x14 => tex1 = Some(data),
                _ => {}
            }
        }
        let (Some(clamp), Some(tex1)) = (clamp, tex1) else { bail!("texture {tex:#x}: no CLAMP_1 / TEX1_1 in its packet") };
        Ok(Sampling { repeat_u: clamp & 3 == 0, repeat_v: (clamp >> 2) & 3 == 0, bilinear: tex1 & 0x20 != 0 })
    }

    pub fn texture(&self, tex: u32, texels: Option<u32>) -> Result<Texture> {
        let tex0 = u64::from_le_bytes(self.bytes(tex + 0x40, 8)?.try_into()?);
        let psm = (tex0 >> 20) & 0x3F;
        let (w, h) = (1u32 << ((tex0 >> 26) & 0xF), 1u32 << ((tex0 >> 30) & 0xF));
        let image = self.u32(tex + 0x94)?;
        let texels = match texels {
            Some(t) => t,
            None => self.u32(image + 8)?,
        };
        let swizzled = self.u16(image + 0x30)? == 0x0101;
        let clut = self.u32(tex + 0x90)? + 0x10;
        let n = (w * h) as usize;
        let mut rgba = vec![0u8; n * 4];
        let put = |rgba: &mut Vec<u8>, i: usize, pal: &[u8], c: usize| {
            rgba[i * 4..i * 4 + 3].copy_from_slice(&pal[c..c + 3]);
            rgba[i * 4 + 3] = (pal[c + 3] as u32 * 2).min(255) as u8;
        };
        match psm {
            0x13 => {
                let src = self.bytes(texels, n)?;
                let idx = if swizzled { unswizzle8(src, w as usize, h as usize) } else { src.to_vec() };
                let pal = self.bytes(clut, 1024)?;
                for (i, &ix) in idx.iter().enumerate() {
                    put(&mut rgba, i, pal, csm1(ix as usize) * 4);
                }
            }
            0x14 => {
                let src = self.bytes(texels, n / 2)?;
                let pal = self.bytes(clut, 64)?;
                if swizzled {
                    let idx = unswizzle4(src, w as usize, h as usize);
                    for (i, &ix) in idx.iter().enumerate() {
                        put(&mut rgba, i, pal, ix as usize * 4);
                    }
                } else {
                    for i in 0..n {
                        put(&mut rgba, i, pal, ((src[i >> 1] >> ((i & 1) * 4)) & 0xF) as usize * 4);
                    }
                }
            }
            _ => bail!("texture format {psm:#x}"),
        }
        Ok(Texture { width: w, height: h, rgba })
    }

    /// A font's (kind 5) page for a text height (twips): the page pointers at +0xA0 (count s16 +0x98), each with its
    /// height s16 +0x08 (FUN_00210820 picks the page whose height equals the text's).
    pub fn font_page(&self, font: u32, height: i16) -> Result<Option<u32>> {
        for i in 0..self.s16(font + 0x98)?.max(0) as u32 {
            let page = self.u32(font + 0xA0 + 4 * i)?;
            if page != 0 && self.s16(page + 8)? == height {
                return Ok(Some(page));
            }
        }
        Ok(None)
    }
}

/// The CSM1 CLUT order: entries 8..15 and 16..23 of every 32 swapped.
pub fn csm1(i: usize) -> usize {
    (i & !0x18) | ((i & 8) << 1) | ((i & 16) >> 1)
}

/// PSMT8 indices stored for an upload as PSMCT32 (the standard unswizzle, `Gs.UnswizzleT8`).
pub fn unswizzle8(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut dst = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let block = (y & !0xF) * w + (x & !0xF) * 2;
            let swap = (((y + 2) >> 2) & 1) * 4;
            let pos_y = (((y & !3) >> 1) + (y & 1)) & 7;
            let column = pos_y * w * 2 + ((x + swap) & 7) * 4;
            let b = ((y >> 1) & 1) + ((x >> 2) & 2);
            dst[y * w + x] = src.get(block + column + b).copied().unwrap_or(0);
        }
    }
    dst
}

/// PSMT4 indices stored for an upload as PSMCT32 (`Gs.UnswizzleT4`), one index per output byte.
pub fn unswizzle4(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut dst = vec![0u8; w * h];
    let (pages_h, pages_v) = (w.div_ceil(128), h.div_ceil(128));
    for y in 0..h {
        for x in 0..w {
            let page = (y / 128) * pages_h + x / 128;
            let page_loc = (page / pages_v) * 32 * h * 2 + (page % pages_v) * 64 * 4;
            let (lx, ly) = (x & 0x7F, y & 0x7F);
            let block = ((lx & !0x1F) >> 1) * h + (ly & !0xF) * 2;
            let swap = (((ly + 2) >> 2) & 1) * 4;
            let pos_y = (((ly & !3) >> 1) + (ly & 1)) & 7;
            let column = pos_y * h * 2 + ((lx + swap) & 7) * 4;
            let p = page_loc + block + column + ((lx >> 3) & 3);
            let b = src.get(p).copied().unwrap_or(0);
            dst[y * w + x] = if (ly >> 1) & 1 != 0 { b >> 4 } else { b & 0xF };
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legal() -> Option<FlashPack> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/legal_en.pck");
        crate::overlay::read(p).ok().map(|d| FlashPack::parse(d).unwrap())
    }

    #[test]
    fn csm1_swaps_the_middle_groups() {
        assert_eq!((csm1(8), csm1(16), csm1(0), csm1(48), csm1(40)), (16, 8, 0, 40, 48));
    }

    /// Against the extracted data when present (`legal_en`, as the .NET FlashPackTests).
    #[test]
    fn legal_pack_reads_like_the_tool() {
        let Some(pack) = legal() else { return };
        assert_eq!(pack.stage, [0.0, 640.0, 0.0, 480.0]);
        assert_eq!(pack.frame_rate, 60.0);
        assert_eq!(pack.characters.len(), 23);
        let frame = pack.frame(pack.base, 0).unwrap();
        assert_eq!(frame[0].kind, 3);
        let p = pack.place(frame[1].address).unwrap();
        assert_eq!((p.depth, p.character), (1, Some(1)));
        let star = pack.bitmap(pack.character(5).unwrap()).unwrap();
        assert_eq!((star.width, star.height), (128, 128));
        let c = ((64 * 128 + 64) * 4) as usize;
        assert!(star.rgba[c] > 200 && star.rgba[c + 1] > 200);
        let logo = pack.bitmap(pack.character(20).unwrap()).unwrap();
        assert_eq!((logo.width, logo.height, logo.rgba[3]), (512, 128, 0));
        // The font's 280-twip page and its swizzled PSMT4 texture.
        let font = pack.character(9).unwrap();
        let page = pack.font_page(font.address, 280).unwrap().unwrap();
        let tex = pack.texture(pack.u32(pack.u32(page).unwrap()).unwrap(), None).unwrap();
        assert_eq!((tex.width, tex.height), (128, 128));
        assert!(tex.rgba.chunks(4).any(|p| p[3] > 200));
    }
}

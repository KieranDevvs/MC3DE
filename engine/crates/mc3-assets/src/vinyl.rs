//! Car vinyls (vinyl.md): `resources/vehicle/decal.pck` (`decal_g.pck` in game mode 5, loaded by FUN_002CADB0 into
//! DAT_006160CC) holds two parallel tables of 2,569 stream records at root +0x0C (clean vinyls) and root +0x08
//! (their damaged variants), indexed by the car's vinyl (car +0x1204). A record is 0x10 bytes: vtable (0x7A2CA8 clean,
//! 0x7AA6E8 damaged), the stream handle's runtime resource pointer, the byte offset in the slot and the handle
//! `pack << 23 | slot` (pack 1 = `decal.ppf`; FUN_0042CC30 loads nothing when bits 23..31 are clear, as for the vinyls
//! without a damaged variant). A streamed resource is a 0x20-byte header (+0x00 the load address of +0x20 that its pointers use,
//! +0x0C its size), then the object at +0x20:
//! - clean (fixup FUN_002CCB10): +0x04 → image (vtable 0x7AA6D8: u16 width +4, u16 height +6, 256 RGBA palette +8,
//!   +0x408 → RLE texels), decoded by FUN_003B2890: a flag byte; when set, an escape byte; then each byte is one
//!   index, and the escape value is followed by a count of further copies of it;
//! - damaged (fixup FUN_00524010): a texture object (u16 width +0, height +2, +0x0C → width × height raw indices,
//!   +0x10 → its own palette); FUN_002C8858 copies only its indices into the car's vinyl texture.

use anyhow::{Context, Result, bail, ensure};

const BASE: u32 = 0x0680_0000 - 0x80;

pub struct VinylPacks {
    pck: Vec<u8>,
    ppf: Vec<u8>,
    slots: Vec<(usize, usize)>,
}

/// A decoded vinyl image: palette indices (row-major) and a 256-entry RGBA palette (alpha 0..128, PS2 scale).
#[derive(Clone, Debug)]
pub struct VinylImage {
    pub width: usize,
    pub height: usize,
    pub indices: Vec<u8>,
    pub palette: Vec<[u8; 4]>,
}

fn u32_at(b: &[u8], o: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(b.get(o..o + 4).context("read past the end")?.try_into()?))
}
fn u16_at(b: &[u8], o: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(b.get(o..o + 2).context("read past the end")?.try_into()?) as usize)
}

impl VinylPacks {
    pub fn new(pck: Vec<u8>, ppf: Vec<u8>) -> Result<VinylPacks> {
        ensure!(ppf.get(0..4) == Some(b"pf05"), "decal.ppf is not a pf05 pack");
        let n = u32_at(&ppf, 4)? as usize;
        let slots = (0..n)
            .map(|i| {
                let e = u32_at(&ppf, 12 + i * 4)? as usize;
                Ok(((e & 0x7FFFF) * 2048, (e >> 20) * 2048))
            })
            .collect::<Result<_>>()?;
        Ok(VinylPacks { pck, ppf, slots })
    }

    fn table(&self, field: usize) -> Result<(usize, usize)> {
        let arr = (u32_at(&self.pck, 0x80 + field)? - BASE) as usize;
        Ok(((u32_at(&self.pck, arr)? - BASE) as usize, u16_at(&self.pck, arr + 4)?))
    }

    /// Number of vinyls (the clean table's count).
    pub fn count(&self) -> Result<usize> {
        Ok(self.table(0x0C)?.1)
    }

    /// The streamed resource of record `index` in the table at root `field` (None for an empty handle).
    fn resource(&self, field: usize, index: usize) -> Result<Option<&[u8]>> {
        let (data, count) = self.table(field)?;
        ensure!(index < count, "vinyl {index} out of range ({count})");
        let rec = (u32_at(&self.pck, data + index * 4)? - BASE) as usize;
        let (off, handle) = (u32_at(&self.pck, rec + 8)? as usize, u32_at(&self.pck, rec + 12)? as usize);
        if handle & 0xFF80_0000 == 0 {
            return Ok(None);
        }
        let &(start, len) = self.slots.get(handle & 0xFFFFF).context("bad slot")?;
        let slot = self.ppf.get(start..start + len).context("slot past the end")?;
        let size = u32_at(slot, off + 12)? as usize;
        slot.get(off..off + size).context("resource past the slot end").map(Some)
    }

    /// The clean vinyl `index` (root +0x0C).
    pub fn clean(&self, index: usize) -> Result<Option<VinylImage>> {
        let Some(res) = self.resource(0x0C, index)? else { return Ok(None) };
        let base = u32_at(res, 0)?;
        let at = |p: u32| -> Result<usize> { Ok((p.checked_sub(base).context("bad pointer")? + 0x20) as usize) };
        let img = at(u32_at(res, 0x24)?)?;
        if u32_at(res, img)? != 0x007A_A6D8 {
            bail!("vinyl {index}: not an image object");
        }
        let (width, height) = (u16_at(res, img + 4)?, u16_at(res, img + 6)?);
        let palette = palette(res, img + 8)?;
        // An empty image (0 x 0, no texel pointer) decodes to nothing (FUN_003B2890 returns early).
        let texels = u32_at(res, img + 0x408)?;
        if texels == 0 {
            return Ok(Some(VinylImage { width: 0, height: 0, indices: Vec::new(), palette }));
        }
        let mut o = at(texels)?;
        // FUN_003B2890. Like the game, a stream that ends before the image does reads on into the bytes after it
        // (zeros past the resource).
        let byte = |o: usize| res.get(o).copied().unwrap_or(0);
        let escape = if byte(o) != 0 { o += 2; Some(byte(o - 1)) } else { o += 1; None };
        let mut indices = Vec::with_capacity(width * height);
        let mut run = 0u32;
        while indices.len() < width * height {
            if run == 0 {
                let b = byte(o);
                o += 1;
                indices.push(b);
                if Some(b) == escape {
                    run = byte(o) as u32;
                    o += 1;
                }
            } else {
                run -= 1;
                indices.push(escape.unwrap_or(0));
            }
        }
        Ok(Some(VinylImage { width, height, indices, palette }))
    }

    /// The damaged variant of vinyl `index` (root +0x08).
    pub fn damaged(&self, index: usize) -> Result<Option<VinylImage>> {
        let Some(res) = self.resource(0x08, index)? else { return Ok(None) };
        let base = u32_at(res, 0)?;
        let at = |p: u32| -> Result<usize> { Ok((p.checked_sub(base).context("bad pointer")? + 0x20) as usize) };
        let (width, height) = (u16_at(res, 0x20)?, u16_at(res, 0x22)?);
        let texels = at(u32_at(res, 0x2C)?)?;
        let indices = res.get(texels..texels + width * height).context("texels past the end")?.to_vec();
        let palette = palette(res, at(u32_at(res, 0x30)?)?)?;
        Ok(Some(VinylImage { width, height, indices, palette }))
    }
}

fn palette(res: &[u8], o: usize) -> Result<Vec<[u8; 4]>> {
    let p = res.get(o..o + 0x400).context("palette past the end")?;
    Ok(p.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect())
}

impl VinylImage {
    /// RGBA8 with the PS2 alpha (0..128) scaled to 0..255.
    pub fn rgba(&self) -> Vec<u8> {
        self.indices
            .iter()
            .flat_map(|&i| {
                let c = self.palette[i as usize];
                [c[0], c[1], c[2], (c[3] as u32 * 255 / 128).min(255) as u8]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packs() -> Option<VinylPacks> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/vehicle");
        let pck = std::fs::read(dir.join("decal.pck")).ok()?;
        let ppf = std::fs::read(dir.join("decal.ppf")).ok()?;
        Some(VinylPacks::new(pck, ppf).unwrap())
    }

    #[test]
    fn every_vinyl_and_its_damaged_variant_decode() {
        let Some(p) = packs() else { return };
        let n = p.count().unwrap();
        assert_eq!(n, 2569);
        let (mut clean, mut damaged) = (0, 0);
        for i in 0..n {
            let c = p.clean(i).unwrap_or_else(|e| panic!("clean {i}: {e:#}"));
            let d = p.damaged(i).unwrap_or_else(|e| panic!("damaged {i}: {e:#}"));
            if let Some(c) = &c {
                clean += 1;
                assert!(matches!(c.width, 0 | 128 | 256), "vinyl {i}: {}", c.width);
                if let Some(d) = &d
                    && c.width > 0
                {
                    assert_eq!((c.width, c.height), (d.width, d.height), "vinyl {i}");
                }
            }
            damaged += d.is_some() as usize;
        }
        println!("{clean} clean, {damaged} damaged of {n}");
        assert_eq!(clean, n);
    }
}

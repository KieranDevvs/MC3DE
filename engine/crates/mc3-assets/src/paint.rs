//! Car paint (customisation.md "Paint values"): the `mcCarPaintJob` tunes of `resources/vehicle/decal.pck`
//! (vtable 0x7A2CE8, 0x48 bytes), the car's choice from its `.carcfg`, and the 256 × 256 paint map the carpaint
//! shader samples (FUN_002CE830 without the reflected city lights).
//!
//! Job layout: +0x04 name, +0x18 `m_numGradients`, +0x1C → 8 × { `m_startPos` i32, `m_color` vec3 } (stride 0x10),
//! +0x20 `m_paintType`, +0x24 `m_metallicPaintHilightScale`, +0x28 `m_gradientHighlightSize`, +0x2C
//! `m_paintColor1`, +0x38 `m_mShift`, +0x44 / +0x45 `m_additiveHilight` / `m_additivePaint`. Root +0x48..+0x5C point
//! at the six job arrays by `PaintType`, root +0x60..+0x74 their counts (FUN_002CC4A0 / FUN_002CBA10).

use crate::vinyl::{VinylPacks, color_wheel};
use anyhow::{Context, Result, ensure};

const BASE: u32 = 0x0680_0000 - 0x80;
pub const PAINT_JOB_VTABLE: u32 = 0x007A_2CE8;
/// The paint map's size (DAT_00616224 / DAT_00616228, FUN_002CD0E0).
pub const MAP_SIZE: usize = 256;
/// The base ramp image's size (FUN_00523138(64, 64, 5, 0), FUN_002F6E80).
pub const RAMP_SIZE: usize = 64;
/// The paint-type table's sprite inset (0x6BE8E0 +0x18 per type, filled by FUN_002CBA38).
pub const INSET: [i32; 6] = [96, 26, 96, 26, 52, 0];

#[derive(Clone, Debug, PartialEq)]
pub struct PaintJob {
    pub name: String,
    /// (`m_startPos`, `m_color`) for `m_numGradients` stops.
    pub gradients: Vec<(i32, [f32; 3])>,
    pub paint_type: i32,
    pub hilight_scale: f32,
    pub highlight_size: i32,
    pub color1: [f32; 3],
    pub m_shift: [f32; 3],
    pub additive_hilight: bool,
    pub additive_paint: bool,
}

impl Default for PaintJob {
    /// The constructor FUN_002CBA38's values.
    fn default() -> PaintJob {
        PaintJob {
            name: String::new(),
            gradients: vec![(0, [0.0; 3]); 3],
            paint_type: 0,
            hilight_scale: 1.25,
            highlight_size: 8,
            color1: [0.3, 0.0, 0.0],
            m_shift: [0.0; 3],
            additive_hilight: false,
            additive_paint: true,
        }
    }
}

fn u32_at(b: &[u8], o: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(b.get(o..o + 4).context("read past the end")?.try_into()?))
}
fn f32_at(b: &[u8], o: usize) -> Result<f32> {
    Ok(f32::from_bits(u32_at(b, o)?))
}
fn vec3(b: &[u8], o: usize) -> Result<[f32; 3]> {
    Ok([f32_at(b, o)?, f32_at(b, o + 4)?, f32_at(b, o + 8)?])
}

impl PaintJob {
    fn read(pck: &[u8], o: usize) -> Result<PaintJob> {
        ensure!(u32_at(pck, o)? == PAINT_JOB_VTABLE, "not a paint job at {o:#x}");
        let name_at = (u32_at(pck, o + 4)? - BASE) as usize;
        let t = pck.get(name_at..).context("name past the end")?;
        let name = String::from_utf8_lossy(&t[..t.iter().position(|&c| c == 0).context("unterminated name")?]).into_owned();
        let n = u32_at(pck, o + 0x18)? as usize;
        ensure!(n <= 8, "{name}: {n} gradients");
        let stops = (u32_at(pck, o + 0x1C)? - BASE) as usize;
        let gradients = (0..n).map(|k| Ok((u32_at(pck, stops + k * 16)? as i32, vec3(pck, stops + k * 16 + 4)?))).collect::<Result<_>>()?;
        Ok(PaintJob {
            name,
            gradients,
            paint_type: u32_at(pck, o + 0x20)? as i32,
            hilight_scale: f32_at(pck, o + 0x24)?,
            highlight_size: u32_at(pck, o + 0x28)? as i32,
            color1: vec3(pck, o + 0x2C)?,
            m_shift: vec3(pck, o + 0x38)?,
            additive_hilight: pck[o + 0x44] != 0,
            additive_paint: pck[o + 0x45] != 0,
        })
    }

    /// The six preset groups (root +0x48 + 4·type, counts at root +0x60 + 4·type).
    pub fn groups(packs: &VinylPacks) -> Result<Vec<Vec<PaintJob>>> {
        let pck = packs.pck();
        (0..6)
            .map(|t| {
                let arr = (u32_at(pck, 0x80 + 0x48 + t * 4)? - BASE) as usize;
                let n = u32_at(pck, 0x80 + 0x60 + t * 4)? as usize;
                (0..n).map(|k| PaintJob::read(pck, arr + k * 0x48)).collect()
            })
            .collect()
    }

    /// The car's paint from its `.carcfg` (0x2C6BF0..0x2C6D90 and FUN_002C8C90): `PaintType` (+0x3B) and
    /// `PaintPreset` (+0x3C) pick `groups[type][preset]` (both clamped); preset 255 (−1) is custom: the constructor
    /// defaults with `m_paintType` = type, `m_paintColor1` = the colour wheel (FUN_00326D88 with value −1) at
    /// (`PaintColorX0`, `Y0`); type 2 takes `NumGradients` stops, stop k at `ColorShift<k>` with colour
    /// wheel(`PaintColorX<k>`, `Y<k>`, −1); type 3's `m_mShift` = wheel(`X1`, `Y1`, −1); type 1's highlight scale =
    /// `PaintColorA0` / 80.
    pub fn from_carcfg(cfg: &crate::tune::Tune, groups: &[Vec<PaintJob>]) -> Result<PaintJob> {
        let int = |k: &str| cfg.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let ptype = int("PaintType");
        let preset = int("PaintPreset") as u8 as i8;
        if preset != -1 {
            let t = ptype.clamp(0, 6) as usize;
            let group = groups.get(t).context("paint type out of range")?;
            ensure!(!group.is_empty(), "empty paint group {t}");
            return Ok(group[(preset as i32).clamp(0, group.len() as i32 - 1) as usize].clone());
        }
        let wheel = |x: &str, y: &str| color_wheel(int(x) as f32, int(y) as f32, -1.0, false);
        let mut job = PaintJob { paint_type: ptype, color1: wheel("PaintColorX0", "PaintColorY0"), ..PaintJob::default() };
        match ptype {
            // 0x2C6C70..0x2C6CFC.
            2 => {
                job.gradients = (0..int("NumGradients").clamp(0, 5))
                    .map(|k| (int(&format!("ColorShift{k}")), wheel(&format!("PaintColorX{k}"), &format!("PaintColorY{k}"))))
                    .collect()
            }
            3 => job.m_shift = wheel("PaintColorX1", "PaintColorY1"),
            1 => job.hilight_scale = int("PaintColorA0") as f32 / 80.0,
            _ => {}
        }
        Ok(job)
    }

    /// FUN_002CC2A0: the gradient stops (start index, colour).
    pub fn stops(&self) -> Vec<(i32, [f32; 3])> {
        let cap = |c: [f32; 3]| c.map(|x| if x > 1.0 { 1.0 } else { x });
        match self.paint_type {
            0 | 5 => vec![(0, self.color1.map(|x| x * 0.85)), (255, self.color1)],
            1 | 4 => {
                let [r, g, b] = self.color1;
                let l = r * r + g * g + b * b;
                let k = if l > 0.0 { 1.0 / l.sqrt() } else { 0.0 };
                vec![(0, cap([r * k * self.hilight_scale, g * k * self.hilight_scale, b * k * self.hilight_scale])), (255, self.color1)]
            }
            2 => self.gradients.clone(),
            3 => vec![(0, cap(self.m_shift)), (255, self.color1)],
            _ => Vec::new(),
        }
    }

    /// FUN_002CD530: the base image's 256-entry palette (RGBA, PS2 alpha 0..128).
    pub fn palette(&self) -> Vec<[u8; 4]> {
        let stops = self.stops();
        (0..256)
            .map(|i| {
                // FUN_002CD2C0: the first stop k with start_k <= i <= start_k+1.
                let Some(k) = (0..stops.len().saturating_sub(1)).find(|&k| stops[k].0 <= i && i <= stops[k + 1].0) else {
                    return [0, 0xFF, 0xFF, 0x80];
                };
                let ((s0, c0), (s1, c1)) = (stops[k], stops[k + 1]);
                let t = (i as f32 / 255.0 - s0 as f32 * 0.003_906_25) * (1.0 / ((s1 - s0) as f32 * 0.003_906_25));
                let ch = |j: usize| ((c0[j] + (c1[j] - c0[j]) * t).min(1.0).max(0.0) * 255.0) as i32 as u8;
                [ch(0), ch(1), ch(2), ((1.0 - i as f32 / 255.0) * 128.0) as i32 as u8]
            })
            .collect()
    }
}

/// FUN_002CD360: the 64 × 64 radial ramp of palette indices (0 at the centre, 255 at the rim and beyond).
pub fn ramp() -> Vec<u8> {
    let h = (RAMP_SIZE / 2) as i32;
    let mut out = vec![0u8; RAMP_SIZE * RAMP_SIZE];
    for y in 0..RAMP_SIZE as i32 {
        for x in 0..RAMP_SIZE as i32 {
            let (fx, fy) = ((h - x).abs() as f32 / h as f32, (h - y).abs() as f32 / h as f32);
            let r = (fx * fx + fy * fy).max(0.0).sqrt().clamp(0.0, 1.0);
            out[(y * RAMP_SIZE as i32 + x) as usize] = (r * 255.0) as i32 as u8;
        }
    }
    out
}

/// GS modulate of a texel channel by a vertex channel (1 = 0x80).
fn modulate(t: f32, v: u8) -> f32 {
    (t * v as f32 / 128.0).min(255.0)
}

/// The paint map (FUN_002CE830 steps 2–4, customisation.md "Resolved"): RGBA8 in PS2 units (alpha 0x80 = 1).
/// Step 3 fills every pixel with the ramp's texel (0, 0) × 0x7F; step 4 draws the ramp as a centred sprite (inset
/// from the paint type, UVs over the whole image, bilinear: TEX1 MMAG = 1) with vertex colour (0x7F, 0x7F, 0x7F, 0x40),
/// normal blend (Cs − Cd)·As + Cd (additive Cs·As + Cd with `m_additiveHilight`). The reflected city lights
/// (FUN_002CDE70, additive) are not included. The alpha is step 2's 0x80 everywhere: FBMSK(1, 0) (0x2CEBAC) masks it
/// for step 3, step 4 and the lights (GU-126).
pub fn paint_map(job: &PaintJob) -> Vec<u8> {
    let pal = job.palette();
    let img = ramp();
    let n = MAP_SIZE;
    let corner = pal[img[0] as usize];
    let mut out = Vec::with_capacity(n * n * 4);
    for _ in 0..n * n {
        out.extend_from_slice(&[modulate(corner[0] as f32, 0x7F) as u8, modulate(corner[1] as f32, 0x7F) as u8, modulate(corner[2] as f32, 0x7F) as u8, 0x80]);
    }
    let inset = INSET.get(job.paint_type as usize).copied().unwrap_or(0);
    let x0 = n as i32 / 2 - 2 * inset;
    let x1 = n as i32 - x0;
    if x1 <= x0 {
        return out;
    }
    let texel = |x: i32, y: i32| pal[img[(y.clamp(0, 63) * 64 + x.clamp(0, 63)) as usize] as usize].map(|c| c as f32);
    for py in x0.max(0)..x1.min(n as i32) {
        for px in x0.max(0)..x1.min(n as i32) {
            // Pixel centre → texel space, bilinear between texel centres.
            let u = (px - x0) as f32 + 0.5;
            let v = (py - x0) as f32 + 0.5;
            let (u, v) = (u * 64.0 / (x1 - x0) as f32 - 0.5, v * 64.0 / (x1 - x0) as f32 - 0.5);
            let (iu, iv) = (u.floor() as i32, v.floor() as i32);
            let (fu, fv) = (u - iu as f32, v - iv as f32);
            let (a, b, c, d) = (texel(iu, iv), texel(iu + 1, iv), texel(iu, iv + 1), texel(iu + 1, iv + 1));
            let t: [f32; 4] = std::array::from_fn(|k| (a[k] * (1.0 - fu) + b[k] * fu) * (1.0 - fv) + (c[k] * (1.0 - fu) + d[k] * fu) * fv);
            let cs = [modulate(t[0], 0x7F), modulate(t[1], 0x7F), modulate(t[2], 0x7F)];
            let a_s = modulate(t[3], 0x40) / 128.0;
            let o = (py as usize * n + px as usize) * 4;
            for k in 0..3 {
                let cd = out[o + k] as f32;
                let r = if job.additive_hilight { cs[k] * a_s + cd } else { (cs[k] - cd) * a_s + cd };
                out[o + k] = r.clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// The paint-type table's spot size and intensity (0x6BE8E0 +0x10 / +0x14, FUN_002CBA38), copied to the paint
/// renderer's +8 / +0xC.
pub const SPOT: [(f32, f32); 6] = [(2.75, 1.0), (1.375, 1.0), (2.0, 1.0), (1.375, 1.0), (2.0, 0.5), (2.0, 0.2)];

/// The paint-type table's first four floats (0x6BE8E0 +0x00..+0x0C per type, FUN_002CBA38; read from the gu128_onoff
/// save's EE memory: types 0..3 (0.44, 0.55, 2, 1.35), 4 (0.44, 0, 0.024, 1), 5 (0.44, 0.15, 0.725, 1)).
pub const CARPAINT_ROWS: [[f32; 4]; 6] = [
    [0.44, 0.55, 2.0, 1.35],
    [0.44, 0.55, 2.0, 1.35],
    [0.44, 0.55, 2.0, 1.35],
    [0.44, 0.55, 2.0, 1.35],
    [0.44, 0.0, 0.024, 1.0],
    [0.44, 0.15, 0.725, 1.0],
];

/// The carpaint class's parameters (CarPaintEnvScale, FresnelMin, FresnelMax, FresnelScale; VU mem 53) for a paint
/// type (GU-126). Each frame the car update FUN_002FC880 (0x2FCA74..0x2FCA94) passes the row 0x6BE8E0 + 0x20 · car
/// config +0x124C (the job's `m_paintType`) to FUN_002F78C8, which writes row[0], row[1] · 0.5, row[2] · 0.5 and row[3] ·
/// 0.5 into the car's parameter array through the model's slots +0x18..+0x1E, over the registry defaults (0, 0.2, 0.9,
/// 0.99) that every pack holds. The gu128_onoff save's player Jetta (paint type 1) uploads mem 53 = (0.44, 0.275, 1,
/// 0.675) with each carpaint batch (UNPACK 0x6C014035), which identifies the four slots. None for a type past the table.
pub fn carpaint_params(paint_type: i32) -> Option<[f32; 4]> {
    let r = CARPAINT_ROWS.get(usize::try_from(paint_type).ok()?)?;
    Some([r[0], r[1] * 0.5, r[2] * 0.5, r[3] * 0.5])
}

/// The largest number of lights one car's paint map takes: FUN_00258B90's ten and FUN_002CD848's one.
pub const MAX_LIGHTS: usize = 11;

/// The paint map's textures in a car's scene: the map without lights and the ramp (the inputs), then what the renderer
/// draws each frame: the map with its lights (`lit`, the carpaint's) and that with the environment map laid over it
/// (`trim`, FUN_00303880, for the materials of the draw sweeps from 3 on).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintTextures {
    pub base: usize,
    pub ramp: usize,
    pub lit: usize,
    pub trim: usize,
}

/// A car's paint: its job, the paint map without lights and its textures.
#[derive(Clone, Debug)]
pub struct CarPaint {
    pub job: PaintJob,
    pub map: Vec<u8>,
    pub textures: PaintTextures,
    /// The base and ramp textures are behind the job (the paint shop's previews).
    pub dirty: std::cell::Cell<bool>,
}

impl CarPaint {
    pub fn set(&mut self, job: &PaintJob) {
        self.job = job.clone();
        self.map = paint_map(job);
        self.dirty.set(true);
    }

    pub fn base_rgba(&self) -> Vec<u8> {
        self.map.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2], 255]).collect()
    }
}

/// The lights' 64 × 64 sprite: the ramp through the job's palette (alpha 0x80 = 1).
pub fn ramp_rgba(job: &PaintJob) -> Vec<u8> {
    let pal = job.palette();
    ramp().iter().flat_map(|&i| pal[i as usize]).collect()
}

/// One reflected city light in the paint map (FUN_002CDE70): a quad centred at `centre` in the paint camera's
/// −1..1 space with half size `half`, vertex alpha `alpha` (0x80 = 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintLight {
    pub centre: [f32; 2],
    pub half: f32,
    pub alpha: u8,
    /// Vertex colour (0x80 = 1).
    pub color: [u8; 3],
}

/// The spot's centre for a unit half-way vector `h` (already normalised): the frame of FUN_002410D8(car − camera).
fn spot_frame(car: glam::Vec3, camera: glam::Vec3) -> (glam::Vec3, glam::Vec3, glam::Vec3) {
    let z = -(car - camera).normalize_or_zero();
    let x = if z.x == 0.0 && z.z == 0.0 { glam::Vec3::new(-z.y, 0.0, 0.0) } else { glam::Vec3::new(z.z, 0.0, -z.x).normalize_or_zero() };
    (x, z.cross(x), z)
}

/// FUN_002CD848: the spot of a light travelling along `dir` (the car draw FUN_002FD818's one record, 0x2FE0A0..0x2FE13C:
/// the garage rig's slot 1, the sun, or at midnight the strongest headlight) with `color`. h = normalize(normalize(camera −
/// car) − dir); the centre is `light_spot`'s but with 1 − h·z in place of 1 − |h·z|, and nothing fades: the alpha is
/// renderer +0xC, the vertex colour each channel's byte halved.
pub fn direction_spot(job: &PaintJob, car: glam::Vec3, dir: glam::Vec3, color: glam::Vec3, camera: glam::Vec3) -> PaintLight {
    let (size, intensity) = SPOT.get(job.paint_type as usize).copied().unwrap_or((1.0, 1.0));
    let h = ((camera - car).normalize_or_zero() - dir).normalize_or_zero();
    let (x, y, z) = spot_frame(car, camera);
    let hp = glam::Vec3::new(h.dot(x), h.dot(y), h.dot(z)).normalize_or_zero();
    let centre = [-hp.x * (1.0 - h.dot(x).abs()) * 2.0, hp.y * (1.0 - h.dot(z)) * 2.0];
    PaintLight {
        centre,
        half: size * 0.3,
        alpha: ((((intensity * 255.0) as i32 & 0xFF) + 1) >> 1) as u8,
        color: color.to_array().map(|c| ((c * 255.0) as i32 & 0xFF) as u8 >> 1),
    }
}

/// FUN_002CDE70: the spot of the light at `light` on the car at `car` seen from `camera`. With l = normalize(light −
/// car), c = normalize(camera − car) and h = normalize(l + c), the frame of FUN_002410D8(car − camera) (z = −normalize
/// of it, x = normalize(z.z, 0, −z.x), y = z × x) gives h' = normalize(h·x, h·y, h·z) and the centre
/// (−h'.x·(1 − |h·x|)·2, h'.y·(1 − |h·z|)·2); half size = renderer +8 × 0.3, alpha = renderer +0xC × (1 −
/// clamp(|car − light| / 25, 0, 1)) as ((a·255) + 1) >> 1.
pub fn light_spot(job: &PaintJob, car: glam::Vec3, light: glam::Vec3, camera: glam::Vec3) -> PaintLight {
    let (size, intensity) = SPOT.get(job.paint_type as usize).copied().unwrap_or((1.0, 1.0));
    let h = ((light - car).normalize_or_zero() + (camera - car).normalize_or_zero()).normalize_or_zero();
    let (x, y, z) = spot_frame(car, camera);
    let hp = glam::Vec3::new(h.dot(x), h.dot(y), h.dot(z)).normalize_or_zero();
    let centre = [-hp.x * (1.0 - h.dot(x).abs()) * 2.0, hp.y * (1.0 - h.dot(z).abs()) * 2.0];
    let fade = (car.distance(light) / 25.0).clamp(0.0, 1.0);
    let a = intensity * (1.0 - fade);
    PaintLight { centre, half: size * 0.3, alpha: ((((a * 255.0) as i32 & 0xFF) + 1) >> 1) as u8, color: [0x7F; 3] }
}

/// Draws the spots into a paint map (FUN_002CE570's light loop): each quad samples the ramp image with UVs running
/// 1 → 0 across it (bilinear), vertex colour (0x7F, 0x7F, 0x7F, alpha), blended additively (Cs·As + Cd) with
/// `m_additivePaint`, else normally. The paint camera (FUN_00530F30 viewport, FUN_00531418 orthographic −1..1, x and y
/// rows negated at 0x2CE970) maps X, Y to pixel x = (1 − X) / 2 · 256, y = (1 + Y) / 2 · 256 (GU-41).
pub fn add_lights(map: &mut [u8], job: &PaintJob, spots: &[PaintLight]) {
    let pal = job.palette();
    let img = ramp();
    let n = MAP_SIZE as f32;
    let texel = |x: i32, y: i32| pal[img[(y.clamp(0, 63) * 64 + x.clamp(0, 63)) as usize] as usize].map(|c| c as f32);
    for s in spots {
        if s.alpha == 0 || s.half <= 0.0 {
            continue;
        }
        let [cx, cy] = s.centre;
        // X = 1 − 2 (px + 0.5) / n, Y = 2 (py + 0.5) / n − 1.
        let px0 = (((1.0 - (cx + s.half)) / 2.0 * n).floor() as i32).max(0);
        let px1 = (((1.0 - (cx - s.half)) / 2.0 * n).ceil() as i32).min(MAP_SIZE as i32);
        let py0 = (((1.0 + (cy - s.half)) / 2.0 * n).floor() as i32).max(0);
        let py1 = (((1.0 + (cy + s.half)) / 2.0 * n).ceil() as i32).min(MAP_SIZE as i32);
        for py in py0..py1 {
            for px in px0..px1 {
                let x = 1.0 - 2.0 * (px as f32 + 0.5) / n;
                let y = 2.0 * (py as f32 + 0.5) / n - 1.0;
                let u = (cx + s.half - x) / (2.0 * s.half);
                let v = (cy + s.half - y) / (2.0 * s.half);
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                    continue;
                }
                let (u, v) = (u * 64.0 - 0.5, v * 64.0 - 0.5);
                let (iu, iv) = (u.floor() as i32, v.floor() as i32);
                let (fu, fv) = (u - iu as f32, v - iv as f32);
                let (a, b, c, d) = (texel(iu, iv), texel(iu + 1, iv), texel(iu, iv + 1), texel(iu + 1, iv + 1));
                let t: [f32; 4] = std::array::from_fn(|k| (a[k] * (1.0 - fu) + b[k] * fu) * (1.0 - fv) + (c[k] * (1.0 - fu) + d[k] * fu) * fv);
                let a_s = modulate(t[3], s.alpha) / 128.0;
                let o = (py as usize * MAP_SIZE + px as usize) * 4;
                for k in 0..3 {
                    let cs = modulate(t[k], s.color[k]);
                    let cd = map[o + k] as f32;
                    let r = if job.additive_paint { cs * a_s + cd } else { (cs - cd) * a_s + cd };
                    map[o + k] = r.clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carpaint_params_halve_the_rows_fresnel_terms() {
        // The gu128_onoff save: the player's Jetta, paint type 1, uploads mem 53 = (0.44, 0.275, 1.0, 0.675).
        assert_eq!(carpaint_params(1), Some([0.44, 0.275, 1.0, 0.675]));
        assert_eq!(carpaint_params(4), Some([0.44, 0.0, 0.012, 0.5]));
        assert_eq!(carpaint_params(5), Some([0.44, 0.075, 0.3625, 0.5]));
        assert_eq!(carpaint_params(6), None);
        assert_eq!(carpaint_params(-1), None);
    }

    fn packs() -> Option<VinylPacks> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/vehicle");
        Some(VinylPacks::new(crate::overlay::read(dir.join("decal.pck")).ok()?, crate::overlay::read(dir.join("decal.ppf")).ok()?).unwrap())
    }

    #[test]
    fn a_direction_spot_faces_the_light() {
        use glam::Vec3;
        let (job, car, camera) = (PaintJob::default(), Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0));
        // A light travelling away from the camera: h is the view line, so the spot is in the middle.
        let s = direction_spot(&job, car, Vec3::NEG_Z, Vec3::ONE, camera);
        assert!(s.centre[0].abs() < 1e-6 && s.centre[1].abs() < 1e-6, "{:?}", s.centre);
        assert_eq!(s.color, [127; 3]);
        // From above it leaves the middle along y only.
        let up = direction_spot(&job, car, Vec3::NEG_Y, Vec3::splat(0.5), camera);
        assert!(up.centre[0].abs() < 1e-6 && 0.0 < up.centre[1].abs(), "{:?}", up.centre);
        assert_eq!(up.color, [63; 3]);
    }

    #[test]
    fn light_spots_fade_and_brighten() {
        let job = PaintJob { paint_type: 1, ..PaintJob::default() };
        let car = glam::Vec3::ZERO;
        let cam = glam::Vec3::new(0.0, 0.0, 10.0);
        // A light straight above: the half-vector leans up, so the spot sits above the centre.
        let s = light_spot(&job, car, glam::Vec3::new(0.0, 10.0, 0.0), cam);
        assert!(s.centre[1] > 0.0 && s.centre[0].abs() < 1e-5, "{s:?}");
        assert_eq!(s.half, 1.375 * 0.3);
        assert_eq!(s.alpha, ((((1.0 - 10.0 / 25.0) * 255.0) as i32 + 1) >> 1) as u8);
        // Beyond 25 m nothing is added.
        assert_eq!(light_spot(&job, car, glam::Vec3::new(0.0, 30.0, 0.0), cam).alpha, 0);
        let mut map = paint_map(&job);
        let before = map.clone();
        add_lights(&mut map, &job, &[PaintLight { centre: [0.0, 0.0], half: 0.4, alpha: 64, color: [0x7F; 3] }]);
        let c = (128 * 256 + 128) * 4;
        assert!(map[c] > before[c]);
        assert_eq!(&map[..4], &before[..4]);
    }

    #[test]
    fn paint_groups_read() {
        let Some(p) = packs() else { return };
        let g = PaintJob::groups(&p).unwrap();
        assert_eq!(g.iter().map(|g| g.len()).collect::<Vec<_>>(), [16, 22, 7, 7, 12, 12]);
        let yellow = g.iter().flatten().find(|j| j.name == "yellowgloss").unwrap();
        assert_eq!(yellow.paint_type, 0);
        assert!((yellow.color1[0] - 0.355).abs() < 1e-3);
        assert!(g.iter().flatten().all(|j| j.additive_paint));
        let additive: Vec<_> = g.iter().flatten().filter(|j| j.additive_hilight).map(|j| j.name.as_str()).collect();
        assert_eq!(additive, ["redgreenpearl", "tealorangeprl"]);
    }

    #[test]
    fn stock_350z_paint_is_a_metallic_preset() {
        let Some(p) = packs() else { return };
        let g = PaintJob::groups(&p).unwrap();
        let cfg = crate::tune::Tune::parse("type: a\nCarCfg {\n  PaintType 1 \n  PaintPreset 4 \n}\n");
        let job = PaintJob::from_carcfg(&cfg, &g).unwrap();
        assert_eq!(job, g[1][4]);
        let custom = PaintJob::from_carcfg(&crate::tune::Tune::parse("type: a\nCarCfg {\n  PaintType 1 \n  PaintPreset 255 \n  PaintColorA0 100 \n}\n"), &g).unwrap();
        assert_eq!((custom.paint_type, custom.hilight_scale), (1, 1.25));
    }

    #[test]
    fn stock_jetta_paint_matches_pcsx2() {
        // vp_jetta_03.carcfg: PaintType 1, PaintPreset 17. PCSX2 (rival_icons state, in race) holds the player's
        // job at configuration object +0x122C with `m_paintColor1` (+0x2C) = (0.05, 0.0078, 0.0078) (GU-128).
        let Some(p) = packs() else { return };
        let g = PaintJob::groups(&p).unwrap();
        let cfg = crate::tune::Tune::parse("type: a\nCarCfg {\n  PaintType 1 \n  PaintPreset 17 \n}\n");
        let job = PaintJob::from_carcfg(&cfg, &g).unwrap();
        assert_eq!(job.paint_type, 1);
        for (a, b) in job.color1.iter().zip([0.05, 0.0078, 0.0078]) {
            assert!((a - b).abs() < 1e-4, "{:?}", job.color1);
        }
    }

    #[test]
    fn palette_ramps_from_stop_0_to_paint_colour() {
        let job = PaintJob { color1: [1.0, 0.5, 0.0], ..PaintJob::default() };
        let p = job.palette();
        assert_eq!(p[0], [216, 108, 0, 128]);
        assert_eq!(p[255], [255, 127, 0, 0]);
        // Enamel draws no sprite: the map is the flat paint colour × 0x7F / 0x80.
        let m = paint_map(&PaintJob { paint_type: 5, ..job.clone() });
        assert_eq!(&m[..4], &[253, 126, 0, 128]);
        assert_eq!(&m[(128 * 256 + 128) * 4..][..4], &[253, 126, 0, 128]);
        // Gloss: the centre blends half of stop 0's colour in.
        let g = paint_map(&job);
        assert!(g[(128 * 256 + 128) * 4] < 253 && g[(128 * 256 + 128) * 4] > 220, "{:?}", &g[(128 * 256 + 128) * 4..][..4]);
        assert_eq!(ramp()[0], 255);
        assert_eq!(ramp()[32 * 64 + 32], 0);
    }

    #[test]
    fn paint_map_alpha_stays_0x80_under_the_sprites_and_lights() {
        // FUN_002CE830 writes alpha 0x80 alone (FBMSK(0, 1) at 0x2CEB6C), then FBMSK(1, 0) at 0x2CEBAC keeps it through
        // the fill, the centred ramp sprite and the lights (no other FBMSK writer in 0x2C0000..0x2D0000), so
        // carpaint's pass 1 reads As = 0x80 everywhere (GU-126).
        for paint_type in 0..6 {
            let job = PaintJob { paint_type, color1: [0.2, 0.6, 0.9], additive_hilight: paint_type == 2, ..PaintJob::default() };
            let mut map = paint_map(&job);
            add_lights(&mut map, &job, &[PaintLight { centre: [0.1, -0.2], half: 0.5, alpha: 0x80, color: [0x7F; 3] }]);
            assert!(map.chunks(4).all(|p| p[3] == 0x80), "type {paint_type}");
        }
    }
}

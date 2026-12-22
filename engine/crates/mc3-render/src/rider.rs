//! The rider shader classes' draws (F-19; vu1.md "`skinned_fresnel` (program 9) and the rider shader classes"): what
//! each class draw (FUN_003BF3D0 …) sets before FUN_002B26E8 draws the batch's passes, resolved into the parameters of
//! the one fragment that folds both passes (scene.wgsl, flags bit 27).

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use mc3_assets::RiderPasses;

/// A resolved rider material: the passes' mem 42, mem 53, the reflection's texture-matrix scale and the blend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiderShade {
    /// Pass 1's mem 42 in PS2 units (rgb × 1 under `modulate2x`, else × 128 / 255; 1 = 0x80), alpha / 128.
    pub first: [f32; 4],
    /// Pass 2's mem 42, the same units; for `cloth_detailmap` the base renderer's (rig-lit) colour.
    pub second: [f32; 4],
    /// Pass 2's alpha byte (mem 42.w), which program 9 multiplies by F before `ftoi0`.
    pub second_alpha_byte: f32,
    /// Mem 53 (FUN_003B5FF0): the texgen's clip-xy factor, then F's min, max and scale.
    pub mem53: [f32; 4],
    /// The program-9 pass's texture-matrix scale: `lod` of FUN_003B5F50, × 0.35 + 0.65 · (fov − 25) / 40 when
    /// `fov_scaled`; the slides stay the templates' 0.5.
    pub scale: f32,
    pub fov_scaled: bool,
    /// How pass 2 lands on pass 1 (`Blend`), or `None` for a single program-9 pass.
    pub blend: Blend,
    /// `cloth_detailmap`'s pass 2: the model UVs × these, about the texture's centre (no slides).
    pub detail_scale: [f32; 2],
    /// `rider_chrome`: the rig's ambient raised to amb + (1 − amb) · this for the batch (FUN_003C0578).
    pub ambient_lift: f32,
}

/// Pass 2's GS ALPHA word (state 3) as the fold draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// A single program-9 pass (`rider_chrome`, the visors' astronaut / mirrored): the base texture at the texgen.
    None,
    /// 0x44: (Cs − Cd) · As + Cd.
    Normal,
    /// 0x58: Cs · Ad + Cd (Ad = pass 1's written alpha).
    AddByDest,
    /// 0x68 with FIX 0x7F: Cs · 127 / 128 + Cd (rgb only).
    AddFixed,
    /// 0x49: Cd · As + Cd (rgb only; `cloth_detailmap`).
    Detail,
    /// 0x44 over a pass 1 that is itself normal-blended (`rider_visor_normal`): both composited into one fragment.
    NormalOverBlended,
}

impl Blend {
    /// The fold's mode number (scene.wgsl `rider_fold`).
    pub fn mode(self) -> u32 {
        match self {
            Blend::None => 0,
            Blend::Normal => 1,
            Blend::AddByDest => 2,
            Blend::AddFixed => 3,
            Blend::Detail => 4,
            Blend::NormalOverBlended => 5,
        }
    }
}

/// The neutral instance colour 0x80FFFFFF (DAT_70000080's reset after each class draw).
pub const NEUTRAL: [u8; 4] = [0xFF, 0xFF, 0xFF, 0x80];

/// Mem 42 from a stream's stored basecolor (state 8, alpha already halved; `None`: no state 8, read as neutral, GU-127)
/// and the instance colour, as FUN_002AD1D8 combines them (`lighting::mem42`).
pub fn mem42_stored(stored: Option<[u8; 4]>, instance: [u8; 4], modulate2x: bool) -> [f32; 4] {
    let s = stored.unwrap_or(NEUTRAL).map(|b| b as u32);
    let i = instance.map(|b| b as u32);
    let n = NEUTRAL.map(|b| b as u32);
    let m = if i == n {
        s
    } else if s == n {
        i
    } else {
        [(s[0] * i[0]) >> 8, (s[1] * i[1]) >> 8, (s[2] * i[2]) >> 8, (s[3] * i[3]) >> 7]
    };
    let k = if modulate2x { 1.0 } else { 128.0 / 255.0 };
    [m[0] as f32 * k / 128.0, m[1] as f32 * k / 128.0, m[2] as f32 * k / 128.0, m[3] as f32 / 128.0]
}

/// A float colour as the class draws write it (FUN_003BF330, FUN_003C0350): rgb `(int)(c · 255)` bytes, alpha
/// `(((int)(a · 255) & 0xFF) + 1) >> 1`.
pub fn colour_bytes(c: [f32; 4]) -> [u8; 4] {
    let b = |x: f32| ((x * 255.0) as i32 & 0xFF) as u8;
    [b(c[0]), b(c[1]), b(c[2]), (((b(c[3]) as u32) + 1) >> 1) as u8]
}

/// The class's mem 53 (FUN_003B5FF0 in each class draw; `rider_chrome` FUN_003B6088), from the rider record for
/// `rider_cloth`; none for the base class and `cloth_detailmap`.
pub fn class_mem53(class: u8, record: &[f32; 44]) -> Option<[f32; 4]> {
    Some(match class {
        0x31 | 0x39 => [0.0, 0.0, 0.8, 0.7],
        0x32 => [0.2, 0.0, 1.0, 1.0],
        0x33 => [0.0, 0.0, record[15], 1.0],
        0x34 => [0.8, 0.5, 0.9, 2.0],
        0x35 => [0.8, 0.8, 1.0, 1.3],
        0x36 => [0.8, 1.0, 1.0, 1.0],
        0x37 => [0.8, 0.275, 0.725, 1.0],
        0x38 => [0.0, 0.0, 1.0, 1.0],
        _ => return None,
    })
}

/// FUN_003B5F50's `lod` for the class (its program-9 layer's texture-matrix scale): `rider_skin` record +0x58,
/// `leathers` +0x54, `vinyl_jacket` +0xB4, `cloth` +0x5C (FUN_002E97A8's copies to DAT_00618990 / 94 / 9C / B8),
/// `hair` 1.2, the rest 1; none for the base class, which keeps its template's constant.
pub fn class_scale(class: u8, record: &[f32; 44]) -> Option<f32> {
    Some(match class {
        0x31 => record[18],
        0x32 => record[17],
        0x38 => record[41],
        0x33 => record[19],
        0x39 => 1.2,
        0x34..=0x37 => 1.0,
        _ => return None,
    })
}

/// FUN_003B5F50's field-of-view factor: 0.35 + 0.65 · (fov − 25) / 40, fov the view's angle in degrees (DAT_0070E50C
/// +0x19C).
pub fn fov_factor(fov_degrees: f32) -> f32 {
    0.35 + 0.65 * (fov_degrees - 25.0) / 40.0
}

/// The templates' constant texture-matrix scale (`scales constant 0.5`), which the base class draws with.
pub const TEMPLATE_SCALE: f32 = 0.5;

/// Pedestrian slot 8 begins with white RGB and zero alpha (0x4666D0).
/// The first rider class restores neutral after drawing. Split just that
/// primitive: slots 61 and 62 reuse the cloth material later in the model.
pub fn starter_entry(scene: &mut mc3_assets::Scene) {
    let Some(first) = scene.meshes.iter_mut().flat_map(|m| &mut m.primitives).next() else { return };
    let Some(material) = scene.materials.get(first.material) else { return };
    let Some(r) = &material.rider else { return };
    if r.class != 0x33 || r.base1.is_some() || r.base2.is_some() { return; }
    let mut entry = material.clone();
    if let Some(r) = &mut entry.rider {
        r.base1 = Some([255, 255, 255, 0]);
        r.base2 = r.base1;
    }
    first.material = scene.materials.len();
    scene.materials.push(entry);
}

/// Resolves a rider material. `modulate2x` is each pass's `texcombine` (the template's), `record` the rider record's
/// floats from +0x10, `chrome` the car's body chrome colour.
pub fn shade(p: &RiderPasses, modulate2x: [bool; 2]) -> RiderShade {
    let record = p.record.unwrap_or([0.0; 44]);
    let class = p.class;
    // The class draw's instance colour (DAT_70000080) for both passes: the visors' record +0x70, the chrome's car
    // colour with alpha 0x80; else neutral.
    let instance = match class {
        0x34 | 0x35 => colour_bytes([record[24], record[25], record[26], record[27]]),
        0x36 => match p.chrome {
            Some(c) => {
                let b = colour_bytes(c);
                [b[0], b[1], b[2], 0x80]
            }
            None => NEUTRAL,
        },
        _ => NEUTRAL,
    };
    // Pass 2's stored basecolor: the classes that overwrite state 8 (FUN_003BF330), else the stream's.
    let detail_alpha = if record[40].to_bits() & 0xFF != 0 { record[34] } else { 0.0 };
    let base2 = match class {
        0x31 => p.base2.map(|_| colour_bytes([record[0], record[1], record[2], record[3]])),
        0x32 => p.base2.map(|_| colour_bytes([record[4], record[5], record[6], record[7]])),
        0x38 => p.base2.map(|_| colour_bytes([record[20], record[21], record[22], record[23]])),
        0x3B => {
            let a = colour_bytes([1.0, 1.0, 1.0, detail_alpha]);
            p.base2.map(|_| [0xFF, 0xFF, 0xFF, a[3]])
        }
        _ => p.base2,
    };
    let first = mem42_stored(p.base1, instance, modulate2x[0]);
    let second = mem42_stored(base2, instance, modulate2x[1]);
    let mem53_class = if class == 1 { p.prev_class } else { class };
    let mem53 = class_mem53(mem53_class, &record).unwrap_or([0.0; 4]);
    let (scale, fov_scaled) = match class_scale(class, &record) {
        Some(k) => (k, true),
        None => (TEMPLATE_SCALE, false),
    };
    let blend = match p.blend2 {
        None => Blend::None,
        Some(b) => match b & 0xFF {
            0x58 => Blend::AddByDest,
            0x68 => Blend::AddFixed,
            0x49 => Blend::Detail,
            _ if p.blend1 & 0xFF == 0x44 => Blend::NormalOverBlended,
            _ => Blend::Normal,
        },
    };
    let detail_scale = if class == 0x3B { [record[32], record[33]] } else { [1.0; 2] };
    let ambient_lift = if class == 0x36 { p.chrome.map_or(0.0, |c| c[3]) } else { 0.0 };
    let second_alpha_byte = (second[3] * 128.0).round();
    RiderShade { first, second, second_alpha_byte, mem53, scale, fov_scaled, blend, detail_scale, ambient_lift }
}

/// `rider_stealth.shadert` as a cloaked bike's rider draws it (GU-103): the car draw FUN_002FD818 sets the shader
/// override DAT_00615D80 to the vehicle pack's instance +0x3870 before the rider's vt+0x14 (0x2FF098), so the model
/// draw FUN_002A98C8 draws every batch of the rider and its head through it. The instance is the base class (1) with
/// one program-9 pass (`skinned_fresnel`, `texgen reflect`, scales / slides 0.5, `texcombine modulate2x`, `ps2blend
/// Cs Cd As Cd`, `depthwrite 1`, no basecolor) and texture %0 `__envmap__` (the binding in all 94 vehicle packs). The
/// base class uploads no mem 53, so the rider draws with the cloak's (0.4, 0, 0.2, 1) the body draw uploaded at
/// 0x2FE758 (`cloak_mem53`): the environment map at program 9's texgen with alpha ⌊F · 128⌋ / 128, F = clamp(n_c.w +
/// 1, 0, 0.2), normal-blended.
pub fn stealth(cloak_mem53: [f32; 4]) -> RiderShade {
    let neutral = mem42_stored(None, NEUTRAL, true);
    RiderShade {
        first: neutral,
        second: neutral,
        second_alpha_byte: (neutral[3] * 128.0).round(),
        mem53: cloak_mem53,
        scale: TEMPLATE_SCALE,
        fov_scaled: false,
        blend: Blend::None,
        detail_scale: [1.0; 2],
        ambient_lift: 0.0,
    }
}

/// The rig ambient `rider_chrome` draws with (FUN_003C0578): amb + (1 − amb) · lift per channel.
pub fn lifted_ambient(ambient: [f32; 3], lift: f32) -> [f32; 3] {
    ambient.map(|a| a + (1.0 - a) * lift)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passes(class: u8) -> RiderPasses {
        RiderPasses { class, base1: Some([255, 255, 255, 128]), base2: Some([255, 255, 255, 128]), blend1: 0x1000A, blend2: Some(0x10044), ..Default::default() }
    }

    #[test]
    fn skin_takes_the_record_colour_and_scale() {
        let mut r = [0.0; 44];
        r[..4].copy_from_slice(&[0.5, 0.25, 1.0, 1.0]);
        r[18] = 0.84;
        let s = shade(&RiderPasses { record: Some(r), ..passes(0x31) }, [false, true]);
        // (int)(0.5 · 255) = 127, alpha ((255 + 1) >> 1) = 128; modulate2x: bytes / 128.
        assert_eq!(s.second, [127.0 / 128.0, 63.0 / 128.0, 255.0 / 128.0, 1.0]);
        // Pass 1 under modulate: 255 · 128 / 255 / 128 = 1.
        assert!((s.first[0] - 1.0).abs() < 1e-6 && s.first[3] == 1.0);
        assert_eq!((s.scale, s.fov_scaled, s.blend), (0.84, true, Blend::Normal));
        assert_eq!(s.mem53, [0.0, 0.0, 0.8, 0.7]);
    }

    #[test]
    fn starter_entry_splits_only_the_leading_cloth_batch() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/riders");
        if !root.join("rider_62.glb").on_disk() { return; }
        let mut leading = Vec::new();
        for slot in 56..=69 {
            let mut scene = mc3_assets::Scene::load(root.join(format!("rider_{slot:02}.glb"))).unwrap();
            let count = scene.materials.len();
            starter_entry(&mut scene);
            for (i, p) in scene.meshes.iter().flat_map(|m| &m.primitives).enumerate() {
                let r = scene.materials[p.material].rider.as_ref().unwrap();
                if r.class != 0x33 { continue; }
                let s = shade(r, [false, true]);
                if i == 0 {
                    leading.push(slot);
                    assert_eq!(p.material, count);
                    assert_eq!((s.first[3], s.second_alpha_byte), (0.0, 0.0));
                } else {
                    assert!(p.material < count);
                    assert_eq!((s.first[3], s.second_alpha_byte), (1.0, 128.0));
                }
            }
        }
        assert_eq!(leading, [57, 61, 62, 68]);
    }

    #[test]
    fn starter_cloth_keeps_neutral_colour_across_both_passes() {
        // The preceding skin, leathers or hair draw restores 0x80FFFFFF.
        // Cloth has no state 8 to patch, even with a non-white record.
        for prev_class in [0x31, 0x32, 0x39] {
            let p = RiderPasses { prev_class, base1: None, base2: None,
                record: Some([0.25; 44]), ..passes(0x33) };
            let s = shade(&p, [false, true]);
            assert_eq!(s.first, [1.0; 4]);
            assert_eq!(s.second, [255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 1.0]);
        }
    }

    #[test]
    fn base_class_inherits_mem53_and_keeps_the_template_scale() {
        let s = shade(&RiderPasses { prev_class: 0x32, base2: None, ..passes(1) }, [true, false]);
        assert_eq!(s.mem53, [0.2, 0.0, 1.0, 1.0]);
        assert_eq!((s.scale, s.fov_scaled), (TEMPLATE_SCALE, false));
        // No state 8: neutral, × 128 / 255 under modulate.
        assert!((s.second[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn visor_normal_multiplies_the_record_colour_into_both_passes() {
        let mut r = [0.0; 44];
        r[24..28].copy_from_slice(&[0.25, 0.25, 0.25, 0.25]);
        let s = shade(&RiderPasses { record: Some(r), base1: None, blend1: 0x10044, ..passes(0x35) }, [false, true]);
        // Instance (63, 63, 63, ((63 + 1) >> 1) = 32): pass 1 has no state 8, so the instance colour alone.
        assert!((s.first[0] - 63.0 / 255.0).abs() < 1e-6 && s.first[3] == 32.0 / 128.0);
        // Pass 2's stored 0x80FFFFFF is neutral too, so mem 42 is the instance colour (FUN_002AD1D8), × 1 under
        // modulate2x; a stored colour of its own is multiplied: (200 · 63) >> 8 = 49, (64 · 32) >> 7 = 16.
        assert_eq!(s.second, [63.0 / 128.0, 63.0 / 128.0, 63.0 / 128.0, 32.0 / 128.0]);
        let t = shade(&RiderPasses { record: Some(r), base1: None, base2: Some([200, 200, 200, 64]), blend1: 0x10044, ..passes(0x35) }, [false, true]);
        assert_eq!(t.second, [49.0 / 128.0, 49.0 / 128.0, 49.0 / 128.0, 16.0 / 128.0]);
        assert_eq!(s.blend, Blend::NormalOverBlended);
    }

    #[test]
    fn chrome_takes_the_car_colour_and_lift() {
        let s = shade(&RiderPasses { chrome: Some([1.0, 0.5, 0.0, 0.25]), base1: None, blend2: None, ..passes(0x36) }, [true, false]);
        assert_eq!(s.first, [255.0 / 128.0, 127.0 / 128.0, 0.0, 1.0]);
        assert_eq!((s.blend, s.ambient_lift), (Blend::None, 0.25));
        assert_eq!(lifted_ambient([0.5, 0.0, 1.0], 0.25), [0.625, 0.25, 1.0]);
    }

    #[test]
    fn detail_map_alpha_and_scales_come_from_the_record() {
        let mut r = [0.0; 44];
        r[32] = 28.4;
        r[33] = 5.0;
        r[34] = 1.0;
        r[40] = f32::from_bits(0xCDCD_0101);
        let s = shade(&RiderPasses { record: Some(r), base2: Some([255, 255, 255, 0]), blend2: Some(0x10049), ..passes(0x3B) }, [false, true]);
        assert_eq!((s.second[3], s.detail_scale, s.blend), (1.0, [28.4, 5.0], Blend::Detail));
        r[40] = 0.0;
        assert_eq!(shade(&RiderPasses { record: Some(r), base2: Some([255, 255, 255, 0]), blend2: Some(0x10049), ..passes(0x3B) }, [false, true]).second[3], 0.0);
    }

    #[test]
    fn stealth_is_one_neutral_pass_under_the_cloaks_mem53() {
        let s = stealth([0.4, 0.0, 0.2, 1.0]);
        // 0x80FFFFFF under modulate2x: rgb 255 / 128, alpha 0x80.
        assert_eq!(s.first, [255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 1.0]);
        assert_eq!((s.blend, s.scale, s.fov_scaled, s.ambient_lift), (Blend::None, TEMPLATE_SCALE, false, 0.0));
        assert_eq!((s.mem53, s.second_alpha_byte), ([0.4, 0.0, 0.2, 1.0], 128.0));
    }

    #[test]
    fn fov_factor_is_one_at_65_degrees() {
        assert!((fov_factor(65.0) - 1.0).abs() < 1e-6);
        assert!((fov_factor(25.0) - 0.35).abs() < 1e-6);
    }
}

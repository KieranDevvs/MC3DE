//! The racers' world icons (FUN_002FF480, race.md "World icons"): `fx_opponent_icon` over each racer's car, drawn by
//! the race's slot +0x11C (FUN_003DB3E8 for the checkpoint, roam, destroy, cops, frenzy, autocross and Last Man Out
//! classes) before the checkpoint markers (FUN_003DB608); capture the flag's (FUN_003E4580) and tag's (FUN_003CE540)
//! `ctf_flag` (type 3) over the carrier / the it car.

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use mc3_assets::{FlagDepth, Layer, Material, Pass, Scene, TextureData, tune::Tune};
use glam::{Mat4, Quat, Vec3, Vec4};

/// `mcIconGlobal` (`tune/vehicle/globaliconparams.mciconglobal`, FUN_002F0ED8): `m_iconColor<i>` +0xB0 + 0x10·i,
/// `m_flagFlashColor` +0x100, `m_flagFlashRate` +0x110, `m_flagImmuneFlashRate` +0x114.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub colors: [Vec4; 5],
    pub flash_color: Vec4,
    pub flash_rate: f32,
    pub immune_rate: f32,
}

impl Default for Params {
    /// The constructor's values (0x2F0CB8): every icon colour (0.15, 0.95, 0.9, 1), then colour 1 (+0xC0) rewritten
    /// to (0.95, 0.1, 0.2, 1); the flash colour (0.628, 0.109, 0.628, 1), its rate 5.06 and the immune rate 40.
    fn default() -> Params {
        let mut colors = [Vec4::new(0.15, 0.95, 0.9, 1.0); 5];
        colors[1] = Vec4::new(0.95, 0.1, 0.2, 1.0);
        Params {
            colors,
            flash_color: Vec4::new(f32::from_bits(0x3F20C49C), f32::from_bits(0x3DDF3B64), f32::from_bits(0x3F20C49C), 1.0),
            flash_rate: f32::from_bits(0x40A1EB85),
            immune_rate: 40.0,
        }
    }
}

impl Params {
    pub fn from_tune(t: &Tune) -> Params {
        let mut p = Params::default();
        for (i, c) in p.colors.iter_mut().enumerate() {
            if let Some(w) = t.get(&format!("m_iconColor{i}")).filter(|w| w.len() >= 4) {
                let f: Vec<f32> = w.iter().map(|x| x.parse().unwrap_or(0.0)).collect();
                *c = Vec4::new(f[0], f[1], f[2], f[3]);
            }
        }
        if let Some(w) = t.get("m_flagFlashColor").filter(|w| w.len() >= 4) {
            let f: Vec<f32> = w.iter().map(|x| x.parse().unwrap_or(0.0)).collect();
            p.flash_color = Vec4::new(f[0], f[1], f[2], f[3]);
        }
        p.flash_rate = t.f32("m_flagFlashRate", p.flash_rate);
        p.immune_rate = t.f32("m_flagImmuneFlashRate", p.immune_rate);
        p
    }

    /// FUN_002FF480's colour: `m_iconColor<colour>`, mixed toward `m_flagFlashColor` by sin(2t · rate) / 2 + 1/2 when
    /// `pulse` (not when `immune`), then with `immune` all four channels × sin(t · immune rate) / 2 + 1/2; the alpha ×
    /// the type-1 distance fade (1 for the other types). t is the game clock (DAT_0070E524).
    pub fn color(&self, colour: usize, pulse: bool, immune: bool, t: f32, fade: f32) -> Vec4 {
        let base = self.colors[colour.min(4)];
        let f = if pulse && !immune { (2.0 * t * self.flash_rate).sin() * 0.5 + 0.5 } else { 0.0 };
        let mut c = base + (self.flash_color - base) * f;
        if immune {
            c *= (t * self.immune_rate).sin() * 0.5 + 0.5;
        }
        c.w *= fade;
        c
    }
}

/// An icon FUN_002FF480 draws: the car, colour slot, type (1 `fx_opponent_icon`, 3 `ctf_flag`), pulse, immune and
/// `always` (drawn while paused: DAT_00616330 is not tested).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Icon {
    pub colour: usize,
    pub kind: u8,
    pub pulse: bool,
    pub immune: bool,
    pub always: bool,
}

/// Capture the flag's FUN_003E4580 for one vehicle (no teams, one flag: GU-146): a carrier (+0x1328..+0x1330) gets the
/// `ctf_flag` (type 3, always) in colour 0 (its holder +0x31 is set), immune while its cooldown (+0x34) runs unless
/// bomb tag (+0x139C clear); the others type 1 in colour 1. The viewer's own car only while it carries (`own`).
pub fn ctf_icon(carrier: bool, own: bool, bomb: bool, cooldown: f32) -> Option<Icon> {
    if own && !carrier {
        return None;
    }
    Some(if carrier {
        Icon { colour: 0, kind: 3, pulse: false, immune: !bomb && 0.0 < cooldown, always: true }
    } else {
        Icon { colour: 1, kind: 1, pulse: false, immune: false, always: false }
    })
}

/// Tag's FUN_003CE540: the `ctf_flag` over the it car (race +0x12C4), colour 0, no pulse, immune while its holder's
/// cooldown (+0x34) is above 0, always drawn.
pub fn tag_icon(cooldown: f32) -> Icon {
    Icon { colour: 0, kind: 3, pulse: false, immune: 0.0 < cooldown, always: true }
}

/// Car +0x288 / +0x28C: the icon's lift above the bound and its scale. The car constructor's FUN_002F0BE8 sets both
/// (and +0x290) to 1, and no code writes them again: the only loads are FUN_002FF480's.
pub const CAR_LIFT: f32 = 1.0;
pub const CAR_SCALE: f32 = 1.0;

/// The type-1 icon's distance fade (alpha): in over 25..100 m, out over 200..300 m.
pub fn fade(d: f32) -> f32 {
    if d < 100.0 {
        ((d - 25.0) / 75.0).clamp(0.0, 1.0)
    } else if 200.0 < d {
        1.0 - ((d - 200.0) / 100.0).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// The icon's size: FUN_001C7F08(d, tan(fov / 2), 300, a, b) = d·k·(a + (b − a)·clamp(d / 600, 0, 1)), plus c, times
/// car +0x28C; (a, b, c) = (0.03, 0.02, 0.25) for type 1, else (0.015, 0.01, 0.9).
pub fn scale_of(kind: u8, d: f32, tan_half: f32) -> f32 {
    let (a, b, c) = if kind == 1 { (0.03, 0.02, 0.25) } else { (0.015, 0.01, 0.9) };
    let t = (d / 600.0).clamp(0.0, 1.0);
    (d * tan_half * (a + (b - a) * t) + c) * CAR_SCALE
}

/// The icon's matrix: the identity turned about its y row by −t (FUN_0023F088, the game clock), scaled, at the car's
/// position lifted by car +0x288 + the bound's AABB max y (FUN_0025D950 +0x18) + 0.125.
pub fn matrix(car: Vec3, bound_top: f32, t: f32, s: f32) -> Mat4 {
    let q = Quat::from_axis_angle(Vec3::Y, -t);
    let pos = car + Vec3::Y * (CAR_LIFT + bound_top + 0.125);
    Mat4::from_cols((q * Vec3::X * s).extend(0.0), (q * Vec3::Y * s).extend(0.0), (q * Vec3::Z * s).extend(0.0), pos.extend(1.0))
}

/// The colour index FUN_003DB3E8 passes for an AI racer: 2 when its path +0x18 is set (the first racer of a career race
/// against a hookman, FUN_00402700 at 0x4029C0, and the cruise's hookman cars), else 1 for team 1 (racer +0x40, which FUN_00401D70 sets to 1 for every racer when the session's
/// team mode +0x24 is 0) and 0 for the others (the race's cop records keep the constructor's 0).
pub fn racer_color(cop: bool, hookman: bool) -> usize {
    if hookman { 2 } else if cop { 0 } else { 1 }
}

/// `flag_icon.shadert`'s passes on the `ctf_flag` model: its template binds `fx_ctf_flag_noise`, `_scanlines`,
/// `_stripe` and `none` (`ctf_flag.type`). Each is (texture suffix, `basecolor` on the PS2 scale, texture matrix):
/// - 0 the draw's own colour; `scales` / `scalet` 4, slides 8.52435 t and −13.73 t (linear);
/// - 1 `basecolor 0 0 0 64`; `scales` 4; `slides waveform 0.05 0 linear 0 0 time`, whose function name is the `0`:
///   an unknown name is a sawtooth (FUN_002AEB80), then its rate `linear` and 0 and phase 0 read 0 and its offset is
///   the clock, so the slide is t;
/// - 2 `basecolor 0 0 0 128`; `scales` 0.75, the slide −t;
/// - 3 `basecolor 255 255 255 192` without a texture, the frame's alpha alone.
const FLAG_PASSES: [(Option<&str>, [f32; 4], Option<[f32; 6]>); 4] = [
    (Some("noise"), [1.0; 4], Some([4.0, 4.0, 8.52435, -13.73, 0.0, 0.0])),
    (Some("scanlines"), [0.0, 0.0, 0.0, 32.0 / 128.0], Some([4.0, 1.0, 1.0, 0.0, 0.0, 0.0])),
    (Some("stripe"), [0.0, 0.0, 0.0, 64.0 / 128.0], Some([0.75, 1.0, -1.0, 0.0, 0.0, 0.0])),
    (None, [1.0, 1.0, 1.0, 96.0 / 128.0], None),
];

/// The exported `ctf_flag` (one material, the noise) as its four passes: per pass a copy of the meshes and instances
/// (`Pass::Flag`). `textures` holds the other passes' images; a missing one leaves its pass out.
pub fn flag_scene(mut scene: Scene, textures: Option<&std::path::Path>) -> anyhow::Result<Scene> {
    let one = scene.materials.first().cloned().ok_or_else(|| anyhow::anyhow!("no material"))?;
    let (meshes, instances) = (std::mem::take(&mut scene.meshes), std::mem::take(&mut scene.instances));
    scene.materials.clear();
    for (k, (texture, base_color, tex_matrix)) in FLAG_PASSES.into_iter().enumerate() {
        let base = match texture {
            // The exported model's own texture.
            Some("noise") => one.base,
            Some(name) => {
                let path = textures.map(|t| t.join(format!("fx_ctf_flag_{name}.png")));
                let Some(Ok(img)) = path.as_ref().map(crate::data::open_image) else {
                    log::warn!("flag icon: no {name} pass");
                    continue;
                };
                let img = img.to_rgba8();
                scene.textures.push(TextureData { width: img.width(), height: img.height(), rgba: img.into_raw(), mips: Vec::new(), ..Default::default() });
                Some(scene.textures.len() - 1)
            }
            None => {
                scene.textures.push(TextureData { width: 1, height: 1, rgba: vec![255; 4], mips: Vec::new(), ..Default::default() });
                Some(scene.textures.len() - 1)
            }
        };
        // Pass 0 takes the instance colour; the others' basecolor replaces it.
        let layer = if k == 0 { Layer::BaseColor } else { Layer::None };
        let material = scene.materials.len();
        scene.materials.push(Material { base, base_color, layer, tex_matrix, ..one.clone() });
        let first = scene.meshes.len();
        scene.meshes.extend(meshes.iter().cloned().map(|mut m| {
            m.primitives.iter_mut().for_each(|p| p.material = material);
            m
        }));
        scene.instances.extend(instances.iter().cloned().map(|mut i| {
            i.mesh += first;
            i.pass = Pass::Flag(FlagDepth::Icon, k as u8);
            i
        }));
    }
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_ranges() {
        assert_eq!(fade(10.0), 0.0);
        assert!((fade(62.5) - 0.5).abs() < 1e-6);
        assert_eq!(fade(150.0), 1.0);
        assert!((fade(250.0) - 0.5).abs() < 1e-6);
        assert_eq!(fade(400.0), 0.0);
    }

    #[test]
    fn scale_and_lift() {
        // At 300 m with k = 1: 300 · (0.03 − 0.005) + 0.25.
        assert!((scale_of(1, 300.0, 1.0) - 7.75).abs() < 1e-4);
        assert!((scale_of(1, 0.0, 1.0) - 0.25).abs() < 1e-6);
        let m = matrix(Vec3::new(1.0, 2.0, 3.0), 1.304, 0.0, 2.0);
        assert!((m.w_axis.y - (2.0 + 1.0 + 1.304 + 0.125)).abs() < 1e-5);
        assert!((m.x_axis.x - 2.0).abs() < 1e-6);
        assert!((scale_of(3, 300.0, 1.0) - (300.0 * 0.0125 + 0.9)).abs() < 1e-4);
    }

    #[test]
    fn flag_icons_and_flashes() {
        assert_eq!(ctf_icon(false, true, false, 0.0), None);
        assert_eq!(ctf_icon(true, true, false, 1.0).map(|i| (i.kind, i.colour, i.immune, i.always)), Some((3, 0, true, true)));
        assert_eq!(ctf_icon(true, false, true, 1.0).map(|i| i.immune), Some(false));
        assert_eq!(ctf_icon(false, false, false, 0.0).map(|i| (i.kind, i.colour)), Some((1, 1)));
        let p = Params::default();
        // Immune: no pulse mix, all four channels × sin(t · 40) / 2 + 1/2 (0.5 at t = 0).
        assert_eq!(p.color(0, true, true, 0.0, 1.0), p.colors[0] * 0.5);
        // Pulse at t = 0: halfway to the flash colour.
        assert_eq!(p.color(0, true, false, 0.0, 1.0), (p.colors[0] + p.flash_color) * 0.5);
        assert_eq!(p.color(2, false, false, 1.0, 0.5).w, 0.5);
    }

    #[test]
    fn the_flag_draws_its_four_passes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let Ok(scene) = Scene::load(root.join("engine/ctf_flag.glb")) else { return };
        let n = scene.instances.len();
        // Without the images only the noise and the alpha pass are left.
        let bare = flag_scene(scene.clone(), None).unwrap();
        assert_eq!(bare.instances.iter().map(|i| i.pass).collect::<Vec<_>>()[..], [Pass::Flag(FlagDepth::Icon, 0), Pass::Flag(FlagDepth::Icon, 3)]);
        let textures = root.join("png/texture");
        if !textures.join("fx_ctf_flag_stripe.png").on_disk() {
            return;
        }
        let s = flag_scene(scene, Some(&textures)).unwrap();
        assert_eq!((s.instances.len(), s.materials.len()), (4 * n, 4));
        for (k, i) in s.instances.iter().enumerate() {
            assert_eq!(s.meshes[i.mesh].primitives[0].material, k / n);
        }
    }
}

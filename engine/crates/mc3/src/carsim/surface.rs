//! Physics surface materials (`physicslib/*.physicst`, listed in `physicslib/physicslist.txt`; exported by
//! `mc3de audio`). City collision polygons carry an index into the list (docs/formats/city.md "Collision").
//!
//! Loader (verified in the disassembly): the base material FUN_003A3668 reads `elasticity:` → +0x2C and
//! `friction:` → +0x28; the SURFACE part FUN_003A9088 reads `drag:` → +0x34, `width:` → +0x38, `height:` → +0x3C,
//! `depth:` → +0x40, `ptxindex:` → +0x44/+0x46, `ptxthreshold:` → +0x48/+0x4C, `SndFx:` → +0x50. The wheel copies
//! friction (grip), drag, width (bump wavelength), height (bump amplitude) and depth (sink) in FUN_002687B0.

use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub name: String,
    /// +0x28 friction: the wheel's grip factor +0x124.
    pub friction: f32,
    /// +0x2C elasticity.
    pub elasticity: f32,
    /// +0x34 drag: the wheel's surface drag factor +0x120.
    pub drag: f32,
    /// +0x38 width: the bump wavelength +0x130.
    pub width: f32,
    /// +0x3C height: the bump amplitude +0x12C.
    pub height: f32,
    /// +0x40 depth: the sink +0x128.
    pub depth: f32,
    /// `sound:` (+0x32, the tyre-sound surface id: 0..12 index the .sndsurfacesoundlistentry table).
    pub sound: i32,
    /// `effect:` (+0x30, s16, −1 by the base constructor FUN_003A37B0): the pad vibration's surface rumble
    /// (rumble.rs: 0 snow, 1 the gravel / grass / dirt group, 2 wood).
    pub effect: i16,
    /// `SndFx:` (+0x50; its low byte is the tyre-sound effect value).
    pub sndfx: i32,
    /// `ptxindex:` (+0x44 / +0x46): the wheel particle birth rules for slip and suspension (−1 none).
    pub ptx_index: [i16; 2],
    /// `ptxthreshold:` (+0x48 / +0x4C).
    pub ptx_threshold: [f32; 2],
    /// Material class (+0x04): 2 SURFACE for everything in physicslib. The surface manager's loader FUN_003A9628
    /// builds every file as a SURFACE (FUN_003A8FB0) and FUN_003A3250 skips the file's `type:` value, so a
    /// "type: BASE" file still reads drag/width/height/depth and its sound.
    pub kind: u32,
}

impl Surface {
    /// The default surface (FUN_003A8FB0, created with the material manager: DAT_00618878 / DAT_0070FA60):
    /// friction 1, elasticity 0.1, drag 0, width 1, height 0, depth 0.
    pub fn default_surface() -> Surface {
        Surface { name: "default".into(), friction: 1.0, elasticity: 0.1, drag: 0.0, width: 1.0, height: 0.0, depth: 0.0, sound: -1, effect: -1, sndfx: 0, ptx_index: [-1, -1], ptx_threshold: [0.25, 0.5], kind: 2 }
    }

    pub fn parse(name: &str, text: &str) -> Surface {
        // FUN_003A9628 starts from a default-constructed SURFACE (FUN_003A8FB0) and loads the file's fields into it.
        let mut s = Surface::default_surface();
        s.name = name.to_string();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some(key), Some(value)) = (it.next(), it.next()) else { continue };
            let f = value.parse::<f32>().unwrap_or(0.0);
            match key {
                "friction:" => s.friction = f,
                "elasticity:" => s.elasticity = f,
                "drag:" => s.drag = f,
                "width:" => s.width = f,
                "height:" => s.height = f,
                "depth:" => s.depth = f,
                "sound:" => s.sound = value.parse().unwrap_or(-1),
                "effect:" => s.effect = value.parse().unwrap_or(-1),
                "SndFx:" => s.sndfx = value.parse().unwrap_or(0),
                "ptxindex:" => s.ptx_index = [value.parse().unwrap_or(-1), it.next().and_then(|v| v.parse().ok()).unwrap_or(-1)],
                "ptxthreshold:" => s.ptx_threshold = [f, it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0)],
                _ => {}
            }
        }
        s
    }
}

/// The global material list by id: `default`, which the manager makes itself in slot 0 (FUN_003A9528 → FUN_003A8FB0 →
/// FUN_003A3B08), then `physicslist.txt` in order without it. FUN_003A9628 refills an existing name's material only
/// when it is still called `_default` (0x3A96E4, 0x65CB54), which slot 0 never is (FUN_003A30A8 names it `default`),
/// so `default.physicst` is never applied: the slot keeps the constructor's friction 1 and elasticity 0.1.
#[derive(Clone, Debug, Default)]
pub struct Surfaces {
    pub list: Vec<Surface>,
}

impl Surfaces {
    pub fn load(dir: &Path) -> anyhow::Result<Surfaces> {
        let names = mc3_assets::overlay::read_to_string(dir.join("physicslist.txt"))?;
        let rest = names.lines().map(str::trim).filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("default"));
        let mut list = vec![Surface::default_surface()];
        for name in rest {
            let text = mc3_assets::overlay::read_to_string(dir.join(format!("{name}.physicst"))).unwrap_or_default();
            list.push(Surface::parse(name, &text));
        }
        Ok(Surfaces { list })
    }

    /// The surface a wheel uses (FUN_00269148): the contact material if it is a SURFACE (+0x04 >= 2), otherwise the
    /// default surface DAT_0070FA60. Every physicslib material is a SURFACE, so only a missing material falls back.
    pub fn wheel_surface(&self, index: Option<usize>) -> &Surface {
        static DEFAULT: std::sync::OnceLock<Surface> = std::sync::OnceLock::new();
        match index.and_then(|i| self.list.get(i)) {
            Some(s) if 2 <= s.kind => s,
            _ => DEFAULT.get_or_init(Surface::default_surface),
        }
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.list.iter().position(|s| s.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slot 0 is the manager's own `default`, whatever `default.physicst` says.
    #[test]
    fn default_keeps_the_constructor_values() {
        let dir = std::env::temp_dir().join(format!("mc3_surfaces_{}", std::process::id()));
        mc3_assets::fs::create_dir_all(&dir).unwrap();
        mc3_assets::fs::write(dir.join("physicslist.txt"), "alley\r\ndefault\r\n").unwrap();
        mc3_assets::fs::write(dir.join("default.physicst"), "type: SURFACE\nmtl default {\n\telasticity: 0.0\n\tfriction: 0.3\n}\n").unwrap();
        mc3_assets::fs::write(dir.join("alley.physicst"), "type: SURFACE\nmtl alley {\n\tfriction: 0.9\n}\n").unwrap();
        let s = Surfaces::load(&dir).unwrap();
        mc3_assets::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(s.list[0], Surface::default_surface());
        assert_eq!((s.list[1].name.as_str(), s.list[1].friction, s.list.len()), ("alley", 0.9, 2));
    }

    #[test]
    fn parses_a_surface_block() {
        let s = Surface::parse("grass", "type: BASE\nmtl grass\n{\n\telasticity: 0.000000 \n\tfriction: 0.899997 \n\teffect: 1 \n\tsound: 2 \n\tdrag: 0.000000 \n\twidth: 1.000000 \n\theight: 0.009997 \n\tdepth: 0.000000 \n}\n");
        assert_eq!(s.friction, 0.899997);
        // "type: BASE" is skipped: the file still loads as a SURFACE with its bump values.
        assert_eq!((s.kind, s.height, s.width), (2, 0.009997, 1.0));
        assert_eq!(s.sound, 2);
        let road = Surface::parse("road", "type: SURFACE\nmtl road {\n\tfriction: 1.0 \n\twidth: 5.0 \n\theight: 0.05 \n}\n");
        assert_eq!((road.kind, road.width, road.height), (2, 5.0, 0.05));
        let all = Surfaces { list: vec![s, road] };
        assert_eq!(all.wheel_surface(Some(0)).name, "grass");
        assert_eq!(all.wheel_surface(Some(1)).name, "road");
        assert_eq!(all.wheel_surface(None).friction, 1.0);
    }
}

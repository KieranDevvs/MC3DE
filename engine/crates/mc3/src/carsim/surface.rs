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
    /// `sound:` (the audio surface id).
    pub sound: i32,
    /// Material class from `type:` (+0x04): 0 BASE, 1 SOUND, 2 SURFACE (the id/name table at 0x65C9E8 / 0x65CAC0).
    /// Only SURFACE materials read drag/width/height/depth (FUN_003A9088).
    pub kind: u32,
}

impl Surface {
    /// The default surface (FUN_003A8FB0, created with the material manager: DAT_00618878 / DAT_0070FA60):
    /// friction 1, elasticity 0.1, drag 0, width 1, height 0, depth 0.
    pub fn default_surface() -> Surface {
        Surface { name: "default".into(), friction: 1.0, elasticity: 0.1, drag: 0.0, width: 1.0, height: 0.0, depth: 0.0, sound: -1, kind: 2 }
    }

    pub fn parse(name: &str, text: &str) -> Surface {
        let mut s = Surface { name: name.to_string(), ..Default::default() };
        let mut extra = Surface::default_surface();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some(key), Some(value)) = (it.next(), it.next()) else { continue };
            let f = value.parse::<f32>().unwrap_or(0.0);
            match key {
                "type:" => s.kind = match value { "SURFACE" => 2, "SOUND" => 1, _ => 0 },
                "friction:" => s.friction = f,
                "elasticity:" => s.elasticity = f,
                "drag:" => extra.drag = f,
                "width:" => extra.width = f,
                "height:" => extra.height = f,
                "depth:" => extra.depth = f,
                "sound:" => s.sound = value.parse().unwrap_or(-1),
                _ => {}
            }
        }
        // Only the SURFACE class reads these; the others keep constructor values (wheels never use them).
        if s.kind == 2 {
            (s.drag, s.width, s.height, s.depth) = (extra.drag, extra.width, extra.height, extra.depth);
        } else {
            (s.drag, s.width, s.height, s.depth) = (0.0, 1.0, 0.0, 0.0);
        }
        s
    }
}

/// The global material list, in `physicslist.txt` order (the ids city bounds use).
#[derive(Clone, Debug, Default)]
pub struct Surfaces {
    pub list: Vec<Surface>,
}

impl Surfaces {
    pub fn load(dir: &Path) -> anyhow::Result<Surfaces> {
        let names = std::fs::read_to_string(dir.join("physicslist.txt"))?;
        let mut list = Vec::new();
        for name in names.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let text = std::fs::read_to_string(dir.join(format!("{name}.physicst"))).unwrap_or_default();
            list.push(Surface::parse(name, &text));
        }
        Ok(Surfaces { list })
    }

    /// The surface a wheel uses (FUN_00269148): the contact material if it is a SURFACE (+0x04 >= 2), otherwise the
    /// default surface DAT_0070FA60. So BASE materials (grass, dirt, gravel, sand, snow, water, ...) drive like the
    /// default surface: their files list drag/width/height/depth, but the BASE loader does not read them.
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

    #[test]
    fn parses_a_surface_block() {
        let s = Surface::parse("grass", "type: BASE\nmtl grass\n{\n\telasticity: 0.000000 \n\tfriction: 0.899997 \n\teffect: 1 \n\tsound: 2 \n\tdrag: 0.000000 \n\twidth: 1.000000 \n\theight: 0.009997 \n\tdepth: 0.000000 \n}\n");
        assert_eq!(s.friction, 0.899997);
        assert_eq!(s.kind, 0);
        // A BASE material keeps the constructor's bump values; wheels use the default surface for it.
        assert_eq!(s.height, 0.0);
        assert_eq!(s.sound, 2);
        let road = Surface::parse("road", "type: SURFACE\nmtl road {\n\tfriction: 1.0 \n\twidth: 5.0 \n\theight: 0.05 \n}\n");
        assert_eq!((road.kind, road.width, road.height), (2, 5.0, 0.05));
        let all = Surfaces { list: vec![s, road] };
        assert_eq!(all.wheel_surface(Some(0)).name, "default");
        assert_eq!(all.wheel_surface(Some(1)).name, "road");
        assert_eq!(all.wheel_surface(None).friction, 1.0);
    }
}

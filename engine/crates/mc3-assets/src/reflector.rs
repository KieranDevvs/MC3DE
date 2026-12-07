//! Road reflectors: `city/<city>/<city>_reflector.ait` (FUN_001DABA8). See docs/formats/reflectors.md. The same
//! grammar is used by `<city>_trash.ait`, the roadside debris rails (FUN_001CE558, docs/formats/particles.md).
//!
//! Token file: `Nodes n { Node i { Position x y z Normal x y z } … } Rails n { Rail i { PedRail i Color c NoTraffic i
//! LaneWidth f SpeedLimit f Road name StartNode i EndNode i } … }` (then `Roads`, not read by the game).

use anyhow::{Context, Result, bail};
use glam::Vec3;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReflectorNode {
    pub position: Vec3,
    /// The road direction at this node (used as the curve tangent and the studs' facing).
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rail {
    pub start: u16,
    pub end: u16,
    /// `Color white` (flag 0x1000 clear); anything else draws with the second colour.
    pub white: bool,
    /// Flag 0x2000: the end normals differ (0.01 < dot < 0.99), so studs follow a curve (FUN_001DB1C8).
    pub curved: bool,
    /// Flag 0x4000: the ends' heights differ by more than 0.1 (FUN_001DB2E0; not used by the draw).
    pub sloped: bool,
    /// Midpoint of the two nodes.
    pub centre: Vec3,
    /// Half the straight distance between the nodes.
    pub half_length: f32,
    /// `LaneWidth` as the trash loader (FUN_001CE558) stores it: one byte, `(int)(w / 10 × 255)`; read back as
    /// `byte / 256 × 10`.
    pub lane_width_q: u8,
    /// `SpeedLimit` as the trash loader stores it: one byte, `(int)(s × 255)`; the debris spawner uses it as a
    /// density (`byte / 256`).
    pub speed_limit_q: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reflectors {
    pub nodes: Vec<ReflectorNode>,
    pub rails: Vec<Rail>,
}

struct Tokens<'a> {
    words: std::str::SplitWhitespace<'a>,
}

impl<'a> Tokens<'a> {
    fn next(&mut self) -> Result<&'a str> {
        self.words.next().context("unexpected end of file")
    }
    fn expect(&mut self, w: &str) -> Result<()> {
        let t = self.next()?;
        if t != w {
            bail!("expected {w}, found {t}");
        }
        Ok(())
    }
    fn int(&mut self) -> Result<i64> {
        let t = self.next()?;
        t.parse().with_context(|| format!("bad integer {t}"))
    }
    fn float(&mut self) -> Result<f32> {
        let t = self.next()?;
        t.parse().with_context(|| format!("bad float {t}"))
    }
    fn vec3(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.float()?, self.float()?, self.float()?))
    }
}

impl Reflectors {
    pub fn load(path: impl AsRef<Path>) -> Result<Reflectors> {
        let path = path.as_ref();
        Reflectors::parse(&crate::overlay::read_to_string(path).with_context(|| format!("reading {}", path.display()))?)
            .with_context(|| format!("parsing {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Reflectors> {
        let mut t = Tokens { words: text.split_whitespace() };
        t.expect("Nodes")?;
        let n = t.int()?.max(0) as usize;
        t.expect("{")?;
        let mut nodes = Vec::with_capacity(n);
        for _ in 0..n {
            t.expect("Node")?;
            t.int()?;
            t.expect("{")?;
            t.expect("Position")?;
            let position = t.vec3()?;
            t.expect("Normal")?;
            let normal = t.vec3()?;
            t.expect("}")?;
            nodes.push(ReflectorNode { position, normal });
        }
        t.expect("}")?;
        t.expect("Rails")?;
        let n = t.int()?.max(0) as usize;
        t.expect("{")?;
        let mut rails = Vec::with_capacity(n);
        for _ in 0..n {
            t.expect("Rail")?;
            t.int()?;
            t.expect("{")?;
            t.expect("PedRail")?;
            t.int()?;
            t.expect("Color")?;
            let white = t.next()? == "white";
            t.expect("NoTraffic")?;
            t.int()?;
            t.expect("LaneWidth")?;
            let lane_width_q = (t.float()? / 10.0 * 255.0) as i32 as u8;
            t.expect("SpeedLimit")?;
            let speed_limit_q = (t.float()? * 255.0) as i32 as u8;
            t.expect("Road")?;
            t.next()?;
            t.expect("StartNode")?;
            // Stored in 12 bits.
            let start = (t.int()? & 0xFFF) as u16;
            t.expect("EndNode")?;
            let end = (t.int()? & 0xFFF) as u16;
            t.expect("}")?;
            let (a, b) = (
                nodes.get(start as usize).context("rail start node out of range")?,
                nodes.get(end as usize).context("rail end node out of range")?,
            );
            let dot = a.normal.dot(b.normal);
            rails.push(Rail {
                start,
                end,
                white,
                curved: 0.01 < dot && dot < 0.99,
                sloped: (a.position.y - b.position.y).abs() > 0.1,
                centre: (a.position + b.position) * 0.5,
                half_length: a.position.distance(b.position) * 0.5,
                lane_width_q,
                speed_limit_q,
            });
        }
        Ok(Reflectors { nodes, rails })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nodes_and_rails() {
        let text = "Nodes 2\n{\nNode 0\n\t{\n\t\tPosition 0 0 0 \n\t\tNormal 0 0 1 \n\t}\nNode 1\n\t{\n\t\tPosition 0 0 40 \n\t\tNormal 0 0 1 \n\t}\n}\nRails 1\n{\nRail 0\n\t{\nPedRail 0\nColor yellow\nNoTraffic 0\nLaneWidth 4.000000\nSpeedLimit 0.000000\nRoad d_fwy_rd_root000\nStartNode 0\nEndNode 1\n\t}\n}\nRoads 1\n{\n}\n";
        let r = Reflectors::parse(text).unwrap();
        assert_eq!(r.nodes.len(), 2);
        let rail = r.rails[0];
        assert!(!rail.white && !rail.curved && !rail.sloped);
        assert_eq!((rail.centre, rail.half_length), (Vec3::new(0.0, 0.0, 20.0), 20.0));
        assert_eq!((rail.lane_width_q, rail.speed_limit_q), (102, 0));
    }
}

//! City occluders: `city/<city>/<city>.occlude` (mcOccluderSystem; FUN_0039F6A8 / FUN_0039F308 / FUN_0039F1C8).
//! See docs/formats/occlusion.md.
//!
//! ```text
//! version: 3   num_geoms: n   num_primitives: m
//! n × { verts: k  activate: a  sphere: x y z r  k × (x y z)  edges: e  e × (i j)
//!       faces: f  f × { faceIndices: c  ignoreFace: b  c × vertex  edgeIndices: c  c × edge } }
//! m × { verts: k  activate: a  k × (x y z) }
//! ```
//! `;` lines are comments (the exporter's scene paths, e.g. `;|occluders|boxOccluders|box2 [0]`).

#[cfg(test)]
use crate::fs::OnDisk as _;
use anyhow::{Context, Result, bail};
use glam::{Vec3, Vec4};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub vertices: Vec<u8>,
    pub edges: Vec<u8>,
    pub ignore: bool,
}

/// A convex occluder ("geom", 0x24 bytes in game).
#[derive(Clone, Debug, PartialEq)]
pub struct Geom {
    pub activate: i32,
    /// Bounding sphere (centre, radius).
    pub sphere: Vec4,
    pub vertices: Vec<Vec3>,
    pub edges: Vec<[u8; 2]>,
    pub faces: Vec<Face>,
}

/// A flat polygon occluder ("primitive", 0x20 bytes in game).
#[derive(Clone, Debug, PartialEq)]
pub struct Primitive {
    pub activate: i32,
    pub vertices: Vec<Vec3>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Occluders {
    pub geoms: Vec<Geom>,
    pub primitives: Vec<Primitive>,
}

struct Tokens<'a> {
    words: Box<dyn Iterator<Item = &'a str> + 'a>,
}

impl<'a> Tokens<'a> {
    fn next(&mut self) -> Result<&'a str> {
        self.words.next().context("unexpected end of the occluder file")
    }
    fn key(&mut self, k: &str) -> Result<()> {
        let w = self.next()?;
        if w != k {
            bail!("expected `{k}`, found `{w}`");
        }
        Ok(())
    }
    fn int(&mut self) -> Result<i64> {
        let w = self.next()?;
        w.parse().with_context(|| format!("bad integer `{w}`"))
    }
    fn float(&mut self) -> Result<f32> {
        let w = self.next()?;
        w.parse().with_context(|| format!("bad number `{w}`"))
    }
    fn vec3(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.float()?, self.float()?, self.float()?))
    }
    fn count(&mut self, k: &str) -> Result<usize> {
        self.key(k)?;
        Ok(self.int()?.max(0) as usize)
    }
}

impl Occluders {
    pub fn load(path: impl AsRef<Path>) -> Result<Occluders> {
        let path = path.as_ref();
        let text = crate::overlay::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Occluders::parse(&text).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Occluders> {
        let words = text.lines().filter(|l| !l.trim_start().starts_with(';')).flat_map(str::split_whitespace);
        let mut t = Tokens { words: Box::new(words) };
        t.key("version:")?;
        let version = t.int()?;
        if version != 3 {
            bail!("occluder version {version} (the game reads only 3)");
        }
        let n = t.count("num_geoms:")?;
        let m = t.count("num_primitives:")?;
        let mut geoms = Vec::with_capacity(n);
        for _ in 0..n {
            let k = t.count("verts:")?;
            t.key("activate:")?;
            let activate = t.int()? as i32;
            t.key("sphere:")?;
            let sphere = Vec4::new(t.float()?, t.float()?, t.float()?, t.float()?);
            let vertices = (0..k).map(|_| t.vec3()).collect::<Result<Vec<_>>>()?;
            let e = t.count("edges:")?;
            let edges = (0..e).map(|_| Ok([t.int()? as u8, t.int()? as u8])).collect::<Result<Vec<_>>>()?;
            let f = t.count("faces:")?;
            let mut faces = Vec::with_capacity(f);
            for _ in 0..f {
                let c = t.count("faceIndices:")?;
                t.key("ignoreFace:")?;
                let ignore = t.int()? != 0;
                let vertices = (0..c).map(|_| Ok(t.int()? as u8)).collect::<Result<Vec<_>>>()?;
                let c = t.count("edgeIndices:")?;
                let edges = (0..c).map(|_| Ok(t.int()? as u8)).collect::<Result<Vec<_>>>()?;
                faces.push(Face { vertices, edges, ignore });
            }
            geoms.push(Geom { activate, sphere, vertices, edges, faces });
        }
        let mut primitives = Vec::with_capacity(m);
        for _ in 0..m {
            let k = t.count("verts:")?;
            t.key("activate:")?;
            let activate = t.int()? as i32;
            let vertices = (0..k).map(|_| t.vec3()).collect::<Result<Vec<_>>>()?;
            primitives.push(Primitive { activate, vertices });
        }
        Ok(Occluders { geoms, primitives })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_box_and_a_plane() {
        let text = "version: 3\nnum_geoms: 1\nnum_primitives: 1\n\n;|occluders|boxOccluders|box2\t[0]\nverts: 4\nactivate: 40\nsphere: 1 2 3 4\n0 0 0\n1 0 0\n1 1 0\n0 1 0\nedges: 4\n0 1\n1 2\n2 3\n3 0\nfaces: 1\nfaceIndices: 4\nignoreFace: 1\n0 1 2 3 \nedgeIndices: 4\n0 1 2 3 \n\n;|occluders|planeOccluders|plane_45\t[0]\nverts: 3\nactivate: 0\n0 0 0\n1 0 0\n0 0 1\n";
        let o = Occluders::parse(text).unwrap();
        assert_eq!(o.geoms.len(), 1);
        let g = &o.geoms[0];
        assert_eq!((g.activate, g.sphere, g.vertices.len(), g.edges[3]), (40, Vec4::new(1.0, 2.0, 3.0, 4.0), 4, [3, 0]));
        assert!(g.faces[0].ignore);
        assert_eq!(o.primitives[0].vertices[2], Vec3::Z);
    }

    #[test]
    fn reads_extracted_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city");
        for city in ["atlanta", "detroit", "sd", "tokyo"] {
            let path = dir.join(city).join(format!("{city}.occlude"));
            if path.on_disk() {
                let o = Occluders::load(&path).unwrap();
                assert!(!o.geoms.is_empty(), "{city}");
            }
        }
    }
}

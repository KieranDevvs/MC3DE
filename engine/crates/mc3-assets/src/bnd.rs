//! Text bounds (`.bnd`, version 1.10): traffic-vehicle boxes, agro debris chunks, the rider ragdoll and the
//! 18-wheelers' composites. The game's readers switch on `type:` (keyword tables at 0x667930..0x667AB0):
//! - `box`: `size`, `centroid`, `cg`, `materials` (FUN_0046D8A0 → FUN_0046DB00: the 8 corners are
//!   centroid + (±0.5, ±0.5, ±0.5) × size);
//! - `hotdog` (a capsule): `length`, `radius`, `centroid`, `cg`, `materials`;
//! - `geometry` (FUN_00479BD0): `verts`, `centroid`, `cg`, `materials`, `edges`, `polys`, `readedgenormals`, then
//!   `v x y z` vertices and `tri a b c m e0 e1 e2` / `quad a b c d m e0 e1 e2 e3` polygons (vertex indices, a
//!   material index, one edge value per side);
//! - `composite`: `numBounds`, `centroid`, `cg`, `materials`, then per child `bound: n`, a nested bound and its
//!   `matrix:` (three rotation rows and a position row; `name:` / `position:` are also accepted).
//!
//! Materials are `type: BASE` blocks `mtl <name> { key: value … }` (the physicslib surface syntax).

#[cfg(test)]
use crate::fs::OnDisk as _;
use anyhow::{Context, Result, bail};
use glam::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub struct BoundMaterial {
    pub name: String,
    pub elasticity: Option<f32>,
    pub friction: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    /// Three or four vertex indices.
    pub vertices: Vec<u32>,
    pub material: u32,
    pub edges: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Box { size: Vec3 },
    /// A capsule: `length` between the cap centres, `radius`.
    Hotdog { length: f32, radius: f32 },
    Geometry { vertices: Vec<Vec3>, polygons: Vec<Polygon> },
    /// Children with their 4 × 3 matrices (rotation rows, then the position row).
    Composite { children: Vec<(Bound, [Vec3; 4])> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub shape: Shape,
    pub centroid: Vec3,
    pub cg: Option<Vec3>,
    pub materials: Vec<BoundMaterial>,
}

struct Tokens<'a> {
    words: Vec<&'a str>,
    at: usize,
}

impl<'a> Tokens<'a> {
    fn new(text: &'a str) -> Self {
        Tokens { words: text.split_whitespace().collect(), at: 0 }
    }
    fn peek(&self) -> Option<&'a str> {
        self.words.get(self.at).copied()
    }
    fn next(&mut self) -> Result<&'a str> {
        let w = self.words.get(self.at).copied().context("unexpected end of bound")?;
        self.at += 1;
        Ok(w)
    }
    fn f32(&mut self) -> Result<f32> {
        let w = self.next()?;
        w.parse().with_context(|| format!("number expected, found {w:?}"))
    }
    fn int(&mut self) -> Result<i64> {
        let w = self.next()?;
        w.parse().with_context(|| format!("integer expected, found {w:?}"))
    }
    fn vec3(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }
    fn expect(&mut self, word: &str) -> Result<()> {
        let w = self.next()?;
        if w != word {
            bail!("{word:?} expected, found {w:?}");
        }
        Ok(())
    }
}

/// Parses a `.bnd` file.
pub fn parse(text: &str) -> Result<Bound> {
    let mut t = Tokens::new(text);
    bound(&mut t)
}

/// One material block (`[type: BASE] mtl <name> { key: value … }`).
fn material(t: &mut Tokens) -> Result<BoundMaterial> {
    if t.peek() == Some("type:") {
        t.next()?;
        t.next()?; // BASE
    }
    t.expect("mtl")?;
    let name = t.next()?.to_string();
    t.expect("{")?;
    let mut m = BoundMaterial { name, elasticity: None, friction: None };
    loop {
        let key = t.next()?;
        if key == "}" {
            break;
        }
        let value = t.next()?;
        match key {
            "elasticity:" => m.elasticity = value.parse().ok(),
            "friction:" => m.friction = value.parse().ok(),
            _ => {}
        }
    }
    Ok(m)
}

/// Whether the next tokens start a material block (geometry files list them after the vertices).
fn at_material(t: &Tokens) -> bool {
    t.peek() == Some("mtl") || (t.peek() == Some("type:") && t.words.get(t.at + 1).is_some_and(|w| w.eq_ignore_ascii_case("BASE")))
}

fn bound(t: &mut Tokens) -> Result<Bound> {
    t.expect("version:")?;
    let version = t.next()?;
    if !version.starts_with("1.") {
        bail!("unsupported bound version {version}");
    }
    t.expect("type:")?;
    let kind = t.next()?.to_ascii_lowercase();
    let (mut centroid, mut cg, mut mats, mut mat_count) = (Vec3::ZERO, None, Vec::new(), 0usize);
    let shape = match kind.as_str() {
        "box" | "hotdog" => {
            let (mut size, mut length, mut radius) = (Vec3::ZERO, 0.0, 0.0);
            while let Some(key) = t.peek() {
                match key {
                    "size:" => { t.next()?; size = t.vec3()?; }
                    "length:" => { t.next()?; length = t.f32()?; }
                    "radius:" => { t.next()?; radius = t.f32()?; }
                    "centroid:" => { t.next()?; centroid = t.vec3()?; }
                    "cg:" => { t.next()?; cg = Some(t.vec3()?); }
                    "materials:" => { t.next()?; mat_count = t.int()? as usize; }
                    _ if at_material(t) => mats.push(material(t)?),
                    _ => break,
                }
            }
            if kind == "box" { Shape::Box { size } } else { Shape::Hotdog { length, radius } }
        }
        "geometry" => {
            let (mut nv, mut np) = (0usize, 0usize);
            let (mut vertices, mut polygons) = (Vec::new(), Vec::new());
            while let Some(key) = t.peek() {
                match key {
                    "verts:" => { t.next()?; nv = t.int()? as usize; }
                    "polys:" => { t.next()?; np = t.int()? as usize; }
                    "edges:" | "readedgenormals:" => { t.next()?; t.int()?; }
                    "centroid:" => { t.next()?; centroid = t.vec3()?; }
                    "cg:" => { t.next()?; cg = Some(t.vec3()?); }
                    "materials:" => { t.next()?; mat_count = t.int()? as usize; }
                    "v" => { t.next()?; vertices.push(t.vec3()?); }
                    "tri" | "quad" => {
                        let n = if t.next()? == "tri" { 3 } else { 4 };
                        let idx = (0..n).map(|_| t.int().map(|v| v as u32)).collect::<Result<Vec<_>>>()?;
                        let material = t.int()? as u32;
                        let edges = (0..n).map(|_| t.int().map(|v| v as i32)).collect::<Result<Vec<_>>>()?;
                        polygons.push(Polygon { vertices: idx, material, edges });
                    }
                    _ if at_material(t) => mats.push(material(t)?),
                    _ => break,
                }
            }
            if vertices.len() != nv || polygons.len() != np {
                bail!("geometry: {} of {nv} vertices, {} of {np} polygons", vertices.len(), polygons.len());
            }
            if let Some(bad) = polygons.iter().flat_map(|p| &p.vertices).find(|&&i| i as usize >= nv) {
                bail!("geometry: vertex index {bad} out of range");
            }
            Shape::Geometry { vertices, polygons }
        }
        "composite" => {
            let mut n = 0usize;
            let mut children = Vec::new();
            while let Some(key) = t.peek() {
                match key {
                    "numBounds:" => { t.next()?; n = t.int()? as usize; }
                    "centroid:" => { t.next()?; centroid = t.vec3()?; }
                    "cg:" => { t.next()?; cg = Some(t.vec3()?); }
                    "materials:" => { t.next()?; mat_count = t.int()? as usize; }
                    "bound:" => {
                        t.next()?;
                        t.int()?;
                        let child = bound(t)?;
                        let mut matrix = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO];
                        loop {
                            match t.peek() {
                                Some("matrix:") => { t.next()?; for row in &mut matrix { *row = t.vec3()?; } }
                                Some("position:") => { t.next()?; matrix[3] = t.vec3()?; }
                                Some("name:") => { t.next()?; t.next()?; }
                                _ => break,
                            }
                        }
                        children.push((child, matrix));
                    }
                    _ if at_material(t) => mats.push(material(t)?),
                    _ => break,
                }
            }
            if children.len() != n {
                bail!("composite: {} of {n} bounds", children.len());
            }
            Shape::Composite { children }
        }
        other => bail!("unknown bound type {other}"),
    };
    if mats.len() != mat_count {
        bail!("{kind}: {} of {mat_count} materials", mats.len());
    }
    Ok(Bound { shape, centroid, cg, materials: mats })
}

impl Bound {
    /// The box's 8 corners as the reader builds them (FUN_0046DB00: centroid + corner table × size, the table at
    /// 0x6D9138 = (±0.5, ±0.5, ±0.5) in the order +++, −++, −−+, +−+, ++−, −+−, −−−, +−−), or None for other shapes.
    pub fn box_corners(&self) -> Option<[Vec3; 8]> {
        let Shape::Box { size } = self.shape else { return None };
        let s = [(1., 1., 1.), (-1., 1., 1.), (-1., -1., 1.), (1., -1., 1.), (1., 1., -1.), (-1., 1., -1.), (-1., -1., -1.), (1., -1., -1.)];
        Some(s.map(|(x, y, z)| self.centroid + Vec3::new(x, y, z) * 0.5 * size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_type() {
        let b = parse("version: 1.10\ntype: box\nsize: 2 1 4\ncentroid: 0 0.5 0\nmaterials: 1\ntype: BASE\nmtl default {\n elasticity: 0.1\n friction: 0.5\n}\n").unwrap();
        assert_eq!(b.shape, Shape::Box { size: Vec3::new(2.0, 1.0, 4.0) });
        assert_eq!(b.materials[0].friction, Some(0.5));
        assert_eq!(b.box_corners().unwrap()[0], Vec3::new(1.0, 1.0, 2.0));
        let g = parse("version: 1.10\ntype: geometry\nverts: 3\nmaterials: 0\nedges: 0\npolys: 1\nreadedgenormals: 1\nv 0 0 0\nv 1 0 0\nv 0 1 0\ntri 0 1 2 0 0 0 0\n").unwrap();
        assert!(matches!(g.shape, Shape::Geometry { ref polygons, .. } if polygons[0].vertices == vec![0, 1, 2]));
        let c = parse("version: 1.10\ntype: composite\nnumBounds: 1\nbound: 0\nversion: 1.10\ntype: hotdog\nlength: 0.2\nradius: 0.1\nmatrix: 1 0 0\n0 1 0\n0 0 1\n0 2 0\n").unwrap();
        let Shape::Composite { children } = c.shape else { panic!() };
        assert_eq!(children[0].1[3], Vec3::new(0.0, 2.0, 0.0));
        assert_eq!(children[0].0.shape, Shape::Hotdog { length: 0.2, radius: 0.1 });
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every `.bnd` parses.
    #[test]
    fn every_bnd_parses() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        if !root.on_disk() {
            return;
        }
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in crate::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.dir_on_disk() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bnd")) {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&root, &mut files);
        for f in &files {
            let text = crate::overlay::read_to_string(f).unwrap();
            parse(&text).unwrap_or_else(|e| panic!("{}: {e:#}", f.display()));
        }
        assert!(files.len() >= 46, "{} .bnd files", files.len());
    }
}

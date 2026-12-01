//! The city road graph, `city/<city>/<city>_city.aib` (see docs/formats/roadgraph.md).
//!
//! A `TSV1` chunk file read by FUN_00503790 into the graph object DAT_0061B170: vertices (0x1C bytes in memory),
//! directed edges (0x14) that are cubic Hermite curves between two vertices, and roads (0x34) that group edges.
//! Only the chunks the engine uses are decoded; the others are kept as raw bytes.

use anyhow::{Context, Result, bail, ensure};
use glam::Vec3;
use std::path::Path;

/// Graph vertex (chunk 0x4101, 28 bytes each).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphVertex {
    /// +0x00
    pub position: Vec3,
    /// +0x0C, the curve tangent direction at this vertex (unit length; scaled by the edge length).
    pub tangent: Vec3,
    /// +0x18 index of the first edge leaving this vertex.
    pub first_edge: u16,
    /// +0x1A number of edges leaving this vertex (0 = dead end).
    pub edge_count: u8,
    /// +0x1B
    pub flags: u8,
}

/// Directed graph edge (chunk 0x4109, 20 bytes each: nine u16 then a u8 and one pad byte).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphEdge {
    /// +0x00 start vertex
    pub from: u16,
    /// +0x02 end vertex
    pub to: u16,
    /// +0x04, +0x06 (not used by the train code)
    pub unknown_04: [u16; 2],
    /// +0x08 curve length in decimetres (signed; metres = value * 0.1)
    pub length_dm: i16,
    /// +0x0A..+0x0F (not used by the train code)
    pub unknown_0a: [u16; 3],
    /// +0x10 road this edge belongs to
    pub road: u16,
    /// +0x12
    pub flags: u8,
}

impl GraphEdge {
    pub fn length(&self) -> f32 {
        self.length_dm as f32 * 0.1
    }
}

/// Road (chunk 0x4103 version 1 or 0x4107 version 2; both read the same fields, FUN_005042F8).
#[derive(Clone, Debug, PartialEq)]
pub struct Road {
    pub name: String,
    /// +0x01 road kind: 3 = railway (FUN_00232CF8 builds train tracks from these).
    pub kind: u8,
    /// +0x08, two floats.
    pub unknown_08: [f32; 2],
    /// +0x18 (copied to +0x1C).
    pub unknown_18: f32,
    /// +0x2C edge indices, count at +0x04 (a byte).
    pub edges: Vec<u16>,
    /// +0x30 linked road indices, count at +0x03 (a byte).
    pub links: Vec<u16>,
}

#[derive(Clone, Debug, Default)]
pub struct RoadGraph {
    pub name: String,
    /// Chunk 0x410C: min and max corners.
    pub bounds: (Vec3, Vec3),
    pub vertices: Vec<GraphVertex>,
    pub edges: Vec<GraphEdge>,
    pub roads: Vec<Road>,
    /// Chunks not decoded here: (tag, payload).
    pub other: Vec<(u16, Vec<u8>)>,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn i16_at(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn vec3_at(b: &[u8], o: usize) -> Vec3 {
    Vec3::new(f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8))
}

impl RoadGraph {
    pub fn load(path: impl AsRef<Path>) -> Result<RoadGraph> {
        let path = path.as_ref();
        let data = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        RoadGraph::parse(&data).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn parse(data: &[u8]) -> Result<RoadGraph> {
        ensure!(data.len() >= 4 && &data[..4] == b"TSV1", "not a TSV1 file");
        let mut g = RoadGraph::default();
        let mut counts: Option<[i16; 5]> = None;
        let mut p = 4;
        // Chunks: u16 tag, u32 payload size, payload (FUN_005B86F8).
        while p + 6 <= data.len() {
            let tag = u16_at(data, p);
            let size = u32::from_le_bytes(data[p + 2..p + 6].try_into().unwrap()) as usize;
            let b = data.get(p + 6..p + 6 + size).context("chunk past end of file")?;
            p += 6 + size;
            match tag {
                0x4100 => {
                    ensure!(b.len() >= 10, "short count chunk");
                    // vertices (+0x30), edges (+0x38), roads (+0x28), 0x24-byte records (+0x40), 0x38-byte records (+0x48)
                    counts = Some(std::array::from_fn(|i| i16_at(b, i * 2)));
                }
                0x4101 => {
                    let n = counts.context("vertices before counts")?[0].max(0) as usize;
                    ensure!(b.len() >= n * 28, "short vertex chunk");
                    g.vertices = (0..n)
                        .map(|i| {
                            let o = i * 28;
                            GraphVertex {
                                position: vec3_at(b, o),
                                tangent: vec3_at(b, o + 12),
                                first_edge: u16_at(b, o + 24),
                                edge_count: b[o + 26],
                                flags: b[o + 27],
                            }
                        })
                        .collect();
                }
                0x4109 => {
                    let n = counts.context("edges before counts")?[1].max(0) as usize;
                    ensure!(b.len() >= n * 20, "short edge chunk");
                    g.edges = (0..n)
                        .map(|i| {
                            let o = i * 20;
                            GraphEdge {
                                from: u16_at(b, o),
                                to: u16_at(b, o + 2),
                                unknown_04: [u16_at(b, o + 4), u16_at(b, o + 6)],
                                length_dm: i16_at(b, o + 8),
                                unknown_0a: [u16_at(b, o + 10), u16_at(b, o + 12), u16_at(b, o + 14)],
                                road: u16_at(b, o + 16),
                                flags: b[o + 18],
                            }
                        })
                        .collect();
                }
                0x4103 | 0x4107 => g.roads.push(parse_road(b)?),
                0x4108 => {
                    let end = b.iter().take(32).position(|&c| c == 0).unwrap_or(b.len().min(32));
                    g.name = String::from_utf8_lossy(&b[..end]).into_owned();
                }
                0x410C => {
                    ensure!(b.len() >= 24, "short bounds chunk");
                    g.bounds = (vec3_at(b, 0), vec3_at(b, 12));
                }
                _ => g.other.push((tag, b.to_vec())),
            }
        }
        if let Some(c) = counts {
            ensure!(g.roads.len() == c[2].max(0) as usize, "{} roads, header says {}", g.roads.len(), c[2]);
        }
        for e in &g.edges {
            if e.from as usize >= g.vertices.len() || e.to as usize >= g.vertices.len() || e.road as usize >= g.roads.len() {
                bail!("edge {e:?} out of range");
            }
        }
        Ok(g)
    }

    /// The first edge leaving a vertex, None at a dead end (FUN_00501840).
    pub fn first_edge_from(&self, vertex: u16) -> Option<u16> {
        let v = &self.vertices[vertex as usize];
        (v.edge_count != 0).then_some(v.first_edge)
    }

    /// The cubic coefficients (a, b) of an edge, p(t) = ((a t + b) t + c) t + d with c = tangent0 * length and
    /// d = position0 (FUN_00502A38): a Hermite curve between the two vertices.
    pub fn edge_coefficients(&self, edge: u16) -> (Vec3, Vec3) {
        let e = &self.edges[edge as usize];
        let v0 = &self.vertices[e.from as usize];
        let v1 = &self.vertices[e.to as usize];
        let len = e.length();
        let t0 = v0.tangent * len;
        let t1 = v1.tangent * len;
        let a = (v0.position + v0.position - (v1.position + v1.position)) + t0 + t1;
        let b = (v0.position * -3.0 + v1.position * 3.0 - (t0 + t0)) - t1;
        (a, b)
    }

    /// Point on an edge's curve at parameter t (FUN_00234008).
    pub fn edge_point(&self, edge: u16, t: f32) -> Vec3 {
        let (a, b) = self.edge_coefficients(edge);
        let e = &self.edges[edge as usize];
        let v0 = &self.vertices[e.from as usize];
        let c = v0.tangent * e.length();
        t * (t * (t * a + b) + c) + v0.position
    }

    /// Curve parameter of the point on an edge nearest to `p` (FUN_005021D8): a sweep in steps of 10 m worth of t,
    /// then three refinements, each with 0.4 times the step over twice the step either side of the best so far.
    pub fn nearest_t(&self, edge: u16, p: Vec3) -> f32 {
        let (a, b) = self.edge_coefficients(edge);
        let e = &self.edges[edge as usize];
        let v0 = &self.vertices[e.from as usize];
        let len = e.length();
        let c = v0.tangent * len;
        let mut step = 10.0 / len;
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        let mut best_t = 0.0f32;
        for _ in 0..4 {
            let mut best = f32::MAX;
            let mut t = lo;
            while t <= hi {
                let d = (t * (t * (t * a + b) + c) + v0.position) - p;
                let d2 = d.length_squared();
                if d2 < best {
                    best = d2;
                    best_t = t;
                }
                t += step;
            }
            step *= 0.4;
            lo = (best_t - (step + step)).max(0.0);
            hi = (best_t + step + step).min(1.0);
        }
        best_t
    }
}

fn parse_road(b: &[u8]) -> Result<Road> {
    let mut p = 0;
    let take = |p: &mut usize, n: usize| -> Result<&[u8]> {
        let s = b.get(*p..*p + n).context("road record past end of chunk")?;
        *p += n;
        Ok(s)
    };
    // Name: an s16 length, then length + 1 bytes (with the terminating zero).
    let len = i16_at(take(&mut p, 2)?, 0).max(0) as usize;
    let raw = take(&mut p, len + 1)?;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    let name = String::from_utf8_lossy(&raw[..end]).into_owned();
    let kind = take(&mut p, 1)?[0];
    let f = take(&mut p, 8)?;
    let unknown_08 = [f32_at(f, 0), f32_at(f, 4)];
    let unknown_18 = f32_at(take(&mut p, 4)?, 0);
    // Counts are read as s16 and stored as bytes.
    let n = (i16_at(take(&mut p, 2)?, 0) as u16 & 0xFF) as usize;
    let e = take(&mut p, n * 2)?;
    let edges = (0..n).map(|i| u16_at(e, i * 2)).collect();
    let n = (i16_at(take(&mut p, 2)?, 0) as u16 & 0xFF) as usize;
    let l = take(&mut p, n * 2)?;
    let links = (0..n).map(|i| u16_at(l, i * 2)).collect();
    Ok(Road { name, kind, unknown_08, unknown_18, edges, links })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny graph: two vertices 10 m apart joined by one 10 m straight edge in road 0.
    pub(crate) fn sample() -> Vec<u8> {
        let mut d = b"TSV1".to_vec();
        let mut chunk = |tag: u16, payload: &[u8]| {
            d.extend_from_slice(&tag.to_le_bytes());
            d.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            d.extend_from_slice(payload);
        };
        let mut counts = Vec::new();
        for c in [2i16, 1, 1, 0, 0] {
            counts.extend_from_slice(&c.to_le_bytes());
        }
        chunk(0x4100, &counts);
        let mut verts = Vec::new();
        for (x, first, n) in [(0.0f32, 0u16, 1u8), (10.0, 0, 0)] {
            for f in [x, 0.0, 0.0, 1.0, 0.0, 0.0] {
                verts.extend_from_slice(&f.to_le_bytes());
            }
            verts.extend_from_slice(&first.to_le_bytes());
            verts.push(n);
            verts.push(0);
        }
        chunk(0x4101, &verts);
        let mut edges = Vec::new();
        for v in [0u16, 1, 0, 0, 100, 0, 0, 0, 0] {
            edges.extend_from_slice(&v.to_le_bytes());
        }
        edges.extend_from_slice(&[0, 0]);
        chunk(0x4109, &edges);
        let mut road = Vec::new();
        road.extend_from_slice(&3i16.to_le_bytes());
        road.extend_from_slice(b"rr\0\0");
        road.push(3);
        road.extend_from_slice(&[0; 12]);
        road.extend_from_slice(&1i16.to_le_bytes());
        road.extend_from_slice(&0u16.to_le_bytes());
        road.extend_from_slice(&0i16.to_le_bytes());
        chunk(0x4107, &road);
        d
    }

    #[test]
    fn parses_chunks_and_evaluates_curves() {
        let g = RoadGraph::parse(&sample()).unwrap();
        assert_eq!(g.vertices.len(), 2);
        assert_eq!(g.edges[0].length(), 10.0);
        assert_eq!(g.roads[0].kind, 3);
        assert_eq!(g.roads[0].edges, vec![0]);
        // A straight edge with unit tangents along x is linear in t.
        assert!((g.edge_point(0, 0.5) - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-4);
        assert!((g.nearest_t(0, Vec3::new(3.0, 1.0, 0.0)) - 0.3).abs() < 0.01);
        assert_eq!(g.first_edge_from(0), Some(0));
        assert_eq!(g.first_edge_from(1), None);
    }
}

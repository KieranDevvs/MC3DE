//! The navigator's corridor (AI-03, opponent-ai.md "Corridor and spline classes"): the strip of road the racer's
//! spline plans through, built from the route window by FUN_004097B8 into 0x10-byte cells (left x / z, right x / z;
//! FUN_005A8CD0, with the midline direction +0x20C and length +0x304 per segment, FUN_005A8D60), and the lookups the
//! spline uses: the nearest midline segment (FUN_005A9260), the position along it (FUN_005A93F8) and the point in a
//! cell (FUN_005A8F70 / FUN_005B13D0).
//!
//! Not yet used for driving: the spline (FUN_005B55F8) that turns it into the goal is still to port (GU-54).
#![allow(dead_code)]

use crate::ai_route::Waypoint;

/// One cell edge pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub left: [f32; 2],
    pub right: [f32; 2],
}

impl Cell {
    pub fn mid(&self) -> [f32; 2] {
        [(self.left[0] + self.right[0]) * 0.5, (self.left[1] + self.right[1]) * 0.5]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Corridor {
    pub cells: Vec<Cell>,
    /// Per segment i (cell i → i + 1): the unit midline direction (+0x20C) and its length (+0x304).
    pub dirs: Vec<[f32; 2]>,
    pub lens: Vec<f32>,
}

fn norm(v: [f32; 2], fallback: [f32; 2]) -> [f32; 2] {
    let l2 = v[0] * v[0] + v[1] * v[1];
    if l2 < 1e-12 {
        fallback
    } else {
        let k = 1.0 / l2.sqrt();
        [v[0] * k, v[1] * k]
    }
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

impl Corridor {
    /// FUN_004097B8: the list is the last passed waypoint (when the window has one) then the window's. For each
    /// waypoint but the last, the edges lie ±w along the direction m that bends the waypoint's own direction toward
    /// the bisector of the legs in (from the previous, or back along the leg out for the first) and out. The width
    /// is w = hw·(1 − 0.29289323·(−d·c)) (minus 0.75 unless the waypoint's kind is 2), then max(w, 1)·(g·width +
    /// (1 − g)·hw) / hw with g = |m·dir|, the first widened by min(0.3 w, 1). The last waypoint's edges are ±hw
    /// across the direction to the previous cell's middle; a single waypoint gives a zero-width cell.
    pub fn build(list: &[Waypoint]) -> Corridor {
        let n = list.len();
        let mut cells = vec![Cell { left: [0.0; 2], right: [0.0; 2] }; n];
        for i in 0..n.saturating_sub(1) {
            let p = [list[i].x, list[i].z];
            let q = [list[i + 1].x, list[i + 1].z];
            let out = [q[0] - p[0], q[1] - p[1]];
            let d = norm(out, [1.0, 0.0]);
            let back = if i < 1 { [-out[0], -out[1]] } else { [list[i - 1].x - p[0], list[i - 1].z - p[1]] };
            let c = norm(back, [1.0, 0.0]);
            let a = norm([c[1] - d[1], d[0] - c[0]], [1.0, 0.0]);
            let turn = -dot(d, c);
            let hw = list[i].half_width;
            let mut w = hw * (turn * -0.29289323 + 1.0);
            if list[i].kind != 2 {
                w -= 0.75;
            }
            let wd = list[i].dir;
            let g = dot(a, wd).abs();
            let s = if 0.0 < list[i].radius / hw { g * (list[i].radius / hw).sqrt() } else { 0.0 };
            let mut v1 = [(s + 0.001) * wd[0], (s + 0.001) * wd[1]];
            if dot(v1, a) < 0.0 {
                v1 = [-v1[0], -v1[1]];
            }
            let h = (1.0 - g * g) + 0.001;
            let mut v2 = [-h * wd[1], h * wd[0]];
            if dot(v2, a) < 0.0 {
                v2 = [-v2[0], -v2[1]];
            }
            let m = norm([v1[0] + v2[0], v1[1] + v2[1]], [0.0, 0.0]);
            let g2 = dot(m, wd).abs();
            let mut w = w.max(1.0) * (g2 * list[i].radius + (1.0 - g2) * hw) / hw;
            if i < 1 {
                w += (w * 0.3).min(1.0);
            }
            cells[i] = Cell { left: [p[0] + w * m[0], p[1] + w * m[1]], right: [p[0] - w * m[0], p[1] - w * m[1]] };
        }
        if n == 1 {
            cells[0] = Cell { left: [list[0].x, list[0].z], right: [list[0].x, list[0].z] };
        } else if 1 < n {
            let mid = cells[n - 2].mid();
            let p = [list[n - 1].x, list[n - 1].z];
            let d = norm([mid[0] - p[0], mid[1] - p[1]], [1.0, 0.0]);
            let perp = [-d[1], d[0]];
            let hw = list[n - 1].half_width;
            cells[n - 1] = Cell { left: [p[0] - hw * perp[0], p[1] - hw * perp[1]], right: [p[0] + hw * perp[0], p[1] + hw * perp[1]] };
        }
        let mut c = Corridor { cells, dirs: Vec::new(), lens: Vec::new() };
        c.refresh();
        c
    }

    /// FUN_005A8D60 for every segment.
    fn refresh(&mut self) {
        self.dirs.clear();
        self.lens.clear();
        for w in self.cells.windows(2) {
            let (a, b) = (w[0].mid(), w[1].mid());
            let v = [b[0] - a[0], b[1] - a[1]];
            let l = (v[0] * v[0] + v[1] * v[1]).sqrt();
            self.lens.push(l);
            self.dirs.push(if 0.0 < l { [v[0] / l, v[1] / l] } else { v });
        }
    }

    /// FUN_005A9260: the segment whose midline passes nearest `p` (x / z), or None with fewer than two cells.
    pub fn nearest_segment(&self, p: [f32; 2]) -> Option<usize> {
        let mut best = (f32::MAX, None);
        for i in 0..self.cells.len().saturating_sub(1) {
            let (a, b) = (self.cells[i].mid(), self.cells[i + 1].mid());
            let t = project(a, [b[0] - a[0], b[1] - a[1]], p);
            let c = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let d = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt();
            if d < best.0 {
                best = (d, Some(i));
            }
        }
        best.1
    }

    /// FUN_005A93F8: the position of `p` along segment `i`'s midline, clamped to 0..1 (FUN_0023A788).
    pub fn along(&self, i: usize, p: [f32; 2]) -> f32 {
        let (a, b) = (self.cells[i].mid(), self.cells[i + 1].mid());
        project(a, [b[0] - a[0], b[1] - a[1]], p)
    }

    /// The midline point at `p`'s position along its nearest segment (FUN_005AFE98's cross point).
    pub fn centre_at(&self, p: [f32; 2]) -> Option<[f32; 2]> {
        let i = self.nearest_segment(p)?;
        let t = self.along(i, p);
        let (a, b) = (self.cells[i].mid(), self.cells[i + 1].mid());
        Some([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
    }

    /// FUN_005A8F70: whether `p` is inside cell quad `i` (between its left and right walls and the two cross
    /// edges, FUN_005B13D0's same-side tests).
    pub fn contains(&self, i: usize, p: [f32; 2]) -> bool {
        let (c0, c1) = (self.cells[i], self.cells[i + 1]);
        same_side(c0.left, c1.left, c0.right, p) && same_side(c0.right, c1.right, c0.left, p)
    }
}

/// FUN_0023A788: the clamped parameter of `p` on the segment from `a` along `v`.
fn project(a: [f32; 2], v: [f32; 2], p: [f32; 2]) -> f32 {
    let k = (p[0] - a[0]) * v[0] + (p[1] - a[1]) * v[1];
    if k <= 0.0 {
        0.0
    } else {
        let l2 = v[0] * v[0] + v[1] * v[1];
        if k < l2 { k / l2 } else { 1.0 }
    }
}

/// FUN_005B13D0: whether `c` and `d` lie on the same side of the line a–b.
fn same_side(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let s = |q: [f32; 2]| -(b[1] - a[1]) * (q[0] - a[0]) + (b[0] - a[0]) * (q[1] - a[1]);
    (s(c) < 0.0) == (s(d) < 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(x: f32, z: f32) -> Waypoint {
        Waypoint { x, z, dir: [1.0, 0.0], radius: 8.0, half_width: 8.0, scale: 1.0, speed: 1.0, stop: false, kind: 1 }
    }

    #[test]
    fn straight_corridor_is_symmetric() {
        let c = Corridor::build(&[wp(0.0, 0.0), wp(0.0, -50.0), wp(0.0, -100.0)]);
        assert_eq!(c.cells.len(), 3);
        for cell in &c.cells {
            let m = cell.mid();
            assert!(m[0].abs() < 1e-3, "{cell:?}");
            assert!((cell.left[0] - cell.right[0]).abs() > 1.0, "{cell:?}");
        }
        assert_eq!(c.nearest_segment([3.0, -70.0]), Some(1));
        assert!((c.along(1, [3.0, -75.0]) - 0.5).abs() < 1e-3);
        let p = c.centre_at([3.0, -75.0]).unwrap();
        assert!(p[0].abs() < 1e-3 && (p[1] + 75.0).abs() < 1e-3);
        assert!(c.contains(0, [0.5, -20.0]));
        assert!(!c.contains(0, [40.0, -20.0]));
    }
}

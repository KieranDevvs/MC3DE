//! The lightning bolt FUN_001D2CD8 (particles.md "Lightning bolts"): a recursive midpoint subdivision of a segment
//! with its own random generator (DAT_00694E00), coloured by each point's distance from a front that moves along it,
//! drawn as two crossed camera-facing ribbons of `fx_lightning`, with branches from random points. Shared by the
//! Shield's rings (FUN_002F50B8) and the shot draw (FUN_002F1360).

use glam::{Mat4, Vec3, Vec4};

/// One drawn bolt (FUN_001D2590): its points (world) and their colours (0..1 floats, before the GS packing).
#[derive(Clone, Debug, PartialEq)]
pub struct Bolt {
    pub points: Vec<Vec3>,
    pub colors: Vec<Vec4>,
    /// DAT_00614670: the ribbons' half width (the width argument × 0.2).
    pub half_width: f32,
}

/// FUN_001D2CD8's arguments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltArgs {
    /// Argument 1 (DAT_0061467C → DAT_00614674): where the colour front is along the bolt, 0..1.
    pub front: f32,
    /// Argument 2: the ribbons' width (× 0.2).
    pub width: f32,
    /// The ends in the matrix's space.
    pub a: Vec3,
    pub b: Vec3,
    /// The matrix (its rows and position).
    pub matrix: Mat4,
    /// The colours at the front and far from it.
    pub near: Vec4,
    pub far: Vec4,
    /// The subdivision depth (DAT_00614660).
    pub depth: i32,
    /// The generator's seed (DAT_00694E00).
    pub seed: i32,
    /// The branch count; each branch has one fewer.
    pub branches: i32,
    /// Argument 11: the bend, turned by the matrix (DAT_00694E30): added to the first midpoint, or with `flag` to
    /// the first branch's end.
    pub bend: Vec3,
    /// Argument 12 (DAT_00694E40): the midpoint jitter's scale per axis.
    pub jitter: Vec3,
    /// Argument 13: the branch ends are jittered too.
    pub jitter_ends: bool,
    /// Argument 14 (DAT_00614684).
    pub flag: bool,
}

/// The routine's globals, shared by the recursion as in the game.
#[derive(Default)]
struct State {
    rand: i32,
    amp: f32,
    level: i32,
    depth: i32,
    points: Vec<Vec3>,
    bend: Vec3,
    jitter: Vec3,
    flag: bool,
    front_in: f32,
    front: f32,
    norm: f32,
    near: Vec4,
    far: Vec4,
    half_width: f32,
}

impl State {
    /// The LCG at DAT_00694E00: x · 0x343FD + 0x269EC3, ((x >> 16) & 0x7FFF) / 32768.
    fn rand(&mut self) -> f32 {
        self.rand = self.rand.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        ((self.rand >> 16) & 0x7FFF) as f32 * 3.0517578e-05
    }

    /// FUN_001D2248: halve the amplitude; past the depth keep `p`, else the midpoint (with the bend at the first
    /// level unless the flag is set) jittered by (2r − 1) · amplitude · the scale on each axis, and both halves.
    fn subdivide(&mut self, p: Vec3, q: Vec3) {
        self.amp *= 0.5;
        let level = self.level + 1;
        if self.depth < level {
            self.amp += self.amp;
            self.points.push(p);
            return;
        }
        let mut m = p + (q - p) * 0.5;
        if level == 1 && !self.flag {
            m += self.bend;
        }
        let (r1, r2, r3) = (self.rand() - 0.5, self.rand() - 0.5, self.rand() - 0.5);
        m += Vec3::new((r1 + r1) * self.amp * self.jitter.x, (r2 + r2) * self.amp * self.jitter.y, (r3 + r3) * self.amp * self.jitter.z);
        self.level = level;
        self.subdivide(p, m);
        self.subdivide(m, q);
        self.amp += self.amp;
        self.level -= 1;
    }

    /// FUN_001D2B40: point `i`'s colour, from near to far by its squared distance from the front (the first point +
    /// (the last − the first) · DAT_00614674) over DAT_00614678, kept to [0, 1].
    fn color(&self, i: usize) -> Vec4 {
        let (first, last) = (self.points[0], self.points[self.points.len() - 1]);
        let d = self.points[i] - (first + (last - first) * self.front);
        let mut t = d.length_squared() / self.norm;
        if !(t <= 1.0) {
            t = 1.0;
        }
        if t < 0.0 {
            t = 0.0;
        }
        self.near + (self.far - self.near) * t
    }
}

/// FUN_001D2CD8: the bolts drawn, the main one first, then each branch's (depth-first).
pub fn lightning(args: &BoltArgs) -> Vec<Bolt> {
    let mut st = State::default();
    let mut out = Vec::new();
    run(&mut st, args, &mut out);
    out
}

fn run(st: &mut State, x: &BoltArgs, out: &mut Vec<Bolt>) {
    st.flag = x.flag;
    st.near = x.near;
    st.far = x.far;
    st.half_width = x.width * 0.2;
    let span = (x.a - x.b).length_squared();
    st.amp = if 0.0 < span { span.sqrt() * 0.3 } else { 0.0 };
    st.level = 0;
    st.points.clear();
    st.jitter = x.jitter;
    st.norm = span * 0.5;
    let a = x.matrix.transform_point3(x.a);
    let b = x.matrix.transform_point3(x.b);
    st.bend = x.matrix.transform_vector3(x.bend);
    st.depth = x.depth;
    st.front_in = x.front;
    st.rand = x.seed;
    st.subdivide(a, b);
    st.points.push(b);
    // FUN_001D2B28.
    st.front = st.front_in;
    // FUN_001D2590.
    let n = st.points.len();
    out.push(Bolt { points: st.points.clone(), colors: (0..n).map(|i| st.color(i)).collect(), half_width: st.half_width });
    if x.branches <= 0 {
        return;
    }
    // Each branch's start (a random point) and its colour there.
    let starts: Vec<(Vec3, Vec4)> = (0..x.branches)
        .map(|_| {
            let j = (st.rand() * (st.points.len() - 1) as f32) as usize;
            (st.points[j], st.color(j))
        })
        .collect();
    for &(start, near) in &starts {
        // The end: the main end, + the bend (still set only before the first branch's call), + a jitter by the
        // amplitude (left by the last call).
        let mut end = b;
        if st.flag {
            end += st.bend;
        }
        if x.jitter_ends {
            let (r1, r2, r3) = (st.rand() - 0.5, st.rand() - 0.5, st.rand() - 0.5);
            end += Vec3::new(r1 + r1, r2 + r2, r3 + r3) * st.amp;
        }
        let seed = (st.rand() * 65535.0) as i32;
        let branch = BoltArgs {
            front: 0.0,
            width: 1.0,
            a: start,
            b: end,
            matrix: Mat4::IDENTITY,
            near,
            far: x.far,
            depth: x.depth - 1,
            seed,
            branches: x.branches - 1,
            bend: Vec3::ZERO,
            jitter: st.jitter,
            jitter_ends: x.jitter_ends,
            flag: false,
        };
        run(st, &branch, out);
    }
}

/// FUN_001D2590's two strips for a bolt: each point ± the camera's y row · the half width (first) and ± its x row
/// (second), UVs (0, 0) / (1, 1), the colour packed as the GS takes it (rgb · 255 with the low bit cleared and halved,
/// alpha ((int)(a · 255) & 0xFF) + 1 >> 1), in PS2 scale (1.0 = 0x80). As triangles (two per segment).
pub fn ribbons(bolt: &Bolt, right: Vec3, up: Vec3) -> Vec<([Vec3; 3], [[f32; 2]; 3], [[f32; 4]; 3])> {
    let pack = |c: Vec4| {
        let rgb = |v: f32| ((((v * 255.0) as i32 & 0xFF) & 0xFE) >> 1) as f32 / 128.0;
        [rgb(c.x), rgb(c.y), rgb(c.z), (((((c.w * 255.0) as i32) & 0xFF) + 1) >> 1) as f32 / 128.0]
    };
    let mut tris = Vec::new();
    for off in [up * bolt.half_width, right * bolt.half_width] {
        let strip: Vec<(Vec3, [f32; 2], [f32; 4])> = bolt
            .points
            .iter()
            .zip(&bolt.colors)
            .flat_map(|(&p, &c)| [(p + off, [0.0, 0.0], pack(c)), (p - off, [1.0, 1.0], pack(c))])
            .collect();
        for w in strip.windows(3) {
            tris.push(([w[0].0, w[1].0, w[2].0], [w[0].1, w[1].1, w[2].1], [w[0].2, w[1].2, w[2].2]));
        }
    }
    tris
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> BoltArgs {
        BoltArgs {
            front: 0.0,
            width: 1.0,
            a: Vec3::ZERO,
            b: Vec3::new(0.0, 0.0, 4.0),
            matrix: Mat4::IDENTITY,
            near: Vec4::new(0.25, 0.25, 1.0, 1.0),
            far: Vec4::new(0.25, 0.25, 1.0, 0.0),
            depth: 4,
            seed: 1234,
            branches: 2,
            bend: Vec3::new(0.0, 2.0, 0.0),
            jitter: Vec3::ONE,
            jitter_ends: false,
            flag: false,
        }
    }

    /// Depth d gives 2^d + 1 points from a to b; branches give one bolt each, recursively (2 + 2·1 = 4 more).
    #[test]
    fn points_and_branches() {
        let bolts = lightning(&args());
        assert_eq!(bolts.len(), 1 + 2 + 2);
        assert_eq!(bolts[0].points.len(), 17);
        assert_eq!(bolts[0].points[0], Vec3::ZERO);
        assert_eq!(bolts[0].points[16], Vec3::new(0.0, 0.0, 4.0));
        assert_eq!(bolts[1].points.len(), 9);
        assert_eq!(bolts[2].points.len(), 5);
        assert_eq!(bolts[0].half_width, 0.2);
        // The front at the start: the first point near, alpha falling with the squared distance over |a − b|² / 2.
        assert_eq!(bolts[0].colors[0], Vec4::new(0.25, 0.25, 1.0, 1.0));
        assert_eq!(bolts[0].colors[16].w, 0.0);
    }

    /// Depth 1 with the jitter off: the midpoint is (a + b) / 2 + the bend.
    #[test]
    fn bend_at_the_first_midpoint() {
        let bolts = lightning(&BoltArgs { depth: 1, branches: 0, jitter: Vec3::ZERO, ..args() });
        assert_eq!(bolts[0].points, vec![Vec3::ZERO, Vec3::new(0.0, 2.0, 2.0), Vec3::new(0.0, 0.0, 4.0)]);
        let bolts = lightning(&BoltArgs { depth: 1, branches: 0, jitter: Vec3::ZERO, flag: true, ..args() });
        assert_eq!(bolts[0].points[1], Vec3::new(0.0, 0.0, 2.0));
    }

    #[test]
    fn ribbon_colour_packing() {
        let b = Bolt { points: vec![Vec3::ZERO, Vec3::Z], colors: vec![Vec4::new(0.25, 0.25, 1.0, 1.0); 2], half_width: 0.2 };
        let t = ribbons(&b, Vec3::X, Vec3::Y);
        assert_eq!(t.len(), 4);
        assert_eq!(t[0].0[0], Vec3::new(0.0, 0.2, 0.0));
        // 63 & 0xFE >> 1 = 31; 255 → 127; alpha (255 + 1) >> 1 = 128.
        assert_eq!(t[0].2[0], [31.0 / 128.0, 31.0 / 128.0, 127.0 / 128.0, 1.0]);
    }
}

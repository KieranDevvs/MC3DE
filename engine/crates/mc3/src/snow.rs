//! The "snow" object (R-16; docs/formats/weather.md "Snow"): the view's +0x88, built with the rain object by
//! FUN_00511258 whenever the session weather is `rainy` (constructor FUN_00568640, loader FUN_00569B50 reading
//! `tune/weather/snow/<city>_<time>.snow`). It is the shipped game's falling precipitation: Detroit's file gives
//! `snowflake` sprites; every other city's gives `mcsheetrain` streaks (FUN_00511258 clears byte +0 outside Detroit,
//! which selects the quad path). Update FUN_005688E0 (gusts FUN_00568A18, particles FUN_00568118, from FUN_00512600
//! after the rain's update, with the rain centre +0x1474 copied into +0xA4); draw FUN_00568BF0 (0x511CC0, after the
//! rain's splashes, skipped while the rain object is under cover).

use crate::sound::GameRand;
use glam::{Vec3, Vec4};

/// The `.snow` keys FUN_00569B50 reads, with FUN_00568640 / FUN_00567D08's defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct SnowTune {
    /// `On=` (+0x148): read and stored, never read again.
    pub on: bool,
    /// `Amount=`: particles per cube (28 is turned into 20; 4000 without a `SnowStorm` header).
    pub amount: usize,
    /// `Stride=` (+0x8C): the cube grid is Stride × Stride.
    pub stride: usize,
    /// `XVarence=` / `ZVarence=` (cube +0x24 / +0x28): the particles' half-spread; the grid spacing is twice them.
    pub x_var: f32,
    pub z_var: f32,
    /// `BirthHeightMod=` (+0x90) / `DeathHeightMod=` (+0x94): above / below the centre's y.
    pub birth_mod: f32,
    pub death_mod: f32,
    /// `BirthHeightVar=` (cube +0x30).
    pub birth_var: f32,
    /// `Velocity=` / `VelocityVar=` (cube +0x0C / +0x18).
    pub velocity: Vec3,
    pub velocity_var: Vec3,
    /// `Flutter=` (cube +0x3C).
    pub flutter: f32,
    /// `WindPower=` (+0x68, optional; default 0).
    pub wind_power: f32,
    /// `Gravity=` (+0x80), added to each particle's y velocity every step.
    pub gravity: f32,
    /// `Wind=` (+0x50); its x is replaced by the gust every update.
    pub wind: Vec3,
    /// `ExpDampening=` (+0x84): scales the x / z velocity every step.
    pub exp_dampening: f32,
    /// `ThresholdX=` / `ThresholdZ=` (+0x134 / +0x138): how far the centre may leave the grid's before it shifts.
    pub threshold_x: f32,
    pub threshold_z: f32,
    /// `Size=` (+0xF4).
    pub size: f32,
    /// `SkewScaler=` (+0xF8, optional; default 0).
    pub skew: f32,
    /// `Color=` (+0xD0).
    pub color: Vec4,
    /// `Texture=` (+0x114).
    pub texture: String,
}

impl SnowTune {
    /// FUN_00568640 / FUN_00567D08 with FUN_00569B50's pre-read values (no `SnowStorm` header).
    pub fn defaults() -> SnowTune {
        SnowTune {
            on: false,
            amount: 4000,
            stride: 4,
            x_var: 5.0,
            z_var: 5.0,
            birth_mod: 1.0,
            death_mod: -12.0,
            birth_var: 5.0,
            velocity: Vec3::ZERO,
            velocity_var: Vec3::ZERO,
            flutter: 0.05,
            wind_power: 0.0,
            gravity: -0.01,
            wind: Vec3::ZERO,
            exp_dampening: 1.0,
            threshold_x: 5.0,
            threshold_z: 5.0,
            size: f32::from_bits(0x3D178D50),
            skew: 0.0,
            color: Vec4::ONE,
            texture: "snowflake".into(),
        }
    }

    /// FUN_00569B50: `SnowStorm` then the keys in a fixed order (`WindPower=` and `SkewScaler=` optional).
    pub fn parse(text: &str) -> SnowTune {
        let mut t = SnowTune::defaults();
        let mut tok = text.split_whitespace().peekable();
        if tok.next() != Some("SnowStorm") {
            return t;
        }
        let mut key = |k: &str, n: usize| -> Option<Vec<f32>> {
            if tok.peek() != Some(&k) {
                return None;
            }
            tok.next();
            Some((0..n).filter_map(|_| tok.next().and_then(|v| v.parse::<f32>().ok())).collect())
        };
        let one = |v: Option<Vec<f32>>| v.and_then(|v| v.first().copied());
        let three = |v: Option<Vec<f32>>| v.filter(|v| v.len() == 3).map(|v| Vec3::new(v[0], v[1], v[2]));
        one(key("NumCubes=", 1));
        if let Some(v) = one(key("On=", 1)) {
            t.on = v as i32 == 1;
        }
        if let Some(v) = one(key("Amount=", 1)) {
            t.amount = v as usize;
        }
        if let Some(v) = one(key("Stride=", 1)) {
            t.stride = v as usize;
        }
        t.x_var = one(key("XVarence=", 1)).unwrap_or(t.x_var);
        t.z_var = one(key("ZVarence=", 1)).unwrap_or(t.z_var);
        t.birth_mod = one(key("BirthHeightMod=", 1)).unwrap_or(t.birth_mod);
        t.birth_var = one(key("BirthHeightVar=", 1)).unwrap_or(t.birth_var);
        t.death_mod = one(key("DeathHeightMod=", 1)).unwrap_or(t.death_mod);
        t.velocity = three(key("Velocity=", 3)).unwrap_or(t.velocity);
        t.velocity_var = three(key("VelocityVar=", 3)).unwrap_or(t.velocity_var);
        t.flutter = one(key("Flutter=", 1)).unwrap_or(t.flutter);
        t.wind_power = one(key("WindPower=", 1)).unwrap_or(t.wind_power);
        t.gravity = one(key("Gravity=", 1)).unwrap_or(t.gravity);
        t.wind = three(key("Wind=", 3)).unwrap_or(t.wind);
        t.exp_dampening = one(key("ExpDampening=", 1)).unwrap_or(t.exp_dampening);
        one(key("ProjectMe=", 1));
        t.threshold_x = one(key("ThresholdX=", 1)).unwrap_or(t.threshold_x);
        t.threshold_z = one(key("ThresholdZ=", 1)).unwrap_or(t.threshold_z);
        t.size = one(key("Size=", 1)).unwrap_or(t.size);
        t.skew = one(key("SkewScaler=", 1)).unwrap_or(0.0);
        for k in ["S1=", "S2=", "C1=", "C2=", "T="] {
            one(key(k, 1));
        }
        if let Some(v) = key("Color=", 4).filter(|v| v.len() == 4) {
            t.color = Vec4::new(v[0], v[1], v[2], v[3]);
        }
        if tok.next() == Some("Texture=") {
            if let Some(name) = tok.next() {
                t.texture = name.chars().take(20).collect();
            }
        }
        if t.amount == 28 {
            t.amount = 20;
        }
        t
    }

    /// The packed colour +0xF0: RGB (int)(c · 255) bytes, alpha ((int)(a · 255) + 1) >> 1.
    pub fn packed_color(&self) -> [u8; 4] {
        let b = |v: f32| ((v * 255.0) as i32 & 0xFF) as u8;
        let c = self.color;
        [b(c.x), b(c.y), b(c.z), (((((c.w * 255.0) as i32) & 0xFF) + 1) >> 1) as u8]
    }
}

/// One particle record (0x18 bytes: position, velocity).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Particle {
    pub position: Vec3,
    pub velocity: Vec3,
}

/// The cube record (+0x04, 0x48 bytes; the files' `NumCubes` is ignored and the count is always 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    /// +0x00: the respawn centre's x / z (never written: 0; the grid entries carry the offsets).
    pub centre: Vec3,
    /// +0x0C: the velocity every particle step adds (the file's `Velocity=` until the first update, then the wind).
    pub velocity: Vec3,
    pub velocity_var: Vec3,
    pub x_var: f32,
    pub z_var: f32,
    /// +0x2C / +0x30 / +0x34: respawn height and spread, and the height below which a particle respawns.
    pub birth: f32,
    pub birth_var: f32,
    pub death: f32,
    pub flutter: f32,
    pub particles: Vec<Particle>,
}

/// rand · (hi − lo) + lo as the game computes it (r in [0, 1) from the shared generator).
fn spread(rand: &mut GameRand, lo: f32, hi: f32) -> f32 {
    rand.next() as f32 * 3.0517578e-05 * (hi - lo) + lo
}

impl Cube {
    /// FUN_00567DC8's spawn and FUN_00568118's respawn: position in the cube's box, velocity ± `VelocityVar`.
    fn spawn(&self, rand: &mut GameRand) -> Particle {
        let (c, v) = (self.centre, self.velocity_var);
        let x = spread(rand, c.x - self.x_var, c.x + self.x_var);
        let z = spread(rand, c.z - self.z_var, c.z + self.z_var);
        let y = spread(rand, self.birth - self.birth_var, self.birth + self.birth_var);
        let w = self.velocity;
        let vx = w.x + spread(rand, w.x - v.x, w.x + v.x);
        let vy = w.y + spread(rand, w.y - v.y, w.y + v.y);
        let vz = w.z + spread(rand, w.z - v.z, w.z + v.z);
        Particle { position: Vec3::new(x, y, z), velocity: Vec3::new(vx, vy, vz) }
    }

    /// FUN_00568118(dt): per particle, last first: flutter x / z, gravity, the cube velocity, the x / z dampening,
    /// the move, and a respawn below the death height or above the birth band.
    pub fn step(&mut self, dt: f32, gravity: f32, dampening: f32, rand: &mut GameRand) {
        for i in (0..self.particles.len()).rev() {
            let f = self.flutter;
            let mut p = self.particles[i];
            p.velocity.x += spread(rand, -f, f);
            p.velocity.z += spread(rand, -f, f);
            p.velocity.y += gravity;
            p.velocity += self.velocity;
            p.velocity.x *= dampening;
            p.velocity.z *= dampening;
            p.position += p.velocity * dt;
            if p.position.y < self.death || self.birth + self.birth_var < p.position.y {
                p = self.spawn(rand);
            }
            self.particles[i] = p;
        }
    }
}

/// The snow object's run-time state.
#[derive(Clone, Debug, PartialEq)]
pub struct Snow {
    pub tune: SnowTune,
    pub cube: Cube,
    /// Byte +0: draw the particles as point sprites (FUN_0052D098); FUN_00511258 clears it outside Detroit.
    pub sprites: bool,
    /// +0x88: the first draw still has to centre the grid and pre-warm the particles.
    pub first: bool,
    /// +0xB4: the grid entries' (x, z) offsets in list order (row-major, z rows of x columns).
    pub grid: Vec<(f32, f32)>,
    /// +0x74: the grid's centre.
    pub grid_centre: Vec3,
    /// +0x5C / +0x60 / +0x64: the gust timer, the gust and 1 / its start.
    pub gust_timer: f32,
    pub gust: f32,
    pub gust_inv: f32,
    /// +0x50: the wind (x by the gust).
    pub wind: Vec3,
}

impl Snow {
    /// FUN_00568640 + FUN_00569B50: one cube of `Amount` particles, a `Stride`² grid spaced 2 · `XVarence` /
    /// 2 · `ZVarence` about the origin. `sprites`: Detroit (FUN_00511258 clears byte +0 for every other city).
    pub fn new(tune: SnowTune, sprites: bool, rand: &mut GameRand) -> Snow {
        let mut cube = Cube {
            centre: Vec3::ZERO,
            velocity: tune.velocity,
            velocity_var: tune.velocity_var,
            x_var: tune.x_var,
            z_var: tune.z_var,
            birth: 5.0,
            birth_var: tune.birth_var,
            death: -5.0,
            flutter: tune.flutter,
            particles: Vec::new(),
        };
        let mut particles = vec![Particle::default(); tune.amount];
        for p in particles.iter_mut().rev() {
            *p = cube.spawn(rand);
        }
        cube.particles = particles;
        let n = tune.stride;
        let (sx, sz) = (tune.x_var + tune.x_var, tune.z_var + tune.z_var);
        let x0 = -tune.x_var * (n as f32 - 1.0);
        let mut z = -tune.x_var * (n as f32 - 1.0);
        let mut grid = Vec::with_capacity(n * n);
        for _ in 0..n {
            let mut x = x0;
            for _ in 0..n {
                grid.push((x, z));
                x += sx;
            }
            z += sz;
        }
        Snow { wind: tune.wind, tune, cube, sprites, first: true, grid, grid_centre: Vec3::ZERO, gust_timer: 10.0, gust: 0.0, gust_inv: 0.0 }
    }

    /// FUN_00568A18: a new gust every 1..3 s (2..6 long), else the wind's x is ± `WindPower` × the gust's remaining
    /// fraction (negative on 20 of 101 draws).
    pub fn gusts(&mut self, dt: f32, rand: &mut GameRand) {
        self.gust_timer -= dt;
        if self.gust_timer <= 0.0 {
            let r = rand.next() as f32 * 3.0517578e-05;
            self.gust_timer = r + r + 1.0;
            self.gust = rand.next() as f32 * 3.0517578e-05 * 4.0 + 2.0;
            self.gust_inv = 1.0 / self.gust;
            return;
        }
        self.gust = (self.gust - dt).max(0.0);
        let w = (self.tune.wind_power - 0.0) * self.gust * self.gust_inv + 0.0;
        self.wind.x = if rand.next() % 101 < 20 { -w } else { w };
    }

    /// FUN_005688E0: the gusts, then the cube's velocity is set to the wind and its particles stepped by `dt`.
    pub fn update(&mut self, dt: f32, rand: &mut GameRand) {
        self.gusts(dt, rand);
        self.cube.velocity = self.wind;
        self.cube.step(dt, self.tune.gravity, self.tune.exp_dampening, rand);
    }

    /// FUN_00568BF0's state part, with the rain centre `centre` (+0xA4 → +0x13C): the first draw moves the grid by
    /// the centre and runs 500 steps of 0.1 s; then the grid's rows / columns are rotated while the centre is more
    /// than the threshold from the grid's centre, and the birth / death heights follow the centre's y.
    pub fn follow(&mut self, centre: Vec3, rand: &mut GameRand) {
        let (sx, sz, n) = (self.tune.x_var + self.tune.x_var, self.tune.z_var + self.tune.z_var, self.tune.stride);
        let heights = |s: &mut Snow| {
            s.cube.birth = centre.y + s.tune.birth_mod;
            s.cube.death = centre.y + s.tune.death_mod;
        };
        if self.first {
            // FUN_005695A8.
            let d = centre - self.grid_centre;
            for g in &mut self.grid {
                g.0 += d.x;
                g.1 += d.z;
            }
            self.grid_centre = centre;
            self.first = false;
            heights(self);
            for _ in 0..500 {
                self.cube.step(0.1, self.tune.gravity, self.tune.exp_dampening, rand);
            }
        }
        let shift = n as f32;
        // FUN_00569690: the last column moves to the front.
        while centre.x < self.grid_centre.x - self.tune.threshold_x {
            for row in self.grid.chunks_mut(n) {
                row[n - 1].0 -= shift * sx;
                row.rotate_right(1);
            }
            self.grid_centre.x -= sx;
        }
        // FUN_005697A0: the first column moves to the back.
        while self.grid_centre.x + self.tune.threshold_x < centre.x {
            for row in self.grid.chunks_mut(n) {
                row[0].0 += shift * sx;
                row.rotate_left(1);
            }
            self.grid_centre.x += sx;
        }
        // FUN_00569898: the last row moves to the front.
        while centre.z < self.grid_centre.z - self.tune.threshold_z {
            let last = self.grid.len() - n;
            self.grid[last..].iter_mut().for_each(|g| g.1 -= shift * sz);
            self.grid.rotate_right(n);
            self.grid_centre.z -= sz;
        }
        // FUN_005699A8: the first row moves to the back.
        while self.grid_centre.z + self.tune.threshold_z < centre.z {
            self.grid[..n].iter_mut().for_each(|g| g.1 += shift * sz);
            self.grid.rotate_left(n);
            self.grid_centre.z += sz;
        }
        heights(self);
    }

    /// FUN_00568BF0's draw: per grid entry whose sphere (entry x, the centre's y, entry z; radius `XVarence` + 5)
    /// passes `visible`, each particle at (entry x, 0, entry z) + its position. Quad path (byte +0 clear): corners
    /// p ∓ R ∓ U (R, U = the camera's right / up × `Size`) with the top two shifted by −(vx, vy, 0) · `SkewScaler`,
    /// UVs (0, 0) / (1, 0) / (0, 1) / (1, 1), the packed colour as it is. Sprite path: FUN_0052D098 with radius
    /// `Size` (program 21: a view-aligned square of half-size 0.25 · `Size`), RGB halved by the program.
    /// Returns corners in strip order (bottom-left, bottom-right, top-left, top-right), UVs and the GS colour.
    pub fn quads(&self, centre_y: f32, right: Vec3, up: Vec3, visible: impl Fn(Vec3, f32) -> bool) -> Vec<([Vec3; 4], [[f32; 2]; 4], [u8; 4])> {
        let c = self.tune.packed_color();
        let mut out = Vec::new();
        for &(gx, gz) in &self.grid {
            if !visible(Vec3::new(gx, centre_y, gz), self.cube.x_var + 5.0) {
                continue;
            }
            for p in &self.cube.particles {
                let at = p.position + Vec3::new(gx, 0.0, gz);
                if self.sprites {
                    let (r, u) = (right * (0.25 * self.tune.size), up * (0.25 * self.tune.size));
                    let rgb = |v: u8| (v as f32 * 0.5) as u8;
                    out.push(([at - r + u, at + r + u, at - r - u, at + r - u], [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]], [rgb(c[0]), rgb(c[1]), rgb(c[2]), c[3]]));
                } else {
                    let (r, u) = (right * self.tune.size, up * self.tune.size);
                    let skew = Vec3::new(-p.velocity.x * self.tune.skew, -p.velocity.y * self.tune.skew, 0.0);
                    out.push(([at - r - u, at + r - u, at - r + u + skew, at + r + u + skew], [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]], c));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATLANTA: &str = "SnowStorm\nNumCubes= 1 \nOn= 1 \nAmount= 28 \nStride= 3 \nXVarence= 4.000000 \nZVarence= 4.000000 \nBirthHeightMod= 2.899995 \nBirthHeightVar= 5.099995 \nDeathHeightMod= -4.699891 \nVelocity= 0.017933\t-0.319996\t0.003989 \nVelocityVar= 3.399996\t0.000000\t0.000000 \nFlutter= 0.050000 \nWindPower= 0.019991 \nGravity= 0.079995 \nWind= 0.000000\t-0.319996\t0.003989 \nExpDampening= 1.000000 \nProjectMe= 5.000000 \nThresholdX= 5.000000 \nThresholdZ= 5.000000 \nSize= 1.270989 \nSkewScaler= 0.138995 \nS1= 0.000000 \nS2= 1.000000 \nC1= 0.500000 \nC2= 0.039985 \nT= 0.699984 \nColor= 0.329995\t0.319995\t0.319995\t0.359996 \nTexture= mcsheetrain";

    #[test]
    fn the_snow_file_is_read_in_its_fixed_order() {
        let t = SnowTune::parse(ATLANTA);
        assert!(t.on);
        assert_eq!((t.amount, t.stride, t.texture.as_str()), (20, 3, "mcsheetrain"), "Amount 28 becomes 20");
        assert_eq!((t.x_var, t.birth_mod, t.death_mod, t.wind_power, t.gravity), (4.0, 2.899995, -4.699891, 0.019991, 0.079995));
        assert_eq!((t.size, t.skew), (1.270989, 0.138995));
        assert_eq!(t.wind, Vec3::new(0.0, -0.319996, 0.003989));
        assert_eq!(t.packed_color(), [84, 81, 81, 46]);
        // Without the optional keys SkewScaler is 0 and WindPower keeps its default.
        let d = SnowTune::parse("SnowStorm\nNumCubes= 1\nOn= 0\nAmount= 500\nStride= 4\nXVarence= 5\nZVarence= 5\nBirthHeightMod= 0\nBirthHeightVar= 5\nDeathHeightMod= -4.5\nVelocity= 0 0 0\nVelocityVar= 0 0 0\nFlutter= 0.05\nGravity= -0.036\nWind= 0 0 0.004\nExpDampening= 1\nProjectMe= 5\nThresholdX= 5\nThresholdZ= 5\nSize= 0.031\nS1= 0\nS2= 1\nC1= 0.5\nC2= 0.04\nT= 0.7\nColor= 0.329 0.327 0.341 1.0\nTexture= snowflake");
        assert_eq!((d.on, d.amount, d.skew, d.wind_power, d.texture.as_str()), (false, 500, 0.0, 0.0, "snowflake"));
        assert_eq!(d.packed_color(), [83, 83, 86, 128]);
    }

    #[test]
    fn the_grid_starts_about_the_origin_and_follows_the_centre() {
        let mut s = Snow::new(SnowTune::parse(ATLANTA), false, &mut GameRand::new(1));
        assert_eq!(s.grid, vec![(-8.0, -8.0), (0.0, -8.0), (8.0, -8.0), (-8.0, 0.0), (0.0, 0.0), (8.0, 0.0), (-8.0, 8.0), (0.0, 8.0), (8.0, 8.0)]);
        s.follow(Vec3::new(100.0, 3.0, 50.0), &mut GameRand::new(1));
        assert_eq!((s.grid[0], s.grid_centre, s.first), ((92.0, 42.0), Vec3::new(100.0, 3.0, 50.0), false));
        assert_eq!((s.cube.birth, s.cube.death), (3.0 + 2.899995, 3.0 - 4.699891));
        // 5.5 m on in x: the first column (x 92) moves to the back, at 116.
        s.follow(Vec3::new(105.5, 3.0, 50.0), &mut GameRand::new(1));
        assert_eq!(s.grid_centre.x, 108.0);
        assert_eq!(&s.grid[..3], &[(100.0, 42.0), (108.0, 42.0), (116.0, 42.0)]);
        // Back in −z by 6: the last row (z 58) moves to the front, at 34.
        s.follow(Vec3::new(105.5, 3.0, 44.0), &mut GameRand::new(1));
        assert_eq!(s.grid_centre.z, 42.0);
        assert_eq!(&s.grid[..3], &[(100.0, 34.0), (108.0, 34.0), (116.0, 34.0)]);
        // And −x: the last column to the front.
        s.follow(Vec3::new(102.0, 3.0, 44.0), &mut GameRand::new(1));
        assert_eq!(s.grid_centre.x, 100.0);
        assert_eq!(&s.grid[..3], &[(92.0, 34.0), (100.0, 34.0), (108.0, 34.0)]);
    }

    #[test]
    fn a_step_adds_gravity_and_the_wind_and_respawns_below_the_death_height() {
        let mut c = Cube {
            centre: Vec3::ZERO,
            velocity: Vec3::new(0.0, -0.3, 0.0),
            velocity_var: Vec3::ZERO,
            x_var: 4.0,
            z_var: 4.0,
            birth: 10.0,
            birth_var: 1.0,
            death: 0.0,
            flutter: 0.0,
            particles: vec![Particle { position: Vec3::new(0.0, 5.0, 0.0), velocity: Vec3::new(1.0, -1.0, 0.0) }],
        };
        c.step(0.5, 0.1, 0.5, &mut GameRand::new(1));
        let p = c.particles[0];
        // vy = −1 + 0.1 − 0.3; vx damped by 0.5; then the move by dt.
        assert!((p.velocity - Vec3::new(0.5, -1.2, 0.0)).length() < 1e-6);
        assert!((p.position - Vec3::new(0.25, 4.4, 0.0)).length() < 1e-6);
        c.particles[0].position.y = 0.1;
        c.step(0.5, 0.1, 0.5, &mut GameRand::new(1));
        let p = c.particles[0];
        assert!((9.0..=11.0).contains(&p.position.y) && p.position.x.abs() <= 4.0 && p.velocity == Vec3::new(0.0, -0.6, 0.0), "respawned: {p:?}");
    }

    #[test]
    fn gusts_set_the_wind_x() {
        let mut s = Snow::new(SnowTune::parse(ATLANTA), false, &mut GameRand::new(1));
        s.gusts(10.0, &mut GameRand::new(7));
        assert!((1.0..3.0).contains(&s.gust_timer) && (2.0..6.0).contains(&s.gust) && s.wind.x == 0.0);
        let g = s.gust;
        s.gusts(0.5, &mut GameRand::new(7));
        assert!((s.wind.x.abs() - 0.019991 * (g - 0.5) / g).abs() < 1e-6);
    }

    #[test]
    fn quads_skew_their_top_by_the_velocity_and_sprites_halve_rgb() {
        let mut s = Snow::new(SnowTune::parse(ATLANTA), false, &mut GameRand::new(1));
        s.grid = vec![(10.0, 20.0)];
        s.cube.particles = vec![Particle { position: Vec3::new(1.0, 2.0, 3.0), velocity: Vec3::new(1.0, -10.0, 0.0) }];
        let q = s.quads(0.0, Vec3::X, Vec3::Y, |_, _| true);
        let (corners, uv, c) = q[0];
        let (p, k) = (Vec3::new(11.0, 2.0, 23.0), 1.270989);
        assert_eq!(corners[0], p - Vec3::new(k, k, 0.0));
        assert!((corners[3] - (p + Vec3::new(k, k, 0.0) + Vec3::new(-0.138995, 1.38995, 0.0))).length() < 1e-5);
        assert_eq!((uv[2], c), ([0.0, 1.0], [84, 81, 81, 46]));
        assert!(s.quads(0.0, Vec3::X, Vec3::Y, |_, r| r != 9.0).is_empty(), "the sphere is XVarence + 5");
        s.sprites = true;
        let (corners, _, c) = s.quads(0.0, Vec3::X, Vec3::Y, |_, _| true)[0];
        assert!((corners[1] - (p + Vec3::new(0.25 * k, 0.25 * k, 0.0))).length() < 1e-6);
        assert_eq!(c, [42, 40, 40, 46]);
    }
}

//! Rain (R-16; docs/formats/weather.md "Rain"): the view's `mcRain` object (constructor FUN_00564960, fields
//! FUN_00566700), its update FUN_00564F30 (from FUN_00512600) with the splash emitter FUN_00566240, and its draw
//! FUN_00564DF0 → FUN_00565DE8 (sprite program 4, MSCAL 2). This object draws only its 255 splash records (the falling
//! rain is `mc3::snow`'s object): the
//! falling drops' fields (`m_emitRate`, `m_emitSpeed`, `m_randVel`, `m_emitRand`, `m_length` and the shared statics
//! `m_maxParticles` ..) are registered and written but read by no code.

use crate::sound::GameRand;
use glam::{Vec3, Vec4};
use mc3_assets::tune::Tune;

/// The splash records at +0x38 (FUN_00565DE8 draws 255; the emitter wraps its index at 255).
pub const SPLASHES: usize = 255;

/// The tuned fields FUN_00565DE8 / FUN_00564F30 / FUN_00566240 read, with the constructor's defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainTune {
    /// `m_color` (+0x10): the splashes' RGB (its alpha is not read).
    pub color: Vec4,
    /// `m_emitRadius` (+0x34): the splash scatter half-width and the cover step.
    pub emit_radius: f32,
    /// `m_gustRate` (+0x144C).
    pub gust_rate: i32,
    /// `m_windDir` (+0x145C), degrees.
    pub wind_dir: f32,
    /// `m_windStrength` (+0x1460).
    pub wind_strength: f32,
    /// `m_gustStrength` (+0x1468), degrees.
    pub gust_strength: f32,
    pub splash_y_scale: f32,
    pub splash_rate: f32,
    pub splash_start_size: f32,
    pub splash_end_size: f32,
    pub splash_size_rate: f32,
    pub splash_alpha_rate: f32,
    pub splash_start_alpha: f32,
    /// `m_cameraVelocityMax` (+0x14A8).
    pub camera_velocity_max: f32,
    /// `m_moveForward` (+0x14AC).
    pub move_forward: f32,
    /// `m_active` (+0x14CC): the constructor sets it when the session weather is `rainy`.
    pub active: bool,
}

impl RainTune {
    /// FUN_00564960's defaults, `active` for the `rainy` weather.
    pub fn defaults(rainy: bool) -> RainTune {
        RainTune {
            color: Vec4::new(0.75, 0.75, 0.75, 0.16),
            emit_radius: 10.0,
            gust_rate: 25,
            wind_dir: 0.0,
            wind_strength: 14.0,
            gust_strength: 20.0,
            splash_y_scale: 0.5,
            splash_rate: 15.0,
            splash_start_size: 0.0,
            splash_end_size: 1.07,
            splash_size_rate: 0.23,
            splash_alpha_rate: -0.2,
            splash_start_alpha: 0.155,
            camera_velocity_max: 100.0,
            move_forward: 15.0,
            active: rainy,
        }
    }

    /// The defaults overlaid with `tune/effects/<city>_<time>_<weather>.mcrain` (FUN_0055F498).
    pub fn from_tune(t: &Tune, rainy: bool) -> RainTune {
        let d = RainTune::defaults(rainy);
        let color = match t.get("m_color") {
            Some([r, g, b, a, ..]) => Vec4::new(r.parse().unwrap_or(d.color.x), g.parse().unwrap_or(d.color.y), b.parse().unwrap_or(d.color.z), a.parse().unwrap_or(d.color.w)),
            _ => d.color,
        };
        RainTune {
            color,
            emit_radius: t.f32("m_emitRadius", d.emit_radius),
            gust_rate: t.i32("m_gustRate", d.gust_rate),
            wind_dir: t.f32("m_windDir", d.wind_dir),
            wind_strength: t.f32("m_windStrength", d.wind_strength),
            gust_strength: t.f32("m_gustStrength", d.gust_strength),
            splash_y_scale: t.f32("m_splashYScale", d.splash_y_scale),
            splash_rate: t.f32("m_splashRate", d.splash_rate),
            splash_start_size: t.f32("m_splashStartSize", d.splash_start_size),
            splash_end_size: t.f32("m_splashEndSize", d.splash_end_size),
            splash_size_rate: t.f32("m_splashSizeRate", d.splash_size_rate),
            splash_alpha_rate: t.f32("m_splashAlphaRate", d.splash_alpha_rate),
            splash_start_alpha: t.f32("m_splashStartAlpha", d.splash_start_alpha),
            camera_velocity_max: t.f32("m_cameraVelocityMax", d.camera_velocity_max),
            move_forward: t.f32("m_moveForward", d.move_forward),
            active: t.bool("m_active", d.active),
        }
    }
}

/// One splash record (20 bytes: x, y, z, size, alpha; FUN_005666E8 zeroes the position and alpha).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Splash {
    pub position: Vec3,
    pub size: f32,
    pub alpha: f32,
}

/// The wind direction statics DAT_00705830 (current) / DAT_00705838 (target), degrees: each set to `m_windDir` the
/// first time an update runs (flags DAT_00705834 / DAT_0070583C) and kept for the rest of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindStatics {
    pub current: Option<f32>,
    pub target: Option<f32>,
}

/// The game's shared wind statics.
pub static WIND: std::sync::Mutex<WindStatics> = std::sync::Mutex::new(WindStatics { current: None, target: None });

/// The camera rows the update reads (camera +0x10 right, +0x28 back, +0x34 position).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraRows {
    pub back: Vec3,
    pub position: Vec3,
}

/// The splash frame on the probed surface: x = n × the frame's z row, up = the hit normal, z = x × n, at the hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    pub x: Vec3,
    pub up: Vec3,
    pub z: Vec3,
    pub origin: Vec3,
}

/// The rain object's run-time state.
#[derive(Clone, Debug)]
pub struct Rain {
    pub tune: RainTune,
    pub splashes: [Splash; SPLASHES],
    /// +0x149C: the next record to fill.
    pub next: usize,
    /// +0x14C0: the emitter is under cover (also stops snow).
    pub under_cover: bool,
    /// +0x1474: the emitter centre.
    pub centre: Vec3,
    /// +0x20: the wind, (`m_windStrength`, 0, 0) turned about y by the current direction.
    pub wind: Vec3,
    /// +0x1480: the splashes are drawn (FUN_00565DE8 returns at once without it). The constructor sets it;
    /// FUN_00511258 clears it in Detroit (session city 2), whose `.snow` file draws snowflakes instead.
    pub splashes_on: bool,
    /// +0x1428: the loop sound's level, eased by the frame time to 1 in the open and 0 under cover.
    pub loop_level: f32,
}

impl Rain {
    pub fn new(tune: RainTune) -> Rain {
        Rain { tune, splashes: [Splash::default(); SPLASHES], next: 0, under_cover: false, centre: Vec3::ZERO, wind: Vec3::ZERO, splashes_on: true, loop_level: 0.0 }
    }

    /// FUN_00564F30. `frame_z`: the z row of the view's ground frame (the target car's draw object +0xE0, or the
    /// frame FUN_00512600 builds under the camera); `speed`: +0x14A4 (the target car's +0xB0, 0 without one);
    /// `players`: the session's local players (DAT_00619B10 +0x50); `probe`: the world segment test (point, normal, whether the bound hit
    /// has polygons: `World::surface_probe`).
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, dt: f32, cam: CameraRows, frame_z: Vec3, speed: f32, players: i32, probe: impl Fn(Vec3, Vec3) -> Option<(Vec3, Vec3, bool)>, rand: &mut GameRand, wind: &mut WindStatics) {
        let t = self.tune;
        if !t.active {
            return;
        }
        // The centre: 5 m and `m_moveForward` · speed / max along the camera's −z, not below the camera.
        let k = speed / t.camera_velocity_max;
        let (ahead, fwd) = (cam.back * 5.0, cam.back * (t.move_forward * k));
        let c = cam.position;
        let mut pos = Vec3::new(c.x - ahead.x - fwd.x, (c.y - ahead.y - fwd.y).max(c.y), c.z - ahead.z - fwd.z);
        // Cover: up to four 20 m vertical probes, stepping `m_emitRadius` further along −z after each hit; then the
        // line from the camera to the centre.
        let up = Vec3::new(0.0, 20.0, 0.0);
        let hit = |a: Vec3, b: Vec3| probe(a, b).is_some() || probe(b, a).is_some();
        self.under_cover = false;
        let mut stepped = false;
        let mut hits = 0;
        while hit(pos + up, pos) {
            pos -= cam.back * t.emit_radius;
            stepped = true;
            hits += 1;
            if hits == 4 {
                self.under_cover = true;
                break;
            }
        }
        if !self.under_cover && hit(c, pos) {
            stepped = true;
            self.under_cover = true;
        }
        self.centre = pos;
        // The surface: a probe from the centre 20 m down (the four corner probes feed only FUN_00566070, whose
        // results are not used).
        let mut basis = Basis { x: Vec3::X, up: Vec3::Y, z: Vec3::Z, origin: pos };
        // A hit sets the frame; the splashes also need its polygon (0x5656B0..0x565724: none on a sphere or capsule).
        let polygon = probe(pos, pos - up).is_some_and(|(p, n, polygon)| {
            let x = n.cross(frame_z);
            basis = Basis { x, up: n, z: x.cross(n), origin: p };
            polygon
        });
        // The wind: a gust every `m_gustRate`-th draw turns the target by up to ± `m_gustStrength`; the direction
        // eases 7 % per update towards it.
        let current = wind.current.get_or_insert(t.wind_dir);
        let target = wind.target.get_or_insert(t.wind_dir);
        let r = rand.next() as i32;
        if t.gust_rate != 0 && r % t.gust_rate == 0 {
            let g = rand.next() as f32 * 3.0517578e-05;
            *target = t.wind_dir + (g + g - 1.0) * t.gust_strength;
        }
        *current += (*target - *current) * 0.07;
        let (s, co) = current.to_radians().sin_cos();
        self.wind = Vec3::new(t.wind_strength * co, 0.0, -t.wind_strength * s);
        // The loop sound (0x565AD0..0x565B98).
        self.loop_level = if self.under_cover { (self.loop_level - dt).max(0.0) } else { (self.loop_level + dt).min(1.0) };
        let emit = !stepped && polygon && 0.9 <= basis.up.y;
        self.splashes(dt, &basis, emit, players, rand);
    }

    /// The loop's volume (FUN_0044A638's argument): +0x1428 · 0.15 + 0.1.
    pub fn loop_volume(&self) -> f32 {
        self.loop_level * 0.15 + 0.1
    }

    /// FUN_00566240: emission (`m_splashRate` / players · 30 per second, at least one per update, scattered ±
    /// `m_emitRadius` on the surface frame) and the records' fade, drift and growth.
    pub fn splashes(&mut self, dt: f32, b: &Basis, emit: bool, players: i32, rand: &mut GameRand) {
        let t = self.tune;
        if !self.under_cover && emit {
            let n = t.splash_rate / players.max(1) as f32 * 30.0 * dt;
            let mut i = 0;
            while 0.0 < n {
                i += 1;
                let u = rand.next() as f32 * 3.0517578e-05 - 0.5;
                let v = rand.next() as f32 * 3.0517578e-05 - 0.5;
                let (a, c) = ((u + u) * t.emit_radius, (v + v) * t.emit_radius);
                self.splashes[self.next] = Splash { position: b.x * a + b.z * c + b.origin, size: t.splash_start_size, alpha: t.splash_start_alpha };
                self.next += 1;
                if 254 < self.next {
                    self.next = 0;
                }
                if !((i as f32) < n) {
                    break;
                }
            }
        }
        let d = self.wind * (dt * 0.25);
        let drift = b.x * d.x + b.up * d.y + b.z * d.z;
        for s in &mut self.splashes {
            s.alpha = (s.alpha + t.splash_alpha_rate * dt).clamp(0.0, 1.0);
            s.position += drift;
            s.size += (t.splash_end_size - s.size) * t.splash_size_rate;
        }
    }

    /// FUN_00565DE8's sprites: centre (x, y + size · `m_splashYScale`, z), half-sizes (size, size ·
    /// `m_splashYScale`) along the view's right / up, and the GS colour (`m_color` RGB bytes, alpha (a·255 + 1) / 2).
    /// Records with alpha byte 0 draw nothing and are left out.
    pub fn sprites(&self) -> Vec<(Vec3, f32, f32, [u8; 4])> {
        if !self.tune.active || !self.splashes_on {
            return Vec::new();
        }
        let c = self.tune.color;
        let byte = |v: f32| ((v * 255.0) as i32 & 0xFF) as u8;
        self.splashes
            .iter()
            .filter_map(|s| {
                let a = ((((s.alpha * 255.0) as i32) & 0xFF) + 1) >> 1;
                let ry = s.size * self.tune.splash_y_scale;
                (a != 0).then(|| (s.position + Vec3::new(0.0, ry, 0.0), s.size, ry, [byte(c.x), byte(c.y), byte(c.z), a as u8]))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rain() -> Rain {
        Rain::new(RainTune::defaults(true))
    }

    fn cam() -> CameraRows {
        CameraRows { back: Vec3::Z, position: Vec3::new(0.0, 2.0, 0.0) }
    }

    /// A flat ground at y = 0 as the world probe.
    fn ground(a: Vec3, b: Vec3) -> Option<(Vec3, Vec3, bool)> {
        ((a.y >= 0.0) != (b.y >= 0.0)).then(|| (a + (b - a) * (a.y / (a.y - b.y)), Vec3::Y, true))
    }

    #[test]
    fn the_mcrain_file_overrides_the_constructor_defaults() {
        let t = Tune::parse("type: a\nmcRain {\n  m_color 0.75 0.75 0.789992 0.110146\n  m_gustRate 15\n  m_splashRate 20.0\n  m_splashEndSize 0.839993\n}\n");
        let r = RainTune::from_tune(&t, true);
        assert_eq!((r.gust_rate, r.splash_rate, r.splash_end_size), (15, 20.0, 0.839993));
        assert_eq!((r.splash_y_scale, r.splash_start_alpha, r.move_forward, r.camera_velocity_max), (0.5, 0.155, 15.0, 100.0));
        assert!(r.active && !RainTune::from_tune(&t, false).active);
    }

    #[test]
    fn the_centre_sits_ahead_of_the_camera_and_moves_with_speed() {
        let mut r = rain();
        let mut w = WindStatics::default();
        r.update(1.0 / 60.0, cam(), Vec3::Z, 0.0, 1, |_, _| None, &mut GameRand::new(1), &mut w);
        assert_eq!(r.centre, Vec3::new(0.0, 2.0, -5.0));
        // 50 of 100 m/s: 15 · 0.5 further; the camera looking down keeps the centre at its height.
        let down = CameraRows { back: Vec3::new(0.0, 0.6, 0.8), position: Vec3::new(0.0, 2.0, 0.0) };
        r.update(1.0 / 60.0, down, Vec3::Z, 50.0, 1, |_, _| None, &mut GameRand::new(1), &mut w);
        assert!((r.centre - Vec3::new(0.0, 2.0, -0.8 * 12.5)).length() < 1e-5);
        assert_eq!(w.current, Some(0.0), "no gust: the direction stays at m_windDir");
    }

    #[test]
    fn a_roof_steps_the_centre_and_four_roofs_mean_cover() {
        let mut r = rain();
        let mut w = WindStatics::default();
        // A roof over z > −12: one step of m_emitRadius clears it, but no splash is emitted that update.
        let roof = |a: Vec3, b: Vec3| (a.z > -12.0 && a.y.max(b.y) > 10.0 && a.x == b.x).then_some((a, Vec3::NEG_Y, true));
        r.update(1.0 / 60.0, cam(), Vec3::Z, 0.0, 1, roof, &mut GameRand::new(1), &mut w);
        assert_eq!((r.centre.z, r.under_cover), (-15.0, false));
        assert!(r.splashes.iter().all(|s| s.alpha == 0.0));
        r.update(1.0 / 60.0, cam(), Vec3::Z, 0.0, 1, |a, _| Some((a, Vec3::Y, true)), &mut GameRand::new(1), &mut w);
        assert_eq!((r.centre.z, r.under_cover), (-45.0, true));
    }

    #[test]
    fn the_loop_level_eases_in_the_open_and_out_under_cover() {
        let mut r = rain();
        let mut w = WindStatics::default();
        assert!((r.loop_volume() - 0.1).abs() < 1e-7);
        r.update(0.75, cam(), Vec3::Z, 0.0, 1, |_, _| None, &mut GameRand::new(1), &mut w);
        r.update(0.75, cam(), Vec3::Z, 0.0, 1, |_, _| None, &mut GameRand::new(1), &mut w);
        assert_eq!((r.loop_level, r.loop_volume()), (1.0, 0.25));
        r.update(0.25, cam(), Vec3::Z, 0.0, 1, |a, _| Some((a, Vec3::Y, true)), &mut GameRand::new(1), &mut w);
        assert!(r.under_cover && (r.loop_level - 0.75).abs() < 1e-7);
        r.update(1.0, cam(), Vec3::Z, 0.0, 1, |a, _| Some((a, Vec3::Y, true)), &mut GameRand::new(1), &mut w);
        assert_eq!(r.loop_level, 0.0);
    }

    #[test]
    fn splashes_are_emitted_on_the_ground_and_fade() {
        let mut r = rain();
        let mut w = WindStatics::default();
        let mut rand = GameRand::new(1);
        r.update(1.0 / 60.0, cam(), Vec3::Z, 0.0, 1, ground, &mut rand, &mut w);
        // 15 / 1 · 30 / 60 = 7.5: eight records.
        assert_eq!(r.next, 8);
        let s = r.splashes[0];
        assert!(s.position.y.abs() < 1e-5 && s.position.x.abs() <= 10.0 && (s.position.z + 5.0).abs() <= 10.0);
        assert!((s.alpha - (0.155 - 0.2 / 60.0)).abs() < 1e-6);
        assert!((s.size - 1.07 * 0.23).abs() < 1e-6, "one growth step from 0");
        // Two players halve the rate: 3.75 → four records.
        let mut r2 = rain();
        r2.update(1.0 / 60.0, cam(), Vec3::Z, 0.0, 2, ground, &mut GameRand::new(1), &mut w);
        assert_eq!(r2.next, 4);
        // A steep surface (normal y < 0.9) emits nothing.
        let mut r3 = rain();
        let n = Vec3::new(0.5, 0.8, 0.0).normalize();
        r3.update(1.0 / 60.0, cam(), Vec3::Z, 0.0, 1, |a, b| ground(a, b).map(|(p, _, polygon)| (p, n, polygon)), &mut GameRand::new(1), &mut w);
        assert_eq!(r3.next, 0);
    }

    #[test]
    fn a_bound_without_polygons_takes_no_splashes() {
        let (mut r, mut w) = (rain(), WindStatics::default());
        r.update(1.0 / 60.0, cam(), Vec3::Z, 0.0, 1, |a, b| ground(a, b).map(|(p, n, _)| (p, n, false)), &mut GameRand::new(1), &mut w);
        assert!(r.splashes.iter().all(|s| s.alpha == 0.0));
    }

    #[test]
    fn the_index_wraps_at_255_and_the_sprites_carry_the_gs_colour() {
        let mut r = rain();
        let b = Basis { x: Vec3::X, up: Vec3::Y, z: Vec3::Z, origin: Vec3::ZERO };
        r.next = 254;
        r.splashes(1.0 / 60.0, &b, true, 1, &mut GameRand::new(1));
        assert_eq!(r.next, 7);
        r.splashes[0] = Splash { position: Vec3::ZERO, size: 0.5, alpha: 1.0 };
        r.splashes[1..].iter_mut().for_each(|s| s.alpha = 0.0);
        let s = r.sprites();
        assert_eq!(s, vec![(Vec3::new(0.0, 0.25, 0.0), 0.5, 0.25, [191, 191, 191, 128])]);
        r.splashes_on = false;
        assert!(r.sprites().is_empty(), "Detroit: +0x1480 clear");
    }

    #[test]
    fn the_wind_turns_about_y_and_drifts_the_splashes() {
        let mut r = rain();
        r.tune.gust_rate = 40000;
        let mut w = WindStatics { current: Some(80.0), target: Some(90.0) };
        r.update(1.0, cam(), Vec3::Z, 0.0, 1, |_, _| None, &mut GameRand::new(3), &mut w);
        // 7 % of the way to the target; FUN_00244F20: x' = x c + z s, z' = z c − x s on (14, 0, 0).
        assert!((w.current.unwrap() - 80.7).abs() < 1e-4);
        let (s, c) = 80.7f32.to_radians().sin_cos();
        assert!((r.wind - Vec3::new(14.0 * c, 0.0, -14.0 * s)).length() < 1e-4);
        let mut r = rain();
        r.wind = Vec3::new(4.0, 0.0, 0.0);
        let b = Basis { x: Vec3::Z, up: Vec3::Y, z: Vec3::NEG_X, origin: Vec3::ZERO };
        r.splashes(0.5, &b, false, 1, &mut GameRand::new(1));
        assert!((r.splashes[0].position - Vec3::new(0.0, 0.0, 0.5)).length() < 1e-6, "wind · dt · 0.25 in the surface frame");
    }
}

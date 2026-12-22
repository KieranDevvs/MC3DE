//! The prop effects objects (type +0x5C; docs/formats/city.md "Prop effects"): what a prop throws when it is
//! knocked (the base activation FUN_00388FB0), what an active one keeps throwing for a while (FUN_00387F18), and what
//! a drawn one emits every frame (FUN_0038D9C0 → the class vt+0x3C / vt+0x40: FUN_0038A028 / FUN_0038AD30 for
//! classes 9 / 10 / 11 / 23 / 24, FUN_0038E050 / FUN_0038E720 for classes 1 / 2).
//!
//! The effects are the main entry's sparks (`mc3::sparks`, FUN_001D5410 / FUN_001D4ED0) and the type's slot-3 voice,
//! the main entry as a paper spray into the roadside debris' paper system (FUN_001F1780), and each entry's particles
//! in the shared pool (FUN_001F4288, `particles::SharedPool`), tinted by the ambient light and the two nearest point
//! lights when the entry is lit. Not ported here: the explosion of flag bit 1 (FUN_001C2430, the explosion pool,
//! F-17's); the light trails of FUN_0038D9C0 (the DAT_00614640 pool) are `lighttrail`.

use crate::lightrig::{LightGrid, RigParams};
use crate::particles::{Ptx, SharedPool};
use crate::sound::GameRand;
use crate::sparks::Scatter;
use glam::Vec3;
use mc3_assets::prop::{EffectEntry, Effects};

/// FUN_00397250: a count above 2 is divided among the views: by the local players (DAT_00619B10 +0x50), plus 1 online
/// (FUN_004B7218, never in the port), plus 2 when FUN_00258088 holds (its byte is 0 in every city pack,
/// abilities.md); at least 1.
pub fn per_view(n: i32, players: usize) -> usize {
    if n <= 2 {
        return n.max(0) as usize;
    }
    (n / players.max(1) as i32).max(1) as usize
}

/// A prop's frame: the row-vector rows x, y, z and the origin (its matrix, vt+0x24).
pub type Rows = [Vec3; 4];

fn through(rows: &Rows, p: Vec3) -> Vec3 {
    rows[0] * p.x + rows[1] * p.y + rows[2] * p.z + rows[3]
}

/// The world velocity `v` in the prop's frame (FUN_00388FB0: each row's dot product).
fn into_frame(rows: &Rows, v: Vec3) -> Vec3 {
    Vec3::new(rows[0].dot(v), rows[1].dot(v), rows[2].dot(v))
}

/// The light the lit entries are tinted by: the city manager's parFileIO and its light grid.
#[derive(Clone, Copy)]
pub struct Light<'a> {
    pub grid: &'a LightGrid,
    pub params: &'a RigParams,
}

/// The tint of a lit entry at `p` (FUN_0038A0B8, FUN_0038E050 with `k` 1.4): the ambient light (city +0xE0,
/// `mAmbientLight`) plus, for each of the two lights FUN_00258B90 finds, its colour (definition +0x30) × f ×
/// `mAmbientTweakConstant` (+0x88) × 0.02 × k with f = min(1, 1 − d² / `mAmbientTweakRadius`²) when positive; each
/// channel clamped at 1, then lifted toward 1 by the entry's floor (+0x16C).
pub fn tint(light: Option<Light>, p: Vec3, floor: f32, k: f32) -> Vec3 {
    let mut t = Vec3::ZERO;
    if let Some(l) = light {
        t = l.params.ambient;
        let r = l.params.tweak_radius;
        for s in l.grid.strongest(p, 2) {
            let f = 1.0 - p.distance_squared(s.position) * (1.0 / (r * r));
            if 0.0 < f {
                t += s.def.color.truncate() * (f.min(1.0) * l.params.tweak_constant * k * 0.02);
            }
        }
    }
    let t = t.min(Vec3::ONE);
    t + (Vec3::ONE - t) * floor
}

/// What the effects ask of the other systems.
#[derive(Default)]
pub struct Requests {
    /// FUN_001D5410 calls.
    pub scatter: Vec<Scatter>,
    /// FUN_001D4ED0 calls: (scatter, the segment's far end `to`).
    pub emit: Vec<(Scatter, Vec3)>,
    /// The type's slot-3 voice at a point (FUN_0038E968: moved there, played when not playing).
    pub voice: Vec<Vec3>,
    /// FUN_0038E9D8: the slot-3 voice stopped when playing (a timed entry has run out).
    pub stop_voice: bool,
    /// FUN_001F1780 calls: count papers from the params at a point, coloured.
    pub paper: Vec<(Ptx, usize, Vec3, Vec3)>,
}

/// The `ptx` of an entry with a velocity added (+0x162) and the colours tinted (+0x163).
fn params(e: &EffectEntry, add: Vec3, tint: Option<Vec3>) -> Ptx {
    let mut p = Ptx::from_entry(e);
    p.velocity += add;
    if let Some(t) = tint {
        p.color_birth = (p.color_birth.truncate() * t).extend(p.color_birth.w);
        p.color_death = (p.color_death.truncate() * t).extend(p.color_death.w);
    }
    p
}

/// FUN_0038A0B8(hit, prop, i) for entry `e`: its frame is the prop's matrix with +0x160, else the identity at the
/// instance's packed `origin`; count = +0x188 (× `hit` with +0x164) through [`per_view`]; the slot-3 voice at the
/// point (+0x178 through the frame); the colours tinted when lit (k 1); the pool's settle flag set around the spawn
/// with flag bit 2; then FUN_001F4288 at the point in the frame.
#[allow(clippy::too_many_arguments)]
pub fn entry(pool: &mut SharedPool, fx: &Effects, e: &EffectEntry, hit: f32, rows: &Rows, origin: Vec3, add: Vec3, light: Option<Light>, players: usize, out: &mut Requests, rand: &mut GameRand) {
    let frame = if e.prop_frame { *rows } else { [Vec3::X, Vec3::Y, Vec3::Z, origin] };
    let count = per_view(if e.scale_by_hit { e.count * hit } else { e.count } as i32, players);
    let at = through(&frame, e.local);
    out.voice.push(at);
    let tint = e.lit.then(|| tint(light, at, e.floor, 1.0));
    spawn(pool, fx, &params(e, add, tint), at, count, [frame[0], frame[1], frame[2]], rand);
}

/// FUN_0038E050's spawn for entry `e` (classes 1 / 2): always in the prop's matrix, count +0x188 through
/// [`per_view`], the voice at the point, the tint's lights × 1.4.
#[allow(clippy::too_many_arguments)]
fn entry_fixed(pool: &mut SharedPool, fx: &Effects, e: &EffectEntry, rows: &Rows, light: Option<Light>, players: usize, out: &mut Requests, rand: &mut GameRand) {
    let count = per_view(e.count as i32, players);
    let at = through(rows, e.local);
    out.voice.push(at);
    let tint = e.lit.then(|| tint(light, at, e.floor, 1.4));
    spawn(pool, fx, &params(e, Vec3::ZERO, tint), at, count, [rows[0], rows[1], rows[2]], rand);
}

fn spawn(pool: &mut SharedPool, fx: &Effects, p: &Ptx, at: Vec3, count: usize, rows: [Vec3; 3], rand: &mut GameRand) {
    if fx.flags & 4 != 0 {
        pool.settle = true;
    }
    pool.spawn_rotated(at, count, rows, p, rand);
    pool.settle = false;
}

/// The main entry's sparks colours: white to clear.
const SPARK_A: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const SPARK_B: [f32; 4] = [1.0, 1.0, 1.0, 0.0];

/// The entry's sprite size: vt+0x48(0), the radius at t = 0, `RadiusBirth.x`.
fn size(e: &EffectEntry) -> f32 {
    e.radius_birth.x
}

/// FUN_00388FB0's effects for a prop activated at `rows` (after the state and the slot-0 sound, FUN_003887D8):
/// flag bit 0, the main entry's sparks (FUN_001D5410: life `Life`, floor the matrix's y, size, count +0x188, from the
/// point, velocity `Velocity`, spread `VelocityVar`, white → clear) and the slot-3 voice there; flag bit 4, the main
/// entry as a paper spray (FUN_001F1780, count +0x188, from the point, its velocity plus the striking body's `hit_v`
/// with +0x162) coloured 0.15 · the rig's three light colours + 0.4 · its ambient (the object rig at the point,
/// `paper_rgb`); then every entry through [`entry`] with `hit_v` in the prop's frame added to its velocity when
/// +0x162. The explosion of flag bit 1 is F-17's; the breakable window (type +0x60) is `breakwin`.
#[allow(clippy::too_many_arguments)]
pub fn activation(pool: &mut SharedPool, fx: &Effects, rows: &Rows, origin: Vec3, hit_v: Vec3, light: Option<Light>, paper_rgb: impl Fn(Vec3) -> Vec3, players: usize, out: &mut Requests, rand: &mut GameRand) {
    if let (true, Some(m)) = (fx.flags & 1 != 0, &fx.main) {
        let at = through(rows, m.local);
        out.scatter.push(Scatter { life: m.life, floor: rows[3].y, size: size(m), count: m.count.max(0.0) as usize, from: at, velocity: m.velocity, spread: m.velocity_var, a: SPARK_A, b: SPARK_B });
        out.voice.push(at);
    }
    if let (true, Some(m)) = (fx.flags & 0x10 != 0, &fx.main) {
        let at = through(rows, m.local);
        let p = params(m, if m.add_velocity { hit_v } else { Vec3::ZERO }, None);
        out.paper.push((p, m.count.max(0.0) as usize, at, paper_rgb(at)));
    }
    let local_v = into_frame(rows, hit_v);
    for e in &fx.entries {
        entry(pool, fx, e, 1.0, rows, origin, if e.add_velocity { local_v } else { Vec3::ZERO }, light, players, out, rand);
    }
}

/// An activated prop for [`active`]: the seconds since its last activation (FUN_00388620: the clock less the stamp
/// +0x2C / 30, wrapped at 2180 s) and its body's velocity at a point (FUN_004DB650).
pub struct Running<'a> {
    pub since: f32,
    pub point_velocity: &'a dyn Fn(Vec3) -> Vec3,
}

/// FUN_00387F18's tail for an activated prop (state +0x2F set) each frame, after FUN_0038D9C0: every entry with
/// +0x161 through [`entry`] (hit 1) until its +0x184 seconds have passed (then FUN_0038E9D8 stops the voice); with
/// flag bit 4 and the main entry's +0x161, FUN_0038A838 (a paper every 30 / (count · dt · 30) frames of the clock,
/// grey 0.5, moving at the main velocity plus the body's point velocity · dt); with flag bit 0 and its +0x161,
/// FUN_0038AD98(0.5): the main entry's sparks along the last step's travel.
#[allow(clippy::too_many_arguments)]
pub fn active(pool: &mut SharedPool, fx: &Effects, rows: &Rows, origin: Vec3, run: &Running, clock: f32, dt: f32, light: Option<Light>, players: usize, out: &mut Requests, rand: &mut GameRand) {
    let expired = |e: &EffectEntry| e.duration != 0.0 && e.duration <= run.since;
    for e in fx.entries.iter().filter(|e| e.continuous) {
        if expired(e) {
            out.stop_voice = true;
        } else {
            entry(pool, fx, e, 1.0, rows, origin, Vec3::ZERO, light, players, out, rand);
        }
    }
    let Some(m) = &fx.main else { return };
    if fx.flags & 0x10 != 0 && m.continuous && !expired(m) {
        let frame = if m.prop_frame { *rows } else { [Vec3::X, Vec3::Y, Vec3::Z, origin] };
        let at = through(&frame, m.local);
        let step = (run.point_velocity)(at) * dt;
        let every = (30.0 / (m.count * dt * 30.0)) as i32;
        if every == 0 || (clock * 30.0) as i32 % every == 0 {
            let mut p = Ptx::from_entry(m);
            p.velocity += step;
            out.paper.push((p, 1, at, Vec3::splat(0.5)));
        }
    }
    if fx.flags & 1 != 0 && m.continuous && !expired(m) {
        sparks_along(m, rows, run.point_velocity, 0.5, dt, players, out);
    }
}

/// FUN_0038AD98(k, prop): the main entry's sparks (FUN_001D4ED0) from the point (+0x178 through the matrix) back
/// along one step of the body's velocity there, count +0x188 · k through [`per_view`], and the voice at the point.
fn sparks_along(m: &EffectEntry, rows: &Rows, point_velocity: &dyn Fn(Vec3) -> Vec3, k: f32, dt: f32, players: usize, out: &mut Requests) {
    let at = through(rows, m.local);
    let step = point_velocity(at) * dt;
    let count = per_view((m.count * k) as i32, players);
    out.emit.push((Scatter { life: m.life, floor: rows[3].y, size: size(m), count, from: at, velocity: m.velocity, spread: m.velocity_var, a: SPARK_A, b: SPARK_B }, at - step));
    out.voice.push(at);
}

/// FUN_0038D9C0's effects for a drawn prop each frame (the props FUN_0038CEF0 follows): the class vt+0x3C, every
/// entry with +0x170 (classes 9 / 10 / 11 / 23 / 24 FUN_0038A028 → [`entry`]; classes 1 / 2 FUN_0038E050, in the
/// matrix with the tint's lights × 1.4); then with flag bit 0 and the main entry's +0x170 the class vt+0x40 (FUN_0038AD30
/// → FUN_0038AD98(1); for classes 1 / 2 FUN_0038E720, which does nothing when +0x170 is set).
#[allow(clippy::too_many_arguments)]
pub fn drawn(pool: &mut SharedPool, fx: &Effects, class: u8, rows: &Rows, origin: Vec3, point_velocity: &dyn Fn(Vec3) -> Vec3, dt: f32, light: Option<Light>, players: usize, out: &mut Requests, rand: &mut GameRand) {
    let fixed = matches!(class, 1 | 2);
    for e in fx.entries.iter().filter(|e| e.always) {
        if fixed {
            entry_fixed(pool, fx, e, rows, light, players, out, rand);
        } else {
            entry(pool, fx, e, 1.0, rows, origin, Vec3::ZERO, light, players, out, rand);
        }
    }
    if let (true, Some(m)) = (fx.flags & 1 != 0, &fx.main)
        && m.always
        && !fixed
    {
        sparks_along(m, rows, point_velocity, 1.0, dt, players, out);
    }
}

/// A sound record as the props' sound events carry it.
pub fn sound_def(slot: u8, s: &mc3_assets::prop::PropSound) -> crate::props::SoundDef {
    crate::props::SoundDef { slot, name: s.name.clone(), volume: s.volume, threshold: s.threshold, near: s.near, far: s.far, exponent: s.exponent }
}

/// FUN_0038D9C0's own voices for a drawn prop at `at` (vt+0x0C: its matrix's translation), heard from the first local
/// player's car at `player` (FUN_0051B808 +0x24; the camera's position without a car) moving at `speed` m/s (car
/// +0xB0, 0 without one). First the type's slot-4 whoosh-by (+0x44): when it is not playing, with one local player
/// (DAT_00619B10 +0x50 = 1), the player within the voice's near distance (+0x54) of the prop in x / z and the speed ×
/// 2.2369 at least the record's +0x0C mph, it is moved to the prop and played in group 13 `Prop Whoosh Bys`. Then
/// FUN_0038EA20, the slot-2 ambient voice (+0x3C): with the player within its near distance in x / z, it is moved to
/// the prop and, when not playing, played in group 5 `Impacts`. The voices are the type's, one per record, keyed by
/// the type's shared [`mc3_assets::prop::Extras`].
pub fn voices(extras: &std::sync::Arc<mc3_assets::prop::Extras>, at: Vec3, player: Vec3, speed: f32, one_view: bool) -> Vec<crate::props::SoundEvent> {
    let ty = std::sync::Arc::as_ptr(extras) as usize;
    let near = |s: &mc3_assets::prop::PropSound| {
        let (dx, dz) = (player.x - at.x, player.z - at.z);
        dx * dx + dz * dz < s.near * s.near
    };
    let mut out = Vec::new();
    if let Some(w) = &extras.whoosh
        && one_view
        && near(w)
        && w.threshold <= speed * 2.2369
    {
        out.push(crate::props::SoundEvent { ty, def: sound_def(4, w), position: at, restart: false, stop: false, tone: None });
    }
    if let Some(a) = &extras.ambient
        && near(a)
    {
        out.push(crate::props::SoundEvent { ty, def: sound_def(2, a), position: at, restart: false, stop: false, tone: None });
    }
    out
}

/// The packed colour's channels on the PS2 scale (0x80 = 1.0), as the wheel particles are drawn.
pub fn color(c: u32) -> [f32; 4] {
    [(c & 0xFF) as f32 / 128.0, (c >> 8 & 0xFF) as f32 / 128.0, (c >> 16 & 0xFF) as f32 / 128.0, (c >> 24) as f32 / 128.0]
}

/// The shared pool's sprites as camera-facing quads on the 8 × 8 sheet (sprite program 4, as the wheel particles).
pub fn triangles(sprites: &[crate::particles::PoolSprite], right: Vec3, up: Vec3) -> Vec<mc3_render::DynTri> {
    let n = crate::particles::POOL_TILES;
    let w = 1.0 / n as f32;
    let mut out = Vec::with_capacity(sprites.len() * 2);
    for s in sprites {
        let (sn, cs) = s.angle.sin_cos();
        let (r, u) = ((right * cs + up * sn) * s.radius.x, (up * cs - right * sn) * s.radius.y);
        let q = [s.position - r + u, s.position + r + u, s.position - r - u, s.position + r - u];
        let c = color(s.color);
        let (tc, tr) = ((s.tile % n) as f32, (s.tile / n % n) as f32);
        let uv = [[tc * w, tr * w], [(tc + 1.0) * w, tr * w], [tc * w, (tr + 1.0) * w], [(tc + 1.0) * w, (tr + 1.0) * w]];
        out.push(mc3_render::DynTri { corners: [q[0], q[1], q[2]], uv: [uv[0], uv[1], uv[2]], colors: [c; 3] });
        out.push(mc3_render::DynTri { corners: [q[2], q[1], q[3]], uv: [uv[2], uv[1], uv[3]], colors: [c; 3] });
    }
    out
}

/// Runs the requests: the sparks (one 1/60 s step, as every `Sparks` caller), the papers into the roadside debris'
/// system (FUN_001F1780 → FUN_001F1630: `count` × FUN_001F1B00), and the slot-3 voice events (`voice`, the type's
/// record; none without one) for the prop type `ty`.
pub fn apply(out: Requests, sparks: &mut crate::sparks::Sparks, papers: Option<&mut crate::particles::PaperSystem>, ty: usize, voice: Option<&crate::props::SoundDef>, sounds: &mut Vec<crate::props::SoundEvent>, rand: &mut GameRand) {
    sparks.scatter_all(rand, &out.scatter, 1.0 / 60.0);
    for (s, to) in &out.emit {
        sparks.emit(rand, s.life, s.floor, s.size, s.count, s.from, *to, s.velocity, s.spread, s.a, s.b, 1.0 / 60.0);
    }
    if let Some(papers) = papers {
        for (p, n, at, rgb) in &out.paper {
            for _ in 0..*n {
                papers.spawn(p, *at, *rgb, rand);
            }
        }
    }
    let Some(def) = voice else { return };
    // FUN_0038E968 moves the voice each call and plays it only when it is not playing.
    if let Some(&at) = out.voice.last() {
        sounds.push(crate::props::SoundEvent { ty, def: def.clone(), position: at, restart: false, stop: false, tone: None });
    }
    if out.stop_voice {
        sounds.push(crate::props::SoundEvent { ty, def: def.clone(), position: Vec3::ZERO, restart: false, stop: true, tone: None });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;

    fn lib() -> Option<mc3_assets::prop::Library> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let d = mc3_assets::overlay::read(dir.join("atlanta_midnight_clear_props.pck")).ok()?;
        mc3_assets::prop::library(&d).ok()
    }

    /// The whoosh-by needs one view, the speed and the x / z distance; the ambient voice only the distance.
    #[test]
    fn voices_gate() {
        let snd = |threshold: f32, near: f32| mc3_assets::prop::PropSound { name: "Impacts_2:STLIGHT_WSHBY".into(), volume: 1.0, threshold, near, far: 5.0, exponent: 2.0 };
        let ex = std::sync::Arc::new(mc3_assets::prop::Extras { whoosh: Some(snd(80.0, 4.0)), ambient: Some(snd(1.0, 30.0)), leds: false, ..Default::default() });
        let at = Vec3::new(10.0, 5.0, 0.0);
        let fast = 80.0 / 2.2369 + 0.01;
        // 3 m away in x / z (the height ignored), fast: both.
        let v = voices(&ex, at, Vec3::new(13.0, -40.0, 0.0), fast, true);
        assert_eq!(v.iter().map(|e| e.def.slot).collect::<Vec<_>>(), [4, 2]);
        assert!(v.iter().all(|e| e.position == at && !e.restart));
        assert_eq!(voices(&ex, at, Vec3::new(13.0, 0.0, 0.0), fast - 0.02, true).len(), 1);
        assert_eq!(voices(&ex, at, Vec3::new(13.0, 0.0, 0.0), fast, false).len(), 1);
        assert_eq!(voices(&ex, at, Vec3::new(10.0, 0.0, 4.5), fast, true).len(), 1);
        assert!(voices(&ex, at, Vec3::new(10.0, 0.0, 31.0), fast, true).is_empty());
    }

    /// A race prop's packed origin: the height truncated to the centimetre for a banger, the matrix's own otherwise.
    #[test]
    fn the_packed_origin_keeps_centimetres() {
        let o = Vec3::new(1.234567, 12.3478, -9.876543);
        let p = mc3_assets::prop::packed_origin(9, o);
        assert!(p.x == o.x && p.z == o.z && (p.y - 12.34).abs() < 1e-3, "{p}");
        assert_eq!(mc3_assets::prop::packed_origin(5, o), o);
    }

    /// The shipped props that run effects without a body (the classes 1 / 2) have no slot-3 voice in any city, while
    /// the hydrants have theirs in the library as in the physics export.
    #[test]
    fn bodiless_effects_are_silent() {
        for city in ["atlanta", "detroit", "sd"] {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
            let Ok(d) = mc3_assets::overlay::read(dir.join(format!("{city}_midnight_clear_props.pck"))) else { return };
            let lib = mc3_assets::prop::library(&d).unwrap();
            let fx: Vec<_> = lib.props.iter().filter(|p| p.effects.is_some()).collect();
            assert!(fx.iter().filter(|p| matches!(p.class, 1 | 2)).all(|p| p.extras.effects.is_none()), "{city}");
            if city == "atlanta" {
                assert!(fx.iter().any(|p| p.class == 9 && p.extras.effects.as_ref().is_some_and(|e| e.name == "PROP_A:HYDRANT")));
            }
        }
    }

    /// The disc's whoosh records: a street light's `Impacts_2:STLIGHT_WSHBY` at 80 mph within 4 m.
    #[test]
    fn whoosh_records_on_the_disc() {
        let Some(lib) = lib() else { return };
        let stlt = lib.props.iter().find_map(|p| p.extras.whoosh.as_ref().filter(|w| w.name == "Impacts_2:STLIGHT_WSHBY")).unwrap();
        assert_eq!((stlt.threshold, stlt.near, stlt.far, stlt.exponent), (80.0, 4.0, 5.0, 2.0));
        assert!(lib.props.iter().all(|p| p.extras.ambient.is_none() || p.extras.ambient.as_ref().unwrap().name.starts_with("PROP_A:")));
    }

    #[test]
    fn per_view_divides_above_two() {
        assert_eq!((per_view(1, 2), per_view(2, 4), per_view(40, 1), per_view(40, 2), per_view(3, 4)), (1, 2, 40, 20, 1));
    }

    /// Every entry on the disc keeps the constructor's tile rate (30) and a clear tile-sequence flag, as the pool
    /// assumes (`TILE_RATE`).
    #[test]
    fn entries_use_the_constructor_tile_rate() {
        let Some(lib) = lib() else { return };
        for p in &lib.props {
            for e in p.effects.iter().flat_map(|f| f.entries.iter().chain(f.main.iter())) {
                assert!(e.tile_rate == 30.0 && !e.tile_sequence, "{e:?}");
            }
        }
    }

    /// A knocked newspaper stand (flag bit 4) sprays its main entry's 15 papers at (0, 0.5, 0) in its frame; a
    /// knocked street light (bit 0) scatters 20 sparks at its lamp; a knocked trash can spawns 25 lit particles.
    #[test]
    fn activation_requests() {
        let Some(lib) = lib() else { return };
        let find = |name_tile: (i16, u32)| lib.props.iter().find(|p| p.effects.as_ref().is_some_and(|f| f.flags == name_tile.1 && f.main.as_ref().is_some_and(|m| m.start_tile == name_tile.0)));
        let stand = find((16, 0x10)).unwrap();
        let rows = stand.rows();
        let mut pool = SharedPool::default();
        let mut out = Requests::default();
        let mut rand = GameRand::new(1);
        activation(&mut pool, stand.effects.as_ref().unwrap(), &rows, stand.origin, Vec3::X, None, |_| Vec3::ONE, 1, &mut out, &mut rand);
        assert_eq!(out.paper.len(), 1);
        assert_eq!(out.paper[0].1, 15);
        assert!((out.paper[0].2 - through(&rows, Vec3::new(0.0, 0.5, 0.0))).length() < 1e-4);
        assert!(out.scatter.is_empty() && pool.ring.iter().all(|r| r.is_none()));
        let light = lib.props.iter().find(|p| p.effects.as_ref().is_some_and(|f| f.flags == 1 && f.entries.is_empty())).unwrap();
        let mut out = Requests::default();
        activation(&mut pool, light.effects.as_ref().unwrap(), &light.rows(), light.origin, Vec3::ZERO, None, |_| Vec3::ONE, 1, &mut out, &mut rand);
        assert_eq!((out.scatter.len(), out.scatter[0].count, out.voice.len()), (1, 20, 1));
        let can = lib.props.iter().find(|p| p.effects.as_ref().is_some_and(|f| f.flags == 0 && f.entries.len() == 1 && f.entries[0].count == 25.0)).unwrap();
        let mut out = Requests::default();
        activation(&mut pool, can.effects.as_ref().unwrap(), &can.rows(), can.origin, Vec3::ZERO, None, |_| Vec3::ONE, 1, &mut out, &mut rand);
        assert_eq!(pool.ring.iter().flatten().count(), 25);
        // Unlit (no grid): the tint is the floor's lift of black.
        assert!(pool.ring.iter().flatten().all(|q| q.birth & 0xFF_FFFF == 0));
    }

    /// The pool: a particle lives 1 / `Life`, settles on a car below it, and is drawn in the additive list with
    /// `BlendSet` 2.
    #[test]
    fn pool_lifecycle() {
        let mut pool = SharedPool::default();
        let mut rand = GameRand::new(3);
        let p = std::sync::Arc::new(Ptx { life: 0.5, gravity: 0.0, velocity: Vec3::new(0.0, 1.0, 0.0), blend_set: 2, color_birth: Vec4::ONE, color_death: Vec4::ZERO, ..Ptx::default() });
        pool.settle = true;
        pool.spawn(Vec3::new(0.0, 0.5, 0.0), 1, &p, &mut rand);
        pool.update(0.1, &[Vec3::ZERO]);
        let q = pool.ring[0].as_ref().unwrap();
        assert_eq!((q.velocity, q.position.y), (Vec3::ZERO, 0.0));
        let (normal, additive) = pool.sprites(0.1);
        assert_eq!((normal.len(), additive.len()), (0, 1));
        // Age 0.2 of the way from (255, 255, 255, 128) to 0.
        assert_eq!(additive[0].color & 0xFF, 204);
        for _ in 0..5 {
            pool.update(0.1, &[]);
        }
        assert!(pool.ring[0].is_none());
    }
}

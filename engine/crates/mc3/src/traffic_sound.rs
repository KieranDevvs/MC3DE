//! The traffic's voices (traffic.md "Traffic sounds"): the sound manager DAT_006157C0's six slots (FUN_00214C88),
//! each bound to a nearby traffic car with its pool's drive, music, whoosh, squeal, horn and skid voices. This module
//! decides which car each slot holds and what its voices do; `sound::GameAudio::update_traffic` plays them.

use glam::Vec3;
use crate::impact_sound::{ImpactAudio, ImpactSound, ImpactTier};
use mc3_assets::traffic::{PoolSoundBlock, PoolSounds};

pub const SLOTS: usize = 6;
/// FUN_00216DB8 keeps at most 32 candidates (its 0x180-byte list).
const MAX_CANDIDATES: usize = 32;
/// The object grid's cell (FUN_004FEE50, 20 m).
const CELL: f32 = 20.0;
const MPH: f32 = 2.2369;
/// FUN_0044BCD8's default rolloff (DAT_00619348), for a voice without its own (the skid's).
const DEFAULT_ROLLOFF: f32 = 2.0;

/// A view entry (FUN_002169A0, 0x28 bytes, at most two): +0x04 the listener (the player's camera), +0x10 the player
/// car's position, +0x1C its velocity.
#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    pub listener: Vec3,
    pub position: Vec3,
    pub velocity: Vec3,
}

/// A traffic car as the slots see it.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarIn {
    /// The car object (a pooled car's slot, a scripted car's index past them): the game keeps the object pointer, so
    /// a pooled car that leaves and comes back stays in its sound slot.
    pub key: usize,
    pub pool: usize,
    /// In the object grid (active), so a candidate.
    pub active: bool,
    /// The instance matrix's position (+0x24) and z row (+0x18).
    pub position: Vec3,
    pub z_row: Vec3,
    /// +0xEC and FUN_0022AAE0's velocity (+0xE0 · +0xEC).
    pub speed: f32,
    pub velocity: Vec3,
    /// The instance's extents (vt+0x14): half width, half length.
    pub half_width: f32,
    pub half_length: f32,
    /// +0x157 ≥ 0x7F, +0x15A, a `Parked` record's car (FUN_002239C8).
    pub wrecked: bool,
    pub stuck: bool,
    pub parked: bool,
    /// The car goes on the siren's list when it is set up (FUN_00223810).
    pub siren: bool,
    /// Physical (+0x148): Some(the body's speed when a wheel skids, else 0).
    pub skid: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Drive,
    Music,
    Whoosh,
    Squeal,
    Horn,
    Skid,
}

const KINDS: [Kind; 6] = [Kind::Drive, Kind::Music, Kind::Whoosh, Kind::Squeal, Kind::Horn, Kind::Skid];

/// A slot's 3-D voice (FUN_0044B008): its sound, radii (FUN_0044BC80), rolloff (FUN_0044BCD8), volume (FUN_0044A638),
/// pitch (FUN_0044A6A8), position (FUN_0044BD40) and whether it plays (state +0x6C ≠ 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    pub name: String,
    pub near: f32,
    pub far: f32,
    pub rolloff: f32,
    pub volume: f32,
    pub pitch: f32,
    pub position: Vec3,
    pub playing: bool,
}

impl Voice {
    fn new(name: String, position: Vec3) -> Voice {
        let mut v = Voice { name, near: 0.0, far: 0.0, rolloff: DEFAULT_ROLLOFF, volume: 1.0, pitch: 1.0, position, playing: false };
        v.radii(10.0, 100.0);
        v
    }

    /// FUN_0044BC80: near at least 0.25; a far below near becomes 8 · near.
    fn radii(&mut self, near: f32, far: f32) {
        self.near = near.max(0.25);
        self.far = if far < self.near { 8.0 * self.near } else { far };
    }

    fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
    }

    fn stop(&mut self) {
        self.playing = false;
    }
}

#[derive(Clone, Debug, Default)]
pub struct Slot {
    /// +0x04 the car (its key), +0x08 the view (an index), +0x0C the horn timer.
    pub car: Option<usize>,
    view: Option<usize>,
    horn_timer: f32,
    /// Bumped each time the slot is bound (FUN_00215F40 frees the old voices).
    pub generation: u32,
    /// +0x38 drive, +0x3C music, +0x40 whoosh, +0x44 squeal, +0x48 horn, +0x4C skid.
    pub voices: [Option<Voice>; 6],
    /// +0x50: the audImpact it holds (a pool's, by pool index) while that plays; binding another car keeps it.
    impact: Option<usize>,
}

impl Slot {
    fn voice(&mut self, k: Kind) -> Option<&mut Voice> {
        self.voices[k as usize].as_mut()
    }

    fn playing(&self, k: Kind) -> bool {
        self.voices[k as usize].as_ref().is_some_and(|v| v.playing)
    }

    fn stop(&mut self, k: Kind) {
        if let Some(v) = self.voice(k) {
            v.stop();
        }
    }

    /// FUN_00216600: a slot is busy while its skid or horn plays or it holds a playing impact.
    fn busy(&self) -> bool {
        self.playing(Kind::Skid) || self.playing(Kind::Horn) || self.impact.is_some()
    }

    /// FUN_00214FC8: stops the music, whoosh and squeal.
    fn stop_extras(&mut self) {
        for k in [Kind::Music, Kind::Whoosh, Kind::Squeal] {
            self.stop(k);
        }
    }

    /// FUN_00215E70: stops the drive and skid and the extras, and lets the car go.
    fn unbind(&mut self) {
        self.stop(Kind::Drive);
        self.stop(Kind::Skid);
        self.stop_extras();
        self.car = None;
    }
}

/// The manager's +0x18 siren (FUN_00209A80, the police cars' class): one voice for all the emergency vehicles a race
/// places. It sounds at one of them and moves to the one nearest the first view only while it cannot be heard.
#[derive(Clone, Debug, Default)]
pub struct Siren {
    /// +0x1C (count +0x9C): the cars, in the order they were set up. They stay when they leave the world.
    cars: Vec<usize>,
    /// +0x10.
    current: Option<usize>,
    /// Where it sounds.
    pub position: Option<Vec3>,
    /// The voice's gain by distance (+0x60), from the audio.
    pub gain: f32,
}

impl Siren {
    /// The packed data at manager +0x14, the same in the four cities: `ReverbClosest`, `ReverbFurthest`, `NearDist`,
    /// `FarDist` (volume 1).
    pub const REVERB: (f32, f32) = (0.2, 0.8);
    pub const RADII: (f32, f32) = (30.0, 125.0);

    /// FUN_00216DB8's first part.
    fn update(&mut self, views: &[View], cars: &[CarIn]) {
        for c in cars.iter().filter(|c| c.siren) {
            // FUN_00216A40.
            if !self.cars.contains(&c.key) {
                self.cars.push(c.key);
            }
        }
        let at = |key: usize| cars.iter().find(|c| c.key == key).map(|c| c.position);
        if let (Some(v), true) = (views.first(), self.gain < 0.005) {
            let distance = |key: usize| at(key).map_or(f32::INFINITY, |p| p.distance_squared(v.listener));
            let mut best = self.current.map_or(1e8, distance);
            let before = self.current;
            for &key in &self.cars {
                let d = distance(key);
                if d < best {
                    (best, self.current) = (d, Some(key));
                }
            }
            if self.current != before {
                log::info!("traffic: siren on car {:?} of {} at {:.0} m", self.current, self.cars.len(), best.sqrt());
            }
        }
        self.position = self.current.and_then(at);
    }
}

/// The sound manager's slots.
#[derive(Clone, Debug, Default)]
pub struct TrafficSound {
    pub slots: [Slot; SLOTS],
    pub siren: Siren,
    /// FUN_00208448: the sound bank the names are prefixed with (`Ambient_<city letter>`, `Ambient_L` with several local
    /// players).
    pub bank: String,
    /// Each pool's audImpact runtime (+0x6B0, one per pool, shared by its cars), made on first use.
    impacts: Vec<Option<ImpactSound>>,
    /// Set by the audio each frame: whether a pool's impact still plays (vt+0x1C FUN_0044EA90: a tier voice has a
    /// sound). Without audio nothing plays.
    pub impact_playing: Vec<bool>,
    /// The tier plays this frame (FUN_0044E908), for the audio.
    pub impact_events: Vec<ImpactEvent>,
}

/// A traffic impact tier to play (FUN_0044E908): the pool's tier voice restarted at the car.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactEvent {
    pub pool: usize,
    pub tier: usize,
    pub name: String,
    pub volume: f32,
    pub near: f32,
    pub far: f32,
    pub position: Vec3,
}

fn speed_t(b: &PoolSoundBlock, car: &CarIn, view: Option<&View>) -> f32 {
    let mph = if b.flag != 0 {
        car.speed * MPH
    } else {
        view.map_or(0.0, |v| v.velocity.length() * MPH)
    };
    ((mph - b.min_velocity) / (b.max_velocity - b.min_velocity)).clamp(0.0, 1.0)
}

impl TrafficSound {
    pub fn new(bank: String) -> TrafficSound {
        TrafficSound { slots: Default::default(), siren: Siren::default(), bank, impacts: Vec::new(), impact_playing: Vec::new(), impact_events: Vec::new() }
    }

    /// The pool's audImpact runtime (made from its packed data on first use).
    fn impact(&mut self, pool: usize, pools: &[Option<PoolSounds>]) -> Option<&mut ImpactSound> {
        if self.impacts.len() <= pool {
            self.impacts.resize_with(pool + 1, || None);
        }
        if self.impacts[pool].is_none() {
            let data = pools.get(pool)?.as_ref()?.impact.as_ref()?;
            let tiers = data.tiers.iter().map(|t| ImpactTier { sound_name: t.name.clone(), min_volume: t.min_volume, max_volume: t.max_volume, max_force: t.max_force, near_distance: t.near, far_distance: t.far }).collect();
            self.impacts[pool] = Some(ImpactSound::new(ImpactAudio { explode_sound: data.explode.clone(), scrape_sound: data.scrape.clone(), tiers }));
        }
        self.impacts[pool].as_mut()
    }

    /// FUN_00215F40(slot, car): frees the old voices and makes the car's (outside game mode 3), with the shared rand
    /// drawn for the horn's pitch and the music's chance.
    fn bind(&mut self, i: usize, car: &CarIn, pools: &[Option<PoolSounds>], rand: &mut impl FnMut() -> u32) {
        let s = &mut self.slots[i];
        s.car = Some(car.key);
        s.horn_timer = 0.0;
        s.generation = s.generation.wrapping_add(1);
        s.voices = Default::default();
        let Some(Some(p)) = pools.get(car.pool) else { return };
        let named = |n: &str| format!("{}:{}", self.bank, n);
        let at = car.position;
        if !p.horn.is_empty() {
            let mut v = Voice::new(named(&p.horn), at);
            v.radii(p.horn_inner_radius, p.horn_outer_radius);
            v.set_volume(p.horn_volume);
            v.pitch = rand() as f32 * 3.0517578e-05 * 0.4 + 0.7;
            v.rolloff = p.horn_rolloff;
            s.voices[Kind::Horn as usize] = Some(v);
        }
        let block = |b: &PoolSoundBlock, rolloff: f32| {
            let mut v = Voice::new(named(&b.name), at);
            v.radii(b.inner_radius, b.outer_radius);
            v.rolloff = rolloff;
            v
        };
        if !p.drive.name.is_empty() {
            s.voices[Kind::Drive as usize] = Some(block(&p.drive, 2.0));
        }
        if !p.skid.is_empty() {
            // The skid's name is a full `bank:sound`, with the drive's radii and the default rolloff.
            let mut v = Voice::new(p.skid.clone(), at);
            v.radii(p.drive.inner_radius, p.drive.outer_radius);
            s.voices[Kind::Skid as usize] = Some(v);
        }
        if !p.whoosh.name.is_empty() {
            s.voices[Kind::Whoosh as usize] = Some(block(&p.whoosh, 3.5));
        }
        if !p.music.name.is_empty() && rand() as f32 * 3.0517578e-05 <= p.music_chance {
            s.voices[Kind::Music as usize] = Some(block(&p.music, 2.0));
        }
        if !p.squeal.name.is_empty() {
            s.voices[Kind::Squeal as usize] = Some(block(&p.squeal, 4.0));
        }
    }

    /// FUN_00216CD0: every slot freed, the siren off and its list emptied.
    pub fn reset(&mut self) {
        self.siren = Siren::default();
        for s in &mut self.slots {
            s.car = None;
            s.view = None;
            s.horn_timer = 0.0;
            s.generation = s.generation.wrapping_add(1);
            s.voices = Default::default();
            s.impact = None;
        }
        self.impacts.clear();
        self.impact_events.clear();
    }

    /// FUN_002173E0: the view whose listener is nearest `p` (none without views).
    fn nearest_view(views: &[View], p: Vec3) -> Option<usize> {
        let mut best = None;
        let mut d = 999999.0;
        for (i, v) in views.iter().enumerate() {
            let e = v.listener.distance_squared(p);
            if e < d {
                d = e;
                best = Some(i);
            }
        }
        best
    }

    /// FUN_00216AD8 (the contact callback past 1000 N·s or struck, then FUN_00229310's FUN_00216BE0 likewise): a car
    /// not in a slot takes the first free one with its nearest view; with a slot, FUN_00214F48 hands it the pool's
    /// audImpact and strikes it with 3 · j (vt+0x18 FUN_0044E628, not scraping).
    pub fn bind_contact(&mut self, car: &CarIn, j: f32, views: &[View], pools: &[Option<PoolSounds>], rand: &mut impl FnMut() -> u32) {
        let slot = match self.slots.iter().position(|s| s.car == Some(car.key)) {
            Some(i) => Some(i),
            None => {
                let free = self.slots.iter().position(|s| s.car.is_none());
                if let Some(i) = free {
                    self.bind(i, car, pools, rand);
                    self.slots[i].view = Self::nearest_view(views, car.position);
                }
                free
            }
        };
        let Some(i) = slot else { return };
        self.slots[i].impact = None;
        if let Some(model) = self.impact(car.pool, pools) {
            model.hit(j * 3.0, false);
            self.slots[i].impact = Some(car.pool);
        }
    }

    /// FUN_00216DB8, per frame: the bound slots update (FUN_00215070), then the candidates near each view (the object
    /// grid's cells about its listener, FUN_004FEE28 / FUN_004FF758) fill free slots or replace a quiet slot's car when
    /// nearer. `grid` is the object grid's minimum corner (x, z).
    pub fn update(&mut self, views: &[View], cars: &[CarIn], pools: &[Option<PoolSounds>], grid: (f32, f32), dt: f32, rand: &mut impl FnMut() -> u32) {
        let find = |key: usize| cars.iter().find(|c| c.key == key);
        self.impact_events.clear();
        self.siren.update(views, cars);
        for i in 0..SLOTS {
            let s = &mut self.slots[i];
            if let Some(car) = s.car.and_then(find) {
                let pool = pools.get(car.pool).and_then(Option::as_ref);
                if Self::update_slot(s, car, pool, views, dt) {
                    self.update_impact(i, car);
                }
            } else if s.car.is_some() {
                // The car object is gone (the traffic was reloaded): its voices stop.
                s.unbind();
                s.stop(Kind::Horn);
            }
        }
        // The candidates: (view, car, squared distance to the view's listener), traffic not already in a slot.
        let mut list: Vec<(usize, usize, f32)> = Vec::new();
        for (vi, v) in views.iter().enumerate() {
            for c in cars.iter().filter(|c| c.active && in_cells(grid, v, c.position)) {
                if self.slots.iter().any(|s| s.car == Some(c.key)) || MAX_CANDIDATES <= list.len() {
                    continue;
                }
                list.push((vi, c.key, c.position.distance_squared(v.listener)));
            }
            list.sort_by(|a, b| a.2.total_cmp(&b.2));
        }
        let (mut k, mut passed) = (0, 0);
        for i in 0..SLOTS {
            match self.slots[i].car {
                None => {
                    if k < list.len() {
                        let (vi, key, _) = list[k];
                        if let Some(c) = find(key) {
                            self.bind(i, c, pools, rand);
                        }
                        self.slots[i].view = Some(vi);
                        k += 1;
                        passed += 1;
                    }
                }
                Some(key) if !self.slots[i].busy() => {
                    passed += 1;
                    if k < list.len() {
                        let (vi, cand, d) = list[k];
                        let held = find(key).map_or(f32::INFINITY, |c| c.position.distance_squared(views[vi].listener));
                        if d < held {
                            self.slots[i].unbind();
                            if let Some(c) = find(cand) {
                                self.bind(i, c, pools, rand);
                            }
                            self.slots[i].view = Some(vi);
                            k += 1;
                        }
                    }
                }
                Some(_) => {}
            }
            let s = &mut self.slots[i];
            if let (Some(key), None) = (s.car, s.view) {
                s.view = find(key).and_then(|c| Self::nearest_view(views, c.position));
            }
            if 3 <= passed {
                break;
            }
        }
    }

    /// FUN_00215070: a slot without a view lets its car go once its horn and drive are quiet; otherwise its voices
    /// update and the view is cleared for the manager to set again.
    /// Returns true when the voices updated (the impact update FUN_00215D90 follows).
    fn update_slot(s: &mut Slot, car: &CarIn, pool: Option<&PoolSounds>, views: &[View], dt: f32) -> bool {
        let view = s.view.and_then(|i| views.get(i)).copied();
        if view.is_none() && !s.playing(Kind::Horn) && !s.playing(Kind::Drive) {
            s.car = None;
            s.stop(Kind::Skid);
            s.stop_extras();
            return false;
        }
        if let Some(p) = pool {
            Self::horn(s, car, p, view.as_ref(), dt);
            Self::skid(s, car, p);
            Self::drive(s, car, p, view.as_ref());
        }
        s.view = None;
        true
    }

    /// FUN_00215D90: the held audImpact takes the car's velocity (FUN_0044E640) and position (FUN_0044EA38) and
    /// updates (vt+0x10 FUN_0044E660); once none of its tier voices plays (vt+0x1C) the slot lets it go.
    fn update_impact(&mut self, i: usize, car: &CarIn) {
        let Some(pool) = self.slots[i].impact else { return };
        let Some(model) = self.impacts.get_mut(pool).and_then(Option::as_mut) else { return };
        let out = model.update(car.velocity.length());
        let mut playing = self.impact_playing.get(pool).copied().unwrap_or(false);
        if let Some((tier, volume)) = out.impact {
            let t = &model.data.tiers[tier];
            self.impact_events.push(ImpactEvent { pool, tier, name: t.sound_name.clone(), volume, near: t.near_distance, far: t.far_distance, position: car.position });
            playing = true;
        }
        if !playing {
            self.slots[i].impact = None;
        }
    }

    /// FUN_00215798: a view's car moving faster than 30 m/s in a narrow cone behind this car's z row and within its
    /// lateral reach holds the horn for 2 s.
    fn horn(s: &mut Slot, car: &CarIn, p: &PoolSounds, view: Option<&View>, dt: f32) {
        if car.parked {
            return;
        }
        let mut fire = false;
        if let (Some(v), true) = (view, s.voices[Kind::Horn as usize].is_some()) {
            let speed = v.velocity.length();
            if 0.01 < speed && 30.0 < speed {
                let (vx, vz) = (v.velocity.x / speed, v.velocity.z / speed);
                let (dx, dz) = (car.position.x - v.position.x, car.position.z - v.position.z);
                let z = car.z_row;
                let along = dx * z.x + dz * z.z;
                if 0.0 < along && (dx * dx + dz * dz) * 0.96040004 * (z.x * z.x + z.z * z.z) < along * along {
                    let a = (vx * z.x + vz * z.z).abs();
                    if (dz * vx - dx * vz).abs() < a * car.half_width + (1.0 - a) * car.half_length + 20.0 {
                        fire = true;
                    }
                }
            }
        }
        if fire {
            s.horn_timer = 2.0;
        }
        if 0.0 < s.horn_timer {
            s.horn_timer -= dt;
            let left = s.horn_timer;
            let Some(h) = s.voice(Kind::Horn) else { return };
            h.position = car.position;
            if left <= 0.0 {
                h.stop();
            } else if !h.playing && fire {
                h.radii(p.horn_inner_radius, p.horn_outer_radius);
                h.set_volume(p.horn_volume);
                h.playing = true;
            }
        }
    }

    /// FUN_00215B70: a physical car with a skidding wheel and its body faster than 1 m/s plays the skid, its volume
    /// and pitch lerped by the speed.
    fn skid(s: &mut Slot, car: &CarIn, p: &PoolSounds) {
        let speed = match car.skid {
            None => {
                s.stop(Kind::Skid);
                return;
            }
            Some(v) => v,
        };
        let Some(v) = s.voice(Kind::Skid) else { return };
        if 1.0 < speed {
            let pt = (speed * p.skid_pitch_scale).min(1.0);
            let vt = (speed * p.skid_volume_scale).min(1.0);
            v.set_volume(p.skid_volume_min + (p.skid_volume_max - p.skid_volume_min) * vt);
            v.pitch = p.skid_pitch_min + (p.skid_pitch_max - p.skid_pitch_min) * pt;
            v.position = car.position;
            v.playing = true;
        } else {
            v.stop();
        }
    }

    /// FUN_00215138: the drive, music, whoosh and squeal at the car; a wrecked or stuck car stops them.
    fn drive(s: &mut Slot, car: &CarIn, p: &PoolSounds, view: Option<&View>) {
        let at = car.position;
        let Some(d) = s.voice(Kind::Drive) else { return };
        d.position = at;
        if car.wrecked || car.stuck {
            d.stop();
            s.stop(Kind::Skid);
            s.stop_extras();
            return;
        }
        let t = speed_t(&p.drive, car, view);
        d.set_volume(p.drive.volume.volume(t));
        d.pitch = p.drive.pitch.value(t);
        if !d.playing && !car.parked {
            d.playing = true;
        }
        if let Some(m) = s.voice(Kind::Music) {
            m.radii(p.music.inner_radius, p.music.outer_radius);
            m.position = at;
            let t = speed_t(&p.music, car, view);
            m.set_volume(p.music.volume.volume(t));
            m.pitch = p.music.pitch.value(t);
            if !m.playing && !car.parked {
                m.playing = true;
            }
        }
        if let Some(w) = s.voice(Kind::Whoosh) {
            w.position = at;
            match view {
                None => w.stop(),
                Some(v) => {
                    let closing = (v.velocity - car.velocity).length();
                    let t = (1.0 - (250.0 - (closing * MPH).abs()) / 250.0).clamp(0.0, 1.0);
                    w.radii(p.whoosh.inner_radius, p.whoosh.outer_radius);
                    w.set_volume(p.whoosh.volume.volume(t));
                    w.playing = true;
                }
            }
        }
        if car.parked {
            return;
        }
        if let Some(q) = s.voice(Kind::Squeal) {
            q.radii(p.squeal.inner_radius, p.squeal.outer_radius);
            q.position = at;
            let t = speed_t(&p.squeal, car, view);
            let v = p.squeal.volume.volume(t);
            q.set_volume(v);
            q.pitch = p.squeal.pitch.value(t);
            q.playing = 0.005 < v;
        }
    }

    /// Every bound voice: (slot, generation, kind, voice).
    pub fn voices(&self) -> impl Iterator<Item = (usize, u32, Kind, &Voice)> {
        self.slots.iter().enumerate().flat_map(|(i, s)| KINDS.iter().filter_map(move |&k| s.voices[k as usize].as_ref().map(|v| (i, s.generation, k, v))))
    }
}

/// FUN_004FF758 on the 20 m object grid: the view's cell (from its listener) ± 1, reaching one cell further along the
/// velocity's dominant axis (−x below −0.7071, else +x above 0.7071, else −z below −0.7071, else +z), the low ends
/// clamped at 0. Whether `p` lies in them.
fn in_cells(grid: (f32, f32), v: &View, p: Vec3) -> bool {
    let cell = |q: Vec3| (((q.x - grid.0) / CELL) as i32, ((q.z - grid.1) / CELL) as i32);
    let (cx, cz) = cell(v.listener);
    let (mut x0, mut x1, mut z0, mut z1) = (cx - 1, cx + 1, cz - 1, cz + 1);
    let vel = v.velocity;
    if vel.x < -0.7071068 {
        x0 = cx - 2;
    } else if 0.7071068 < vel.x {
        x1 = cx + 2;
    } else if vel.z < -0.7071068 {
        z0 = cz - 2;
    } else {
        z1 = cz + 2;
    }
    let (px, pz) = cell(p);
    x0.max(0) <= px && px <= x1 && z0.max(0) <= pz && pz <= z1
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::traffic::PackedCurve;

    fn curve(points: [f32; 6]) -> PackedCurve {
        // The quadratic through the three points (as the packer stores it).
        let [x0, y0, x1, y1, x2, y2] = points;
        let d = (x0 - x1) * (x0 - x2) * (x1 - x2);
        let a = (x2 * (y1 - y0) + x1 * (y0 - y2) + x0 * (y2 - y1)) / d;
        let b = (x2 * x2 * (y0 - y1) + x1 * x1 * (y2 - y0) + x0 * x0 * (y1 - y2)) / d;
        let c = (x1 * x2 * (x1 - x2) * y0 + x2 * x0 * (x2 - x0) * y1 + x0 * x1 * (x0 - x1) * y2) / d;
        PackedCurve { lo: 0.0, hi: 1.0, segments: vec![[x0, y0, x1, y1, x2, y2, a, b, c]] }
    }

    fn block(name: &str) -> PoolSoundBlock {
        PoolSoundBlock { name: name.into(), flag: 1, min_velocity: 0.0, max_velocity: 100.0, inner_radius: 3.0, outer_radius: 55.0, volume: curve([0.0, 0.5, 0.45, 0.85, 1.0, 1.0]), pitch: curve([0.0, 0.5, 0.4, 0.8, 1.0, 1.6]) }
    }

    fn pool() -> PoolSounds {
        PoolSounds { drive: block("DRIVE"), whoosh: block("WHOOSH"), squeal: block("SQUEAL"), horn: "HORN".into(), horn_volume: 1.0, horn_inner_radius: 5.0, horn_outer_radius: 95.0, horn_rolloff: 5.0, skid: "TireSkidsV3:SKID".into(), skid_pitch_scale: 0.1, skid_pitch_min: 0.8, skid_pitch_max: 1.2, skid_volume_scale: 0.07, skid_volume_min: 0.5, skid_volume_max: 0.8, ..Default::default() }
    }

    fn car(key: usize, x: f32) -> CarIn {
        CarIn { key, active: true, position: Vec3::new(x, 0.0, 100.0), z_row: Vec3::Z, speed: 10.0, half_width: 1.0, half_length: 2.5, ..Default::default() }
    }

    fn rand() -> impl FnMut() -> u32 {
        let mut s = 1u32;
        move || {
            s = s.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
            (s >> 16) & 0x7FFF
        }
    }

    #[test]
    fn the_siren_moves_on_only_once_it_cannot_be_heard() {
        let mut ts = TrafficSound::new("Ambient_a".into());
        let at = |x: f32| View { listener: Vec3::new(x, 0.0, 100.0), ..Default::default() };
        let mut cars: Vec<_> = [0.0, 400.0, 10.0].iter().enumerate().map(|(k, &x)| CarIn { siren: k < 2, ..car(k, x) }).collect();
        let mut r = rand();
        let mut run = |ts: &mut TrafficSound, x: f32, cars: &[CarIn]| {
            ts.update(&[at(x)], cars, &[None], (0.0, 0.0), 0.04, &mut r);
            ts.siren.position.map(|p| p.x)
        };
        // Car 2 is nearer but has no siren.
        assert_eq!(run(&mut ts, 50.0, &cars), Some(0.0));
        ts.siren.gain = 0.4;
        assert_eq!(run(&mut ts, 390.0, &cars), Some(0.0));
        ts.siren.gain = 0.0;
        assert_eq!(run(&mut ts, 390.0, &cars), Some(400.0));
        // A car taken out of the world keeps its place on the list.
        cars[0] = CarIn { active: false, siren: false, ..cars[0] };
        assert_eq!(run(&mut ts, 50.0, &cars), Some(0.0));
        ts.reset();
        assert_eq!(run(&mut ts, 50.0, &[car(5, 0.0)]), None);
    }

    #[test]
    fn slots_take_the_nearest_cars_and_drive_follows_speed() {
        let mut ts = TrafficSound::new("Ambient_a".into());
        let pools = [Some(pool())];
        let view = View { listener: Vec3::new(0.0, 0.0, 100.0), position: Vec3::new(0.0, 0.0, 100.0), velocity: Vec3::ZERO };
        let cars: Vec<_> = (0..8).map(|k| car(k, k as f32 * 2.0)).collect();
        let mut r = rand();
        ts.update(&[view], &cars, &pools, (0.0, 0.0), 1.0 / 60.0, &mut r);
        // Three slots are filled per frame (the manager stops after three it passed).
        let held: Vec<_> = ts.slots.iter().map(|s| s.car).collect();
        assert_eq!(held, [Some(0), Some(1), Some(2), None, None, None]);
        // Three quiet slots also count: the later slots are not reached while the first three hold cars.
        ts.update(&[view], &cars, &pools, (0.0, 0.0), 1.0 / 60.0, &mut r);
        assert_eq!(ts.slots[3].car, None);
        // The drive plays at 10 m/s = 22.4 mph → t 0.224 on the drive's curves; the horn is quiet.
        let d = ts.slots[0].voices[Kind::Drive as usize].as_ref().unwrap();
        let t = 10.0 * MPH / 100.0;
        assert!(d.playing && (d.volume - pool().drive.volume.volume(t)).abs() < 1e-6 && (d.pitch - pool().drive.pitch.value(t)).abs() < 1e-6);
        assert_eq!(d.name, "Ambient_a:DRIVE");
        assert_eq!((d.near, d.far, d.rolloff), (3.0, 55.0, 2.0));
        assert!(!ts.slots[0].playing(Kind::Horn));
        // A wrecked car's drive stops.
        let mut wrecked = cars.clone();
        wrecked[0].wrecked = true;
        ts.update(&[view], &wrecked, &pools, (0.0, 0.0), 1.0 / 60.0, &mut r);
        assert!(!ts.slots[0].playing(Kind::Drive));
    }

    #[test]
    fn a_fast_car_closing_from_behind_sounds_the_horn_for_two_seconds() {
        let mut ts = TrafficSound::new("Ambient_a".into());
        let pools = [Some(pool())];
        // The traffic car at z = 100 with its z row +z; the player 40 m further along +z doing 40 m/s toward it.
        let c = car(0, 0.0);
        let view = View { listener: Vec3::new(0.0, 0.0, 145.0), position: Vec3::new(0.0, 0.0, 140.0), velocity: Vec3::new(0.0, 0.0, -40.0) };
        let mut r = rand();
        ts.update(&[view], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        ts.update(&[view], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        // d = car − player = (0, −40) against z (0, 1): behind, so no horn.
        assert!(!ts.slots[0].playing(Kind::Horn));
        let view = View { position: Vec3::new(0.0, 0.0, 60.0), velocity: Vec3::new(0.0, 0.0, 40.0), listener: Vec3::new(0.0, 0.0, 55.0) };
        ts.update(&[view], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        assert!(ts.slots[0].playing(Kind::Horn) && ts.slots[0].busy());
        // Once the player is gone the timer runs out after 2 s.
        let gone = View { position: Vec3::new(500.0, 0.0, 60.0), velocity: Vec3::ZERO, listener: Vec3::new(500.0, 0.0, 55.0) };
        for _ in 0..18 {
            ts.update(&[gone], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        }
        assert!(ts.slots[0].playing(Kind::Horn));
        ts.update(&[gone], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        ts.update(&[gone], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        assert!(!ts.slots[0].playing(Kind::Horn));
    }

    #[test]
    fn a_hard_hit_binds_the_car_and_plays_its_pools_impact_tier() {
        use mc3_assets::traffic::{PoolImpact, PoolImpactTier};
        let mut ts = TrafficSound::new("Ambient_a".into());
        let tier = |n: &str, f: f32| PoolImpactTier { name: n.into(), min_volume: 0.7, max_volume: 0.8, max_force: f, near: 8.0, far: 30.0 };
        let mut p = pool();
        p.impact = Some(PoolImpact { explode: "Hud_MC3:EXPLOSION".into(), scrape: "Hud_MC3:HUD_SCRAPE".into(), tiers: vec![tier("IMPACT_SMALL", 8000.0), tier("IMPACT_MEDIUM", 18000.0), tier("IMPACT_MEDIUM", 30000.0)] });
        let pools = [Some(p)];
        let view = View { listener: Vec3::new(0.0, 0.0, 100.0), position: Vec3::new(0.0, 0.0, 100.0), velocity: Vec3::ZERO };
        let c = car(4, 0.0);
        let mut r = rand();
        // 2000 N·s → force 6000: the first tier, volume 0.7 + 0.1 · (8000 − 6000) / 8000.
        ts.bind_contact(&c, 2000.0, &[view], &pools, &mut r);
        assert_eq!(ts.slots[0].car, Some(4));
        assert!(ts.slots[0].busy());
        ts.update(&[view], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        let e = &ts.impact_events[0];
        assert_eq!((e.tier, e.name.as_str(), e.near, e.far), (0, "IMPACT_SMALL", 8.0, 30.0));
        assert!((e.volume - 0.725).abs() < 1e-6);
        // Still held the frame it played; with nothing playing afterwards the slot lets it go.
        assert!(ts.slots[0].busy());
        ts.update(&[view], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        assert!(ts.impact_events.is_empty() && !ts.slots[0].busy());
    }

    #[test]
    fn grid_cells_reach_further_along_the_velocity() {
        let v = View { listener: Vec3::new(50.0, 0.0, 50.0), position: Vec3::ZERO, velocity: Vec3::new(30.0, 0.0, 0.0) };
        // Cell (2, 2): x cells 1..4, z cells 1..3.
        assert!(in_cells((0.0, 0.0), &v, Vec3::new(95.0, 0.0, 50.0)));
        assert!(!in_cells((0.0, 0.0), &v, Vec3::new(5.0, 0.0, 50.0)));
        assert!(!in_cells((0.0, 0.0), &v, Vec3::new(50.0, 0.0, 85.0)));
        // At rest the window reaches +z.
        let still = View { velocity: Vec3::ZERO, ..v };
        assert!(in_cells((0.0, 0.0), &still, Vec3::new(50.0, 0.0, 85.0)));
    }

    #[test]
    fn skid_and_squeal_follow_their_inputs() {
        let mut ts = TrafficSound::new("Ambient_a".into());
        let pools = [Some(pool())];
        let view = View { listener: Vec3::new(0.0, 0.0, 100.0), position: Vec3::new(0.0, 0.0, 100.0), velocity: Vec3::ZERO };
        let mut c = car(0, 0.0);
        c.skid = Some(20.0);
        let mut r = rand();
        ts.update(&[view], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        ts.update(&[view], &[c], &pools, (0.0, 0.0), 0.1, &mut r);
        let s = ts.slots[0].voices[Kind::Skid as usize].as_ref().unwrap();
        assert!(s.playing && (s.volume - (0.5 + 0.3 * 1.0)).abs() < 1e-6 && (s.pitch - 1.2).abs() < 1e-6);
        assert_eq!((s.name.as_str(), s.rolloff), ("TireSkidsV3:SKID", 2.0));
        // The squeal's volume at 22 mph (t 0.22 on (0, 0.5)..(1, 1)) is above 0.005: it plays.
        assert!(ts.slots[0].playing(Kind::Squeal));
    }
}

//! Prop types from the prop packs (`resources/prop/*.pck`): memory images whose word 0 is the load address of file
//! offset 0x80 and whose word at 0x80 points to the prop type (FUN_003950A8 layout). See docs/formats/city.md
//! ("Object light rig"). Only the name and the point-light definitions are read here.

use anyhow::{Context, Result, bail};
use glam::{Vec3, Vec4};

/// A point-light definition (tune vtable 0x635A60, 0xB0 bytes; registration FUN_00595B18).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightDef {
    /// `type` +0x0C.
    pub kind: i32,
    /// `intensity` +0x10: the strength exponent (capped at 50 by the rig) and ambient weight.
    pub intensity: f32,
    /// Range +0x14 (not a tune key; the constructor's 20).
    pub range: f32,
    /// The template's `matrix:` vectors +0x18 / +0x24 (position, presumably direction).
    pub position: Vec3,
    pub direction: Vec3,
    pub color: Vec4,
    pub glow_color: Vec4,
    pub cone_color: Vec4,
    pub flare_color: Vec4,
    pub reflection_color: Vec4,
    pub draw_glow: bool,
    pub draw_cone: bool,
    pub draw_flare: bool,
    pub decay_rate: f32,
    pub spot_angle: f32,
    pub spot_dropoff: f32,
    pub glow_offset: f32,
    pub cone_size: f32,
    pub cone_intensity: f32,
    pub cone_offset: f32,
    pub flare_offset: f32,
    pub flare_size: f32,
    /// +0x80: bit 0 flashing (the glow and flare colours × a cosine, FUN_00259FA0), bit 1 directional (the glow
    /// record's facing test, FUN_00252300).
    pub flags: u8,
}

/// A prop type: its name (+0x08), its light definitions (count +0x97, array +0xB0), its bounding sphere (centre
/// +0xA4, radius +0xA0), its draw distance (+0x9C) and its kind byte +0x4D (the instance class FUN_00392D48 builds
/// for it at run time; FUN_0038CEF0 skips 15..29).
#[derive(Clone, Debug, PartialEq)]
pub struct PropType {
    pub name: String,
    pub lights: Vec<LightDef>,
    pub centre: Vec3,
    pub radius: f32,
    pub draw_distance: f32,
    pub kind: u8,
    /// The effects object (+0x5C; city.md "Prop effects"), when the type has one.
    pub effects: Option<std::sync::Arc<Effects>>,
    /// What FUN_0038D9C0 reads of the type besides its effects.
    pub extras: std::sync::Arc<Extras>,
}

/// A prop type's sound record (type +0x34 + 4 · slot → a 0x20-byte record, tag 0x007A8240; city.md "Prop
/// sounds") as the type fixup binds it (FUN_003971F8 → FUN_00390498): only a record with a voice (+0x04) and a
/// `bank:sound` name (+0x1C) has a sound; near max(near +0x10, 0.25) and far +0x14 (FUN_0044BC80; when far < near the
/// voice keeps its near and far = 8 · near), the volume +0x08 clamped to 0..1 unless within 0.005 of the voice's
/// (+0x24), the exponent +0x18 only when it differs from the voice's +0x64 by more than 0.005 (else 2), and the
/// record's +0x0C threshold.
#[derive(Clone, Debug, PartialEq)]
pub struct PropSound {
    pub name: String,
    pub volume: f32,
    pub threshold: f32,
    pub near: f32,
    pub far: f32,
    pub exponent: f32,
}

/// The parts of a prop type FUN_0038D9C0 drives each frame for a drawn prop, shared by the type's instances (one
/// voice per record, as the game's): the slot-2 ambient voice (+0x3C, FUN_0038EA20) and the slot-4 whoosh-by voice
/// (+0x44, its threshold in mph), and `hasleds` (+0x98): its lights leave light trails (city.md "Light trails").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    pub ambient: Option<PropSound>,
    pub whoosh: Option<PropSound>,
    /// The slot-3 effects voice (+0x40, FUN_0038E968).
    pub effects: Option<PropSound>,
    pub leds: bool,
    /// The type's name (+0x08): FUN_00392620 finds a signal's props by it, FUN_005082A8 the drawbridges.
    pub name: String,
    /// The light records (+0x54, count +0x4E, 0x0C bytes each): a state (+0x00) and the indices of the lights it
    /// turns on (count +0x04, the bytes from +0x05); FUN_0038D730 → FUN_00397140 picks the record of a state (5 as 2).
    pub light_states: Vec<(i32, Vec<u8>)>,
}

/// One effect entry of a prop type's effects object (tag 0x7A8250, fixed up by FUN_00390748): a `ptx` params
/// object (particles.md, the field offsets of the `ptx` tune) whose texture +0x150 the type fixup FUN_003972E0 sets
/// to FUN_00392908 = DAT_00617F70, the city's shared particle sheet (FUN_001EFAE8), followed by the prop fields
/// +0x160..+0x188.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectEntry {
    /// `Life` +0x50, `LifeVar` +0x54.
    pub life: f32,
    pub life_var: f32,
    /// `PositionVar` +0x58, `Velocity` +0x64, `VelocityVar` +0x70, `VelocityDamping` +0x7C.
    pub position_var: Vec3,
    pub velocity: Vec3,
    pub velocity_var: Vec3,
    pub velocity_damping: Vec3,
    /// `StartTextureTile` / `EndTextureTile` +0x88 / +0x8A.
    pub start_tile: i16,
    pub end_tile: i16,
    /// +0x8C (30: tiles a second with `cycleFrames`) and the tile-sequence flag +0x90.
    pub tile_rate: f32,
    pub tile_sequence: bool,
    /// `RadiusBirth` +0x98, `RadiusDeathPercent` +0xA0, `radiusChangeRate` +0xA4, `useDeathPercent` +0xA8.
    pub radius_birth: glam::Vec2,
    pub radius_death_percent: f32,
    pub radius_change_rate: f32,
    pub use_death_percent: bool,
    /// `Gravity` +0xAC.
    pub gravity: f32,
    /// `ColorBirth` +0xB0, `ColorDeath` +0xC0.
    pub color_birth: Vec4,
    pub color_death: Vec4,
    /// `RotateSpeed` +0xD0, `RotateVar` +0xFC, `cycleFrames` +0x100, `m_fadeInTime` +0x104.
    pub rotate_speed: f32,
    pub rotate_var: f32,
    pub cycle_frames: bool,
    pub fade_in_time: f32,
    /// `BlendSet` +0x13C (2: the shared pool's additive list).
    pub blend_set: i32,
    /// +0x160: spawn in the prop's matrix (FUN_0038A0B8), else at the instance's packed origin, unrotated.
    pub prop_frame: bool,
    /// +0x161: keep emitting each frame while the prop is active (FUN_00387F18), up to `duration` seconds.
    pub continuous: bool,
    /// +0x162: the striking body's velocity is added to `velocity` for the activation's spawn.
    pub add_velocity: bool,
    /// +0x163: the colours are tinted by the ambient light and the two nearest point lights.
    pub lit: bool,
    /// +0x164: the count is scaled by the hit (FUN_0038A0B8's first argument, 1.0 from every caller).
    pub scale_by_hit: bool,
    /// +0x168: an impulse threshold (read only by the contact callback FUN_003911F0, never active on the disc).
    pub threshold: f32,
    /// +0x16C: the tint's floor (the tint is lifted toward 1 by it).
    pub floor: f32,
    /// +0x170: emit each frame while the prop is drawn (FUN_0038A028 / FUN_0038E050).
    pub always: bool,
    /// +0x178: the spawn point in the prop's frame.
    pub local: Vec3,
    /// +0x184: `continuous`'s duration in seconds since the activation (0: no limit).
    pub duration: f32,
    /// +0x188: the particle count (a float).
    pub count: f32,
}

/// A prop type's effects object (type +0x5C, fixup FUN_00397670): entries at +0x64 + 4 · i (count +0x84, up to 8),
/// the main entry +0x88 and the flags +0x8C (bit 0 the main entry's sparks and the slot-3 voice, bit 1 the explosion,
/// bit 2 the shared pool's settle flag around each spawn, bit 4 the main entry as a paper spray).
#[derive(Clone, Debug, PartialEq)]
pub struct Effects {
    pub entries: Vec<EffectEntry>,
    pub main: Option<EffectEntry>,
    pub flags: u32,
}

/// The origin a prop made at run time keeps beside its matrix: for the bangers (kinds 9 / 10 / 11 / 23 / 24) their
/// vt+0x34 FUN_00387A38 packs it, y as the u16 trunc((y + 200) · 100), which its readers (FUN_0038A0B8, FUN_00388480)
/// turn back as · 0.01 − 200; the matrix's translation for the others.
pub fn packed_origin(kind: u8, o: Vec3) -> Vec3 {
    if !matches!(kind, 9 | 10 | 11 | 23 | 24) {
        return o;
    }
    let y = ((o.y + 200.0) * 100.0) as i32 as u16;
    Vec3::new(o.x, y as f32 * 0.01 - 200.0, o.z)
}

impl PropType {
    /// A run-time instance of this type at `rows` (x, y, z, origin), as the race props are made (FUN_00392D48, init
    /// vt+0x34 → FUN_0038D4E8 → vt+0x64 FUN_0038F510): each light from its definition (FUN_00259938: flags 5, plus
    /// bit 1 when the shared rand DAT_006D5558 % 50 is 0, `rand` called once per light; placed by FUN_00259A10), and
    /// enabled (FUN_0038D608 from the level entry vt+0x50). Not in any cell yet (`cell` −1).
    pub fn placed(&self, rows: [Vec3; 4], class: u32, index: u32, mut rand: impl FnMut() -> u32) -> LitProp {
        let [x, y, z, o] = rows;
        let lights = self
            .lights
            .iter()
            .map(|d| {
                let flags = if rand() % 50 == 0 { 7 } else { 5 };
                let (p, v) = (d.position, d.direction);
                PlacedLight { position: x * p.x + y * p.y + z * p.z + o, direction: x * v.x + y * v.y + z * v.z, cell: -1, flags, def: *d }
            })
            .collect();
        LitProp { placement: Placement::Fixed(rows), class, index, kind: self.kind, cell: -1, centre: self.centre, radius: self.radius, draw_distance: self.draw_distance, enabled: true, lights, effects: self.effects.clone(), origin: packed_origin(self.kind, o), extras: self.extras.clone(), anim: None }
    }
}

struct Image<'a> {
    data: &'a [u8],
    base: u32,
}

impl Image<'_> {
    fn u32(&self, off: usize) -> Result<u32> {
        let b = self.data.get(off..off + 4).context("read past the end of the pack")?;
        Ok(u32::from_le_bytes(b.try_into().unwrap()))
    }
    fn f32(&self, off: usize) -> Result<f32> {
        Ok(f32::from_bits(self.u32(off)?))
    }
    fn vec3(&self, off: usize) -> Result<Vec3> {
        Ok(Vec3::new(self.f32(off)?, self.f32(off + 4)?, self.f32(off + 8)?))
    }
    fn vec4(&self, off: usize) -> Result<Vec4> {
        Ok(Vec4::new(self.f32(off)?, self.f32(off + 4)?, self.f32(off + 8)?, self.f32(off + 12)?))
    }
    fn byte(&self, off: usize) -> Result<u8> {
        self.data.get(off).copied().context("read past the end of the pack")
    }
    /// File offset of a pointer (`ptr − base + 0x80`).
    fn at(&self, ptr: u32) -> Result<usize> {
        let off = ptr.checked_sub(self.base).context("pointer below the pack base")? as usize + 0x80;
        if off >= self.data.len() {
            bail!("pointer {ptr:#x} outside the pack");
        }
        Ok(off)
    }
}

impl PropType {
    /// A single-prop pack (root word 0x80 → the type).
    pub fn parse(data: &[u8]) -> Result<PropType> {
        let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
        let img = Image { data, base };
        prop_type(&img, img.at(img.u32(0x80)?)?)
    }

    /// Every type of a prop pack: a race layout pack (u16 count = capacity at 0x84, 0x80 → an array of type
    /// pointers; ModelLoader.LoadProp) or a single-prop pack.
    pub fn all(data: &[u8]) -> Result<Vec<PropType>> {
        let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
        let img = Image { data, base };
        let half = |o: usize| -> Result<u16> { Ok(u16::from_le_bytes(data.get(o..o + 2).context("pack too short")?.try_into().unwrap())) };
        let (count, capacity) = (half(0x84)?, half(0x86)?);
        if 0 < count && count == capacity && count < 256 {
            let array = img.at(img.u32(0x80)?)?;
            (0..count as usize).map(|i| prop_type(&img, img.at(img.u32(array + 4 * i)?)?)).collect()
        } else {
            Ok(vec![PropType::parse(data)?])
        }
    }
}

fn prop_type(img: &Image, t: usize) -> Result<PropType> {
    let data = img.data;
    {
        let name_at = img.at(img.u32(t + 0x08)?)?;
        let name: String = data[name_at..].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
        let count = img.byte(t + 0x97)? as i8;
        let mut lights = Vec::new();
        if count > 0 {
            let defs = img.at(img.u32(t + 0xB0)?)?;
            for i in 0..count as usize {
                let d = defs + i * 0xB0;
                lights.push(light_def(&img, d)?);
            }
        }
        Ok(PropType { name, lights, centre: img.vec3(t + 0xA4)?, radius: img.f32(t + 0xA0)?, draw_distance: img.f32(t + 0x9C)?, kind: img.byte(t + 0x4D)?, effects: effects(img, t)?.map(std::sync::Arc::new), extras: std::sync::Arc::new(extras(img, t)?) })
    }
}

/// The sound record of the type at file offset `t` in `slot` (+0x34 + 4 · slot), bound as [`PropSound`] says.
fn sound_record(img: &Image, t: usize, slot: usize) -> Result<Option<PropSound>> {
    let p = img.u32(t + 0x34 + 4 * slot)?;
    if p == 0 {
        return Ok(None);
    }
    let r = img.at(p)?;
    let (vp, np) = (img.u32(r + 4)?, img.u32(r + 0x1C)?);
    if vp == 0 || np == 0 {
        return Ok(None);
    }
    let (v, n) = (img.at(vp)?, img.at(np)?);
    let name: String = img.data[n..].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
    let (near, far) = (img.f32(r + 0x10)?, img.f32(r + 0x14)?);
    let (near, far) = if far < near { (img.f32(v + 0x54)?, near * 8.0) } else { (near.max(0.25), far) };
    let (volume, current) = (img.f32(r + 8)?, img.f32(v + 0x24)?);
    let volume = if 0.005 <= (volume - current).abs() { volume.clamp(0.0, 1.0) } else { current };
    let exponent = img.f32(r + 0x18)?;
    let exponent = if 0.005 < (exponent - img.f32(v + 0x64)?).abs() { exponent } else { 2.0 };
    Ok(Some(PropSound { name, volume, threshold: img.f32(r + 0x0C)?, near, far, exponent }))
}

/// The [`Extras`] of the type at file offset `t`.
fn extras(img: &Image, t: usize) -> Result<Extras> {
    let n = img.byte(t + 0x4E)? as i8;
    let mut light_states = Vec::new();
    if 0 < n {
        let r = img.at(img.u32(t + 0x54)?)?;
        for k in 0..n as usize {
            let rec = r + 0x0C * k;
            let lights = (0..img.byte(rec + 4)? as usize).map(|j| img.byte(rec + 5 + j)).collect::<Result<Vec<_>>>()?;
            light_states.push((img.u32(rec)? as i32, lights));
        }
    }
    Ok(Extras { ambient: sound_record(img, t, 2)?, whoosh: sound_record(img, t, 4)?, effects: sound_record(img, t, 3)?, leds: img.byte(t + 0x98)? != 0, name: string(img, img.u32(t + 8)?)?, light_states })
}

/// A zero-terminated string at pointer `p` (empty for a null pointer).
fn string(img: &Image, p: u32) -> Result<String> {
    if p == 0 {
        return Ok(String::new());
    }
    let n = img.at(p)?;
    Ok(img.data[n..].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect())
}

/// The effects object of the type at file offset `t` (+0x5C), or None.
fn effects(img: &Image, t: usize) -> Result<Option<Effects>> {
    let p = img.u32(t + 0x5C)?;
    if p == 0 {
        return Ok(None);
    }
    let x = img.at(p)?;
    let n = (img.u32(x + 0x84)? as i32).clamp(0, 8) as usize;
    let mut entries = Vec::with_capacity(n);
    for i in 0..n {
        let e = img.u32(x + 0x64 + 4 * i)?;
        if e != 0 {
            entries.push(effect_entry(img, img.at(e)?)?);
        }
    }
    let main = match img.u32(x + 0x88)? {
        0 => None,
        e => Some(effect_entry(img, img.at(e)?)?),
    };
    Ok(Some(Effects { entries, main, flags: img.u32(x + 0x8C)? }))
}

fn effect_entry(img: &Image, e: usize) -> Result<EffectEntry> {
    let half = |o: usize| -> Result<i16> { Ok(i16::from_le_bytes([img.byte(e + o)?, img.byte(e + o + 1)?])) };
    Ok(EffectEntry {
        life: img.f32(e + 0x50)?,
        life_var: img.f32(e + 0x54)?,
        position_var: img.vec3(e + 0x58)?,
        velocity: img.vec3(e + 0x64)?,
        velocity_var: img.vec3(e + 0x70)?,
        velocity_damping: img.vec3(e + 0x7C)?,
        start_tile: half(0x88)?,
        end_tile: half(0x8A)?,
        tile_rate: img.f32(e + 0x8C)?,
        tile_sequence: img.byte(e + 0x90)? != 0,
        radius_birth: glam::Vec2::new(img.f32(e + 0x98)?, img.f32(e + 0x9C)?),
        radius_death_percent: img.f32(e + 0xA0)?,
        radius_change_rate: img.f32(e + 0xA4)?,
        use_death_percent: img.byte(e + 0xA8)? != 0,
        gravity: img.f32(e + 0xAC)?,
        color_birth: img.vec4(e + 0xB0)?,
        color_death: img.vec4(e + 0xC0)?,
        rotate_speed: img.f32(e + 0xD0)?,
        rotate_var: img.f32(e + 0xFC)?,
        cycle_frames: img.byte(e + 0x100)? != 0,
        fade_in_time: img.f32(e + 0x104)?,
        blend_set: img.u32(e + 0x13C)? as i32,
        prop_frame: img.byte(e + 0x160)? != 0,
        continuous: img.byte(e + 0x161)? != 0,
        add_velocity: img.byte(e + 0x162)? != 0,
        lit: img.byte(e + 0x163)? != 0,
        scale_by_hit: img.byte(e + 0x164)? != 0,
        threshold: img.f32(e + 0x168)?,
        floor: img.f32(e + 0x16C)?,
        always: img.byte(e + 0x170)? != 0,
        local: img.vec3(e + 0x178)?,
        duration: img.f32(e + 0x184)?,
        count: img.f32(e + 0x188)?,
    })
}

/// Read one 0xB0-byte definition at file offset `d`.
fn light_def(img: &Image, d: usize) -> Result<LightDef> {
    Ok(LightDef {
        kind: img.u32(d + 0x0C)? as i32,
        intensity: img.f32(d + 0x10)?,
        range: img.f32(d + 0x14)?,
        position: img.vec3(d + 0x18)?,
        direction: img.vec3(d + 0x24)?,
        color: img.vec4(d + 0x30)?,
        glow_color: img.vec4(d + 0x40)?,
        cone_color: img.vec4(d + 0x50)?,
        flare_color: img.vec4(d + 0x60)?,
        reflection_color: img.vec4(d + 0x70)?,
        draw_glow: img.byte(d + 0x81)? != 0,
        draw_cone: img.byte(d + 0x82)? != 0,
        draw_flare: img.byte(d + 0x83)? != 0,
        decay_rate: img.f32(d + 0x84)?,
        spot_angle: img.f32(d + 0x88)?,
        spot_dropoff: img.f32(d + 0x8C)?,
        glow_offset: img.f32(d + 0x90)?,
        cone_size: img.f32(d + 0x94)?,
        cone_intensity: img.f32(d + 0x98)?,
        cone_offset: img.f32(d + 0x9C)?,
        flare_offset: img.f32(d + 0xA0)?,
        flare_size: img.f32(d + 0xA4)?,
        flags: img.byte(d + 0x80)?,
    })
}

/// A light already placed in the city (the 0x24-byte instance, FUN_0025A368): world position +0x00, direction
/// +0x10 (the glow record's z row), definition +0x1C, light-grid cell +0x20, flags +0x22 (bit 0 active, bit 2 glow
/// drawn, bit 3 the glow queued last frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedLight {
    pub position: Vec3,
    pub direction: Vec3,
    pub cell: i16,
    pub flags: u8,
    pub def: LightDef,
}

/// Where each prop class keeps its pre-built light instances (the FUN_00390610 call in the class fixups of the
/// jump table 0x65BA70): class 0 +0x14 (FUN_00391CD8), 2 +0x2C (FUN_00397960), 9 / 10 / 23 / 24 +0x18 (the base
/// FUN_0038B840), 16 +0x80 (FUN_00397AE0), 20 +0xB0 (FUN_00391918). Lit types only occur in these classes in the
/// shipped libraries.
fn light_array_offset(class: usize) -> Option<usize> {
    match class {
        0 => Some(0x14),
        2 => Some(0x2C),
        9 | 10 | 23 | 24 => Some(0x18),
        16 => Some(0x80),
        20 => Some(0xB0),
        _ => None,
    }
}

/// Where a lit prop's world matrix comes from (its class vt+0x24).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// Row-vector rows x, y, z and the origin: classes 2 / 16 (FUN_003977C0: the XYZ Euler angles at +0x20 and the
    /// position at +0x14), 9 / 10 / 23 / 24 (0x5C32C0) and 20 (FUN_005C4300): a 4 × 3 matrix inline at +0x30.
    Fixed([Vec3; 4]),
    /// Class 0 (FUN_00391A70): identity x / y rows, the z row and origin of the first light whose flags +0x22 have
    /// bits 3 (queued last frame) and 0 (active), else of light 0.
    FirstLight,
}

/// A placed prop with lights (the props the prop manager collects, FUN_0038CB68): its placement, its type's
/// bounding sphere (centre +0xA4, radius +0xA0) and draw distance (+0x9C: radius · 25 clamped to 100..800 by the
/// template loader FUN_00395410), its enabled bit (instance +8 bit 7) and its light instances; its class and index in
/// the class list (the physics bodies' key), its type's +0x4D and its light-grid cell (instance +0x0A, −1 in none).
#[derive(Clone, Debug, PartialEq)]
pub struct LitProp {
    pub placement: Placement,
    pub class: u32,
    pub index: u32,
    pub kind: u8,
    pub cell: i16,
    pub centre: Vec3,
    pub radius: f32,
    pub draw_distance: f32,
    pub enabled: bool,
    pub lights: Vec<PlacedLight>,
    /// The type's effects object (+0x5C), shared by its instances.
    pub effects: Option<std::sync::Arc<Effects>>,
    /// The instance's packed origin (FUN_0038A0B8's frame without the matrix flag): x +0x64, y the u16 +0x62 ·
    /// 0.01 − 200, z +0x68 for classes 9 / 10 / 11 / 23 / 24; the matrix's translation otherwise.
    pub origin: Vec3,
    /// The type's [`Extras`], shared by its instances (the pointer identifies the type's voices).
    pub extras: std::sync::Arc<Extras>,
    /// The class vt+0x48 animation object, when the class has one.
    pub anim: Option<Anim>,
}

/// An animation track (FUN_00394C68's record, the type's +0x64 + 4 · state): +0x00 the rate (FUN_0038FCF0 copies it to
/// the object's +0x30), +0x04 the key count, +0x05 the loop flag (to +0x4A; FUN_00394C68 also returns key 0 past the
/// end with it), +0x08 the keys of 0x1C bytes: the time, XYZ Euler angles and a translation.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub rate: f32,
    pub looped: bool,
    pub keys: Vec<[f32; 7]>,
}

/// A prop's animation object (the class vt+0x48: classes 15 / 16 instance +0x30, 19 / 20 +0x60, 23 / 24 +0x70):
/// +0x00..+0x2C the base frame (rows x, y, z and the origin), +0x38 the phase offset, and its type's per-state parts
/// that FUN_0038D730(prop, state) sets: the track (+0x64 + 4 · state) and the voice's sound name (+0x7C + 4 · state,
/// `bank:sound`). The level entry FUN_0038D588 → FUN_0038D6B8 → FUN_0038D730(prop, 0) sets state 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Anim {
    pub base: [Vec3; 4],
    pub offset: f32,
    pub tracks: [Option<std::sync::Arc<Track>>; 6],
    pub sounds: [Option<String>; 6],
    /// +0x48 clear (FUN_0038F7F8: the type's name holds `trainxing_gate_01x`, 0x65BB1D): at the track's end
    /// FUN_0038FA30 leaves a flagged (`.td`) sound playing.
    pub keep_flagged: bool,
}

/// The class vt+0x48 object's offset (FUN_00392D48's vtables: 0x62DB30 / 0x62DBA0 return +0x30, 0x62D220 /
/// 0x62D300 +0x60, 0x62C858 / 0x62C968 +0x70; classes 9..12 return 0). Classes 17 / 18 / 25 / 26 also have one, but
/// the shipped libraries place none.
fn anim_offset(class: usize) -> Option<usize> {
    match class {
        15 | 16 => Some(0x30),
        19 | 20 => Some(0x60),
        23 | 24 => Some(0x70),
        _ => None,
    }
}

fn track(img: &Image, at: usize) -> Result<Track> {
    let n = img.byte(at + 4)? as usize;
    let keys = img.at(img.u32(at + 8)?)?;
    let keys = (0..n)
        .map(|k| {
            let mut key = [0.0; 7];
            for (j, v) in key.iter_mut().enumerate() {
                *v = img.f32(keys + 0x1C * k + 4 * j)?;
            }
            Ok(key)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Track { rate: img.f32(at)?, looped: img.byte(at + 5)? != 0, keys })
}

impl LitProp {
    /// The world matrix rows (x, y, z, origin) for this frame.
    pub fn rows(&self) -> [Vec3; 4] {
        match self.placement {
            Placement::Fixed(m) => m,
            Placement::FirstLight => {
                let l = self.lights.iter().find(|l| l.flags & 8 != 0 && l.flags & 1 != 0).or(self.lights.first());
                let (z, o) = l.map_or((Vec3::Z, Vec3::ZERO), |l| (l.direction, l.position));
                [Vec3::X, Vec3::Y, z, o]
            }
        }
    }

    /// FUN_0038EDE0: the type's sphere centre through the rows.
    pub fn world_centre(&self) -> Vec3 {
        let [x, y, z, o] = self.rows();
        x * self.centre.x + y * self.centre.y + z * self.centre.z + o
    }
}

/// FUN_00240040's rotation rows from XYZ Euler angles (city.md "Prop passes").
fn euler_rows(a: Vec3) -> [Vec3; 3] {
    let (sx, cx) = a.x.sin_cos();
    let (sy, cy) = a.y.sin_cos();
    let (sz, cz) = a.z.sin_cos();
    [
        Vec3::new(cy * cz, cy * sz, -sy),
        Vec3::new(sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy),
        Vec3::new(cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy),
    ]
}

/// A city props library `resources/prop/<city>_<time>_<weather>[_garage]_props.pck` (fixup FUN_00394240): 29
/// class lists (count +0x10 + 4k, pointer array +0x84 + 4k) of placed instances, each pointing to its prop type
/// at +0x0C. Only the pre-built lights are read.
pub fn library_lights(data: &[u8]) -> Result<Vec<PlacedLight>> {
    Ok(library(data)?.props.into_iter().flat_map(|p| p.lights).collect())
}

/// A props library with the prop manager it carries (root +8, fixup FUN_0038F3A8, which also sets DAT_006237B0):
/// every placed prop, the manager's light-grid cell lists (head array +0x28, one per cell; each instance links
/// prev +0x00 / next +0x04 and keeps its cell at +0x0A; the lists are sorted by draw distance, largest first, by the
/// insert FUN_0038D0A8, and cell 0 holds the props whose radius exceeds half a cell) and the walk radius +0x303C
/// (the largest type draw distance, kept by the template loader).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub props: Vec<LitProp>,
    /// Per cell, the indices into `props` in list order.
    pub cells: Vec<Vec<usize>>,
    pub walk_radius: f32,
}

/// The class's world matrix (vt+0x24): classes 1 / 2 / 15 / 16 FUN_003977C0 (Euler angles +0x20, position +0x14);
/// 5 / 19 / 20 FUN_005C4300 and 9 / 10 / 11 / 23 / 24 0x5C32C0 (a 4 × 3 matrix inline at +0x30); class 0
/// FUN_00391A70 (from its lights).
fn placement(img: &Image, class: usize, inst: usize) -> Result<Option<Placement>> {
    Ok(Some(match class {
        0 => Placement::FirstLight,
        1 | 2 | 15 | 16 => {
            let [x, y, z] = euler_rows(img.vec3(inst + 0x20)?);
            Placement::Fixed([x, y, z, img.vec3(inst + 0x14)?])
        }
        5 | 9 | 10 | 11 | 19 | 20 | 23 | 24 => Placement::Fixed([img.vec3(inst + 0x30)?, img.vec3(inst + 0x3C)?, img.vec3(inst + 0x48)?, img.vec3(inst + 0x54)?]),
        _ => return Ok(None),
    }))
}

/// A placed library instance of a named type (a race prop that names a city library type resolves among the loaded
/// types, FUN_003939B0 → FUN_00392928 → FUN_0024A588's name list, and the city library's types are in it).
pub struct LibraryInstance {
    pub class: u32,
    pub index: u32,
    pub rows: [Vec3; 4],
    pub ty: PropType,
}

/// The first instance in class order whose type (inst +0x0C, name at type +0x08) is `name`, case ignored, with a
/// fixed matrix; None when the library places none.
pub fn library_instance(data: &[u8], name: &str) -> Result<Option<LibraryInstance>> {
    let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
    let img = Image { data, base };
    let root = 0x80;
    for class in 0..29 {
        let count = img.u32(root + 0x10 + 4 * class)? as i32;
        let array = img.u32(root + 0x84 + 4 * class)?;
        if count <= 0 || array == 0 {
            continue;
        }
        let array = img.at(array)?;
        for i in 0..count as usize {
            let inst = img.at(img.u32(array + 4 * i)?)?;
            let ty = img.u32(inst + 0x0C)?;
            if ty == 0 {
                continue;
            }
            let t = img.at(ty)?;
            let name_at = img.at(img.u32(t + 0x08)?)?;
            let n: String = data[name_at..].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
            if !n.eq_ignore_ascii_case(name) {
                continue;
            }
            if let Some(Placement::Fixed(rows)) = placement(&img, class, inst)? {
                return Ok(Some(LibraryInstance { class: class as u32, index: i as u32, rows, ty: prop_type(&img, t)? }));
            }
        }
    }
    Ok(None)
}

/// A breakable window's definition (prop type +0x60; city.md "Breakable windows"; only `a_prop_breakwin_02x`):
/// +0x00..+0x2C a local frame (rows x, y, z and the origin), +0x30 the texture (`a_prop_window`, exported beside the
/// world as `<library>_window.png`), +0x34 / +0x38 the width / height, +0x44 / +0x48 the u / v scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowDef {
    pub frame: [Vec3; 4],
    pub width: f32,
    pub height: f32,
    pub u_scale: f32,
    pub v_scale: f32,
}

/// A placed prop whose type has a window: its class and index (the physics bodies' key), its matrix (vt+0x24) and
/// the type's window.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedWindow {
    pub class: u32,
    pub index: u32,
    pub rows: [Vec3; 4],
    pub def: WindowDef,
}

/// Every placed prop of a props library whose type has a window (+0x60), in class order (FUN_0038B8A8 adds a
/// window object for each at the fixup).
pub fn library_windows(data: &[u8]) -> Result<Vec<PlacedWindow>> {
    let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
    let img = Image { data, base };
    let root = 0x80;
    let mut out = Vec::new();
    for class in 0..29 {
        let count = img.u32(root + 0x10 + 4 * class)? as i32;
        let array = img.u32(root + 0x84 + 4 * class)?;
        if count <= 0 || array == 0 {
            continue;
        }
        let array = img.at(array)?;
        for i in 0..count as usize {
            let inst = img.at(img.u32(array + 4 * i)?)?;
            let ty = img.u32(inst + 0x0C)?;
            if ty == 0 {
                continue;
            }
            let w = img.u32(img.at(ty)? + 0x60)?;
            if w == 0 {
                continue;
            }
            let Some(Placement::Fixed(rows)) = placement(&img, class, inst)? else { continue };
            let w = img.at(w)?;
            let def = WindowDef {
                frame: [img.vec3(w)?, img.vec3(w + 0x0C)?, img.vec3(w + 0x18)?, img.vec3(w + 0x24)?],
                width: img.f32(w + 0x34)?,
                height: img.f32(w + 0x38)?,
                u_scale: img.f32(w + 0x44)?,
                v_scale: img.f32(w + 0x48)?,
            };
            out.push(PlacedWindow { class: class as u32, index: i as u32, rows, def });
        }
    }
    Ok(out)
}

/// Reads a props library (see `Library`).
pub fn library(data: &[u8]) -> Result<Library> {
    let base = u32::from_le_bytes(data.get(..4).context("pack too short")?.try_into().unwrap());
    let img = Image { data, base };
    let root = 0x80;
    let mut props = Vec::new();
    // Instance address → prop index, for the cell lists.
    let mut index = std::collections::HashMap::new();
    let mut type_effects: std::collections::HashMap<u32, Option<std::sync::Arc<Effects>>> = std::collections::HashMap::new();
    let mut type_extras: std::collections::HashMap<u32, std::sync::Arc<Extras>> = std::collections::HashMap::new();
    let mut type_tracks: std::collections::HashMap<u32, std::sync::Arc<Track>> = std::collections::HashMap::new();
    let mut max_cell = -1i32;
    for class in 0..29 {
        let count = img.u32(root + 0x10 + 4 * class)? as i32;
        let array = img.u32(root + 0x84 + 4 * class)?;
        if count <= 0 || array == 0 {
            continue;
        }
        let array = img.at(array)?;
        for i in 0..count as usize {
            let addr = img.u32(array + 4 * i)?;
            let inst = img.at(addr)?;
            let ty = img.u32(inst + 0x0C)?;
            if ty == 0 {
                continue;
            }
            let t = img.at(ty)?;
            let n = img.byte(t + 0x97)? as i8;
            let mut lights = Vec::new();
            if 0 < n {
                let Some(off) = light_array_offset(class) else { bail!("lit prop in class {class} without a known light array") };
                let records = img.u32(inst + off)?;
                if records != 0 {
                    let records = img.at(records)?;
                    for j in 0..n as usize {
                        let rec = records + j * 0x24;
                        let def = light_def(&img, img.at(img.u32(rec + 0x1C)?)?)?;
                        lights.push(PlacedLight {
                            position: img.vec3(rec)?,
                            direction: img.vec3(rec + 0x10)?,
                            cell: img.u32(rec + 0x20)? as u16 as i16,
                            flags: img.byte(rec + 0x22)?,
                            def,
                        });
                    }
                }
            }
            let Some(placement) = placement(&img, class, inst)? else {
                if lights.is_empty() {
                    continue;
                }
                bail!("lit prop in class {class} without a known matrix")
            };
            let cell = i16::from_le_bytes([img.byte(inst + 0x0A)?, img.byte(inst + 0x0B)?]);
            max_cell = max_cell.max(i32::from(cell));
            index.insert(addr, props.len());
            // One effects object per type, shared.
            let effects = match type_effects.get(&ty) {
                Some(e) => e.clone(),
                None => {
                    let e = effects(&img, t)?.map(std::sync::Arc::new);
                    type_effects.insert(ty, e.clone());
                    e
                }
            };
            let extras = match type_extras.get(&ty) {
                Some(e) => e.clone(),
                None => {
                    let e = std::sync::Arc::new(extras(&img, t)?);
                    type_extras.insert(ty, e.clone());
                    e
                }
            };
            let origin = match (class, &placement) {
                (9 | 10 | 11 | 23 | 24, _) => {
                    let y = u16::from_le_bytes([img.byte(inst + 0x62)?, img.byte(inst + 0x63)?]);
                    Vec3::new(img.f32(inst + 0x64)?, y as f32 * 0.01 - 200.0, img.f32(inst + 0x68)?)
                }
                (_, Placement::Fixed(rows)) => rows[3],
                _ => Vec3::ZERO,
            };
            let anim = match anim_offset(class) {
                Some(o) => {
                    let mut tracks: [Option<std::sync::Arc<Track>>; 6] = Default::default();
                    let mut sounds: [Option<String>; 6] = Default::default();
                    for state in 0..6 {
                        let tr = img.u32(t + 0x64 + 4 * state)?;
                        if tr != 0 {
                            tracks[state] = Some(match type_tracks.get(&tr) {
                                Some(t) => t.clone(),
                                None => {
                                    let t = std::sync::Arc::new(track(&img, img.at(tr)?)?);
                                    type_tracks.insert(tr, t.clone());
                                    t
                                }
                            });
                        }
                        let sp = img.u32(t + 0x7C + 4 * state)?;
                        if sp != 0 {
                            sounds[state] = Some(string(&img, sp)?);
                        }
                    }
                    let o = inst + o;
                    let base = [img.vec3(o)?, img.vec3(o + 0x0C)?, img.vec3(o + 0x18)?, img.vec3(o + 0x24)?];
                    Some(Anim { base, offset: img.f32(o + 0x38)?, tracks, sounds, keep_flagged: extras.name.contains("trainxing_gate_01x") })
                }
                None => None,
            };
            props.push(LitProp {
                placement,
                class: class as u32,
                index: i as u32,
                kind: img.byte(t + 0x4D)?,
                cell,
                centre: img.vec3(t + 0xA4)?,
                radius: img.f32(t + 0xA0)?,
                draw_distance: img.f32(t + 0x9C)?,
                enabled: img.byte(inst + 8)? & 0x80 != 0,
                lights,
                effects,
                origin,
                extras,
                anim,
            });
        }
    }
    let mut cells = Vec::new();
    let mut walk_radius = 0.0;
    let manager = img.u32(root + 8)?;
    if manager != 0 && 0 <= max_cell {
        let m = img.at(manager)?;
        walk_radius = img.f32(m + 0x303C)?;
        let heads = img.u32(m + 0x28)?;
        if heads != 0 {
            let heads = img.at(heads)?;
            for c in 0..=max_cell as usize {
                let mut list = Vec::new();
                let mut p = img.u32(heads + 4 * c)?;
                while p != 0 {
                    let Some(&k) = index.get(&p) else { break };
                    if list.len() > props.len() {
                        bail!("cell {c}: the list loops");
                    }
                    list.push(k);
                    p = img.u32(img.at(p)? + 4)?;
                }
                cells.push(list);
            }
        }
    }
    Ok(Library { props, cells, walk_radius })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_type_name_and_lights() {
        let base = 0x0680_0000u32;
        let ptr = |off: usize| base + off as u32 - 0x80;
        let mut d = vec![0u8; 0x300];
        d[..4].copy_from_slice(&base.to_le_bytes());
        d[0x80..0x84].copy_from_slice(&ptr(0x90).to_le_bytes());
        d[0x98..0x9C].copy_from_slice(&ptr(0x180).to_le_bytes());
        d[0x180..0x186].copy_from_slice(b"flare\0");
        d[0x90 + 0x97] = 1;
        d[0x90 + 0xB0..0x90 + 0xB4].copy_from_slice(&ptr(0x200).to_le_bytes());
        let mut put = |off: usize, v: f32| d[0x200 + off..0x204 + off].copy_from_slice(&v.to_le_bytes());
        put(0x10, 50.0);
        put(0x14, 20.0);
        put(0x30, 1.0);
        put(0x34, 0.8);
        let t = PropType::parse(&d).unwrap();
        assert_eq!(t.name, "flare");
        assert_eq!(t.lights.len(), 1);
        let l = t.lights[0];
        assert_eq!((l.intensity, l.range, l.color.y), (50.0, 20.0, 0.8));
    }

    #[test]
    fn reads_library_lights() {
        let base = 0x0680_0000u32;
        let ptr = |off: usize| base + off as u32 - 0x80;
        let mut d = vec![0u8; 0x600];
        let w = |d: &mut Vec<u8>, off: usize, v: u32| d[off..off + 4].copy_from_slice(&v.to_le_bytes());
        w(&mut d, 0, base);
        // Class 2: one instance at 0x200 whose type (0x280) has one light; records at 0x400, definition at 0x480.
        w(&mut d, 0x80 + 0x10 + 8, 1);
        w(&mut d, 0x80 + 0x84 + 8, ptr(0x1F0));
        w(&mut d, 0x1F0, ptr(0x200));
        w(&mut d, 0x200 + 0x0C, ptr(0x280));
        d[0x280 + 0x97] = 1;
        w(&mut d, 0x200 + 0x2C, ptr(0x400));
        w(&mut d, 0x400, (-643.5f32).to_bits());
        w(&mut d, 0x404, 10.0f32.to_bits());
        w(&mut d, 0x41C, ptr(0x480));
        w(&mut d, 0x420, 0x0005_00E1);
        w(&mut d, 0x480 + 0x10, 2.0f32.to_bits());
        let l = library_lights(&d).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].position.x, l[0].position.y, l[0].cell, l[0].flags), (-643.5, 10.0, 225, 5));
        assert_eq!(l[0].def.intensity, 2.0);
    }

    /// Against the extracted data when present: the manager's cell lists hold every prop once, sorted by draw
    /// distance, largest first (FUN_0038D0A8's insert; cell 0 is filled at the head unsorted).
    #[test]
    fn library_cell_lists_are_sorted() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let Ok(d) = crate::overlay::read(dir.join("atlanta_midnight_clear_props.pck")) else { return };
        let lib = library(&d).unwrap();
        assert!(1000.0 < lib.walk_radius);
        let mut seen = vec![0; lib.props.len()];
        for (c, list) in lib.cells.iter().enumerate() {
            for &k in list {
                seen[k] += 1;
            }
            if c != 0 {
                assert!(list.windows(2).all(|w| lib.props[w[1]].draw_distance <= lib.props[w[0]].draw_distance), "cell {c}");
            }
        }
        assert!(seen.iter().all(|&n| n == 1), "{} props in no list or twice", seen.iter().filter(|&&n| n != 1).count());
    }

    /// Against the extracted data when present: the effects objects (city.md "Prop effects"). Atlanta's hydrant has
    /// one unframed entry (tiles 43, 5 particles, emitting for 10.1 s), flag bit 2; the street light a main entry
    /// (flag bit 0) at (0, 6.1, 0) in its frame; the hydrant's packed origin is its placement.
    #[test]
    fn library_effects() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let Ok(d) = crate::overlay::read(dir.join("atlanta_midnight_clear_props.pck")) else { return };
        let lib = library(&d).unwrap();
        let hydrant = lib.props.iter().find(|p| p.class == 9 && p.index == 15).unwrap();
        let fx = hydrant.effects.as_ref().unwrap();
        assert_eq!((fx.flags, fx.entries.len(), fx.main.is_none()), (4, 1, true));
        let e = &fx.entries[0];
        assert_eq!((e.start_tile, e.end_tile, e.count, e.prop_frame, e.continuous, e.duration), (43, 43, 5.0, false, true, f32::from_bits(0x4121997F)));
        let [.., o] = hydrant.rows();
        assert!((hydrant.origin - o).length() < 0.01, "{:?} vs {o:?}", hydrant.origin);
        let n = lib.props.iter().filter(|p| p.effects.is_some()).count();
        assert!(100 < n, "{n}");
        let light = PropType::all(&crate::overlay::read(dir.join("atlanta_midnight_clear_a_prop_race_flare_01x.pck")).unwrap()).unwrap();
        let e = &light[0].effects.as_ref().unwrap().entries[0];
        assert!(e.always && e.blend_set == 2 && e.start_tile == 39);
    }

    /// Against the extracted data when present: a race layout pack's types (13 in the uptown autocross) and a lit
    /// race prop (the flare, one light) placed through a matrix.
    #[test]
    fn race_prop_packs() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let Ok(d) = crate::overlay::read(dir.join("atlanta_midnight_clear_a_prop_autox_easy_uptown_r01.pck")) else { return };
        let types = PropType::all(&d).unwrap();
        assert_eq!(types.len(), 13);
        assert!(types.iter().any(|t| t.name == "a_prop_autox_easy_uptown_r01a_x"));
        let flare = &PropType::all(&crate::overlay::read(dir.join("atlanta_midnight_clear_a_prop_race_flare_01x.pck")).unwrap()).unwrap()[0];
        assert_eq!(flare.lights.len(), 1);
        let rows = [Vec3::Z, Vec3::Y, -Vec3::X, Vec3::new(10.0, 0.0, 20.0)];
        let p = flare.placed(rows, 0, 0, || 1);
        let d = flare.lights[0];
        assert_eq!(p.lights[0].flags, 5);
        assert!(p.lights[0].position.distance(Vec3::new(10.0 - d.position.z, d.position.y, 20.0 + d.position.x)) < 1e-4);
        assert!(p.enabled && p.cell == -1 && p.kind == flare.kind);
    }

    /// Against the extracted data: the race props that name city library types find a placed instance.
    #[test]
    fn library_types_for_race_props() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let Ok(d) = crate::overlay::read(dir.join("detroit_midnight_clear_props.pck")) else { return };
        let t = library_instance(&d, "D_PROP_FWY_TRAILER_01X").unwrap().unwrap();
        assert_eq!((t.class, t.index), (5, 2));
        assert_eq!(t.ty.name.to_ascii_lowercase(), "d_prop_fwy_trailer_01x");
        assert!(library_instance(&d, "no_such_prop").unwrap().is_none());
        let sd = crate::overlay::read(dir.join("sd_midnight_clear_props.pck")).unwrap();
        assert_eq!(library_instance(&sd, "s_prop_fire_01x").unwrap().map(|t| t.class), Some(2));
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every library reads without error.
    #[test]
    fn reads_extracted_libraries() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let Ok(entries) = crate::fs::read_dir(&dir) else { return };
        let mut total = 0;
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with("_props.pck") {
                let lights = library_lights(&crate::overlay::read(e.path()).unwrap()).unwrap_or_else(|err| panic!("{name}: {err:#}"));
                assert!(lights.iter().all(|l| l.def.range == 20.0), "{name}");
                total += lights.len();
            }
        }
        eprintln!("{total} placed lights");
    }
}

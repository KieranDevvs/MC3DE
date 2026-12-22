//! The front end's Flash player (X-15; docs/formats/flash.md): clips with their timelines and properties, the
//! ActionScript VM FUN_00211720, and the draw of shapes, text, buttons and edit text as triangle lists for the 2D
//! layer. A port of the traced rules (the .NET `FlashPlayer` / `FlashRaster` previews follow the same ones):
//! the movie step FUN_0020AC80 (one step per 256 / frame-rate seconds) → FUN_0020D210 (every clip in pre-order runs
//! its sprite per-frame FUN_0020F9C8), the frame jump FUN_0020C140, the place / remove / action records, the clip
//! properties FUN_0020C2A8 / FUN_0020C618 and methods FUN_0020DBC8, the world / colour update FUN_0020D3D0, the shape
//! draw FUN_0020F1B8, static text FUN_00210820 and edit text FUN_00210D80. The children are kept in ascending depth
//! (the insert FUN_0020C900 and the lookup FUN_0020C8C8), and a place at an occupied depth keeps the clip there,
//! swapping in the new character (FUN_0020C0E8).

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use anyhow::Result;
use mc3_assets::flash::{Character, FlashPack, Record};
use std::collections::{BTreeMap, HashMap};

/// An ActionScript value (FUN_00211720's 8-byte tagged values: strings, booleans, integers (tag 3), floats (tag 4),
/// objects (tag 5), undefined (tag 7)).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Undefined,
    Int(i32),
    Float(f32),
    Bool(bool),
    Str(String),
    Object(Obj),
    /// A native function (tag 6): the top-level helpers FUN_0020DA88 registers.
    Native(Native),
}

/// The natives of the movie's top-level table (FUN_0020DA88): `Math.sin` FUN_0020D6B8 (radians), the `Color`
/// object's `setRGB` FUN_0020D990, and the `Sound` object's `attachSound` / `start` / `stop` (FUN_0020D7A8 /
/// FUN_0020D7D0 / FUN_0020D878; front-end sound is not played here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Native {
    Sin,
    SetRgb,
    AttachSound,
    SoundStart,
    SoundStop,
}

/// An object: a clip of the arena or a plain object (`_global`, NewObject's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obj {
    Clip(usize),
    Plain(usize),
}

impl Value {
    pub fn float(&self) -> f32 {
        match self {
            Value::Float(f) => *f,
            Value::Int(i) => *i as f32,
            Value::Bool(b) => *b as i32 as f32,
            Value::Str(s) => s.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    pub fn int(&self) -> i32 {
        match self {
            Value::Int(i) => *i,
            Value::Float(f) => *f as i32,
            Value::Bool(b) => *b as i32,
            Value::Str(_) => self.float() as i32,
            _ => 0,
        }
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::Undefined => false,
            Value::Object(_) | Value::Native(_) => true,
        }
    }
    pub fn text(&self) -> String {
        match self {
            Value::Str(s) => s.clone(),
            Value::Int(i) => i.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Float(f) if *f == (*f as i32) as f32 => (*f as i32).to_string(),
            // FUN_0020E800 uses %f. StringExtract can see every decimal.
            Value::Float(f) => fixed(*f, 6),
            _ => String::new(),
        }
    }
    fn is_str(&self) -> bool {
        matches!(self, Value::Str(_))
    }
}

/// The game's `%.Nf` (FUN_0042F328, its own printf FUN_0042F508): the whole part, then the fraction times ten per digit
/// in single precision, rounded towards zero as the EE does, and cut to an integer. Nothing is rounded up.
pub fn fixed(v: f32, digits: usize) -> String {
    let sign = if v < 0.0 { "-" } else { "" };
    let v = v.abs();
    let mut frac = v.fract();
    for _ in 0..digits {
        let exact = f64::from(frac) * 10.0;
        frac = exact as f32;
        if f64::from(frac) > exact {
            frac = frac.next_down();
        }
    }
    if digits == 0 { format!("{sign}{}", v.trunc()) } else { format!("{sign}{}.{:0digits$}", v.trunc(), frac as i32) }
}

/// A clip instance (FUN_0020D3D0's fields): the place matrix and colour transform, the script properties, the
/// timeline state (+0x68 frame, +0x6C flags) and the children by depth.
#[derive(Clone, Debug)]
pub struct Clip {
    pub character: Character,
    pub parent: Option<usize>,
    pub place: [f32; 6],
    pub place_cx: [i8; 8],
    pub x: f32,
    pub y: f32,
    pub xscale: f32,
    pub yscale: f32,
    pub rotation: u16,
    pub alpha: u8,
    pub text_color: u32,
    pub text: Option<String>,
    pub frame: u16,
    pub playing: bool,
    pub play_request: bool,
    pub stop_request: bool,
    pub loaded: bool,
    pub placed: bool,
    pub children: BTreeMap<u16, usize>,
    pub vars: HashMap<String, Value>,
}

const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const NO_CX: [i8; 8] = [64, 64, 64, 64, 0, 0, 0, 0];

impl Clip {
    fn new(character: Character, parent: Option<usize>) -> Clip {
        Clip {
            character,
            parent,
            place: IDENTITY,
            place_cx: NO_CX,
            x: 0.0,
            y: 0.0,
            xscale: 100.0,
            yscale: 100.0,
            rotation: 0,
            alpha: 255,
            text_color: 0xFFFFFF,
            text: None,
            frame: 0,
            playing: true,
            play_request: false,
            stop_request: false,
            loaded: false,
            placed: true,
            children: BTreeMap::new(),
            vars: HashMap::new(),
        }
    }
}

pub struct Player {
    pub pack: FlashPack,
    pub clips: Vec<Clip>,
    pub objects: Vec<HashMap<String, Value>>,
    /// `_global` (DAT_0070F19C): plain object 0.
    pub global: Obj,
    rand: u32,
    /// Sound requests from `Sound.start` / `stop` (FUN_0020D7D0 / FUN_0020D878 → the game's callbacks
    /// PTR_00615794 / PTR_00615798 = FUN_00207590 / FUN_002075E8): Some(name) plays `<bank>:<name>` on the sound
    /// manager's single front-end voice (+0x6C, stopping what it plays; the bank DAT_006B5178 is `Hud_MC3` in play,
    /// `Hud_MC3_GARAGE` after the front-end sound set-up FUN_00207700), None stops that voice.
    pub sounds: Vec<Option<String>>,
    /// FUN_0020AC80's time accumulator.
    time: f32,
    /// The key table DAT_0070F1D4 (FUN_0020BC78): per Flash key code a byte pair {down this step, down the step
    /// before}. FUN_0020BA38 rolls it before each step and sets a key from the pad map DAT_0063F410; the port sets
    /// the held keys with `set_key` (`held`) and rolls them the same way.
    keys: [[bool; 2]; 128],
    held: [bool; 128],
    /// What in the movie shows a pad button (PC-only).
    buttons: Buttons,
}

/// `a` then `b` (row vectors, FUN_0020E180's operand order): x' = a·x + c·y + tx, y' = b·x + d·y + ty.
pub fn mul(first: &[f32; 6], then: &[f32; 6]) -> [f32; 6] {
    let (a, b) = (first, then);
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// FUN_0020E2D8: `own` concatenated with `parent`.
pub fn concat(own: &[i8; 8], parent: &[i8; 8]) -> [i8; 8] {
    let mut o = [0i8; 8];
    for k in 0..4 {
        o[k] = ((own[k] as i32 * parent[k] as i32) >> 6) as i8;
        o[4 + k] = (parent[4 + k] as i32 + ((parent[k] as i32 * own[4 + k] as i32) >> 6) as i8 as i32) as i8;
    }
    o
}

/// FUN_0020E458: a colour (RGBA bytes, R low) through a colour transform.
pub fn transform(rgba: u32, cx: &[i8; 8]) -> u32 {
    let mut o = 0u32;
    for k in 0..4 {
        let c = ((rgba >> (8 * k)) & 0xFF) as i32;
        let v = (((c * cx[k] as i32) >> 8) + cx[4 + k] as i32) * 4;
        o |= (v.clamp(0, 255) as u32) << (8 * k);
    }
    o
}

/// A member table's key: FUN_0020BEC0 finds a member by FUN_00432850, which compares with `A`..`Z` folded to lower
/// case, so `_global.Showcredits` (the game's spelling) is the movies' `ShowCredits`. The tables keep folded keys.
fn key(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// The key table's pad map for pad 0 (DAT_0063F410: 12-byte entries {key, pad, slot}, ended by slot −1; the slots
/// filled by FUN_0020BBF8 from DAT_0063F328's 16 {type, mask, slot} entries, type 6 a digital button): Up / Right /
/// Down / Left (14 / 2 / 15 / 1) from the d-pad, Backspace 8 from triangle, Enter 13 from cross, `1` / `2` (49 / 50)
/// from L1 / L2, Delete 6 from start, Insert 5 from select, Home 3 from square, End 4 from circle. Keys `3` / `4`
/// (51 / 52) have slots 7 / 9, which no entry fills; the type-9 entries (the d-pad's pressure bytes) fill the
/// d-pad's slots again. Pads 1 and 2 map letters, which the port's single pad does not drive.
pub const PAD_KEYS: &[(u8, u32)] = &[
    (14, 0x1000), (2, 0x2000), (15, 0x4000), (1, 0x8000), (8, 0x10), (13, 0x40), (49, 0x4), (50, 0x1),
    (6, 0x800), (5, 0x100), (3, 0x80), (4, 0x20),
];

impl Player {
    pub fn new(pack: FlashPack) -> Result<Player> {
        let root = Character { id: 0, kind: 0, address: pack.base };
        // Plain object 0 is `_global`, 1 `Math` (its `sin`).
        let math = HashMap::from([("sin".to_string(), Value::Native(Native::Sin))]);
        let mut p = Player { buttons: Buttons::find(&pack), pack, clips: vec![Clip::new(root, None)], objects: vec![HashMap::new(), math], global: Obj::Plain(0), rand: 0, sounds: Vec::new(), time: 0.0, keys: [[false; 2]; 128], held: [false; 128] };
        p.step()?;
        Ok(p)
    }

    /// FUN_0020AC80: adds dt and runs a step per 256 / frame-rate seconds.
    #[allow(dead_code)]
    pub fn update(&mut self, dt: f32) -> Result<()> {
        let period = 1.0 / self.pack.frame_rate.max(1.0);
        self.time += dt;
        let mut guard = 0;
        while self.time >= period && guard < 8 {
            // FUN_0020BA38 before each FUN_0020B4E8.
            for (k, h) in self.keys.iter_mut().zip(self.held) {
                *k = [h, k[0]];
            }
            self.step()?;
            self.time -= period;
            guard += 1;
        }
        if guard == 8 {
            self.time = 0.0;
        }
        Ok(())
    }

    /// FUN_0020D210: every clip in pre-order runs its character's per-frame.
    pub fn step(&mut self) -> Result<()> {
        self.step_clip(0)
    }

    fn step_clip(&mut self, c: usize) -> Result<()> {
        match self.clips[c].character.kind {
            0 | 2 => self.sprite_frame(c)?,
            3 => self.button_keys(c)?,
            _ => {}
        }
        let children: Vec<usize> = self.clips[c].children.values().copied().collect();
        for ch in children {
            self.step_clip(ch)?;
        }
        Ok(())
    }

    /// Holds (or lets go of) Flash key `code` from the next step.
    #[allow(dead_code)]
    pub fn set_key(&mut self, code: u8, down: bool) {
        self.held[code as usize & 0x7F] = down;
    }

    /// The keys pad 0 holds (`pad`: the libpad bits, cross 0x40), by the game's map ([`PAD_KEYS`]).
    pub fn set_pad(&mut self, pad: u32) {
        for &(code, mask) in PAD_KEYS {
            self.set_key(code, pad & mask != 0);
        }
    }

    /// The button's vt+0x10 FUN_0020FDA0: each condition (+0x0A count, +0x10 8-byte entries {u16 bits, u32 script
    /// at +4}) whose key code (bits >> 9) went down this step runs vt+0x14 FUN_0020FCA8 (2, 3), which runs every
    /// condition with bit 4 (over-up to over-down); one that went up runs (3, 2), bit 8. The scripts run on the
    /// button's parent (instance +0x70). The game's key flag DAT_0061579C is 1 and never written.
    fn button_keys(&mut self, c: usize) -> Result<()> {
        let b = self.clips[c].character.address;
        let n = self.pack.u8(b + 0x0A)? as u32;
        let conds = self.pack.u32(b + 0x10)?;
        let parent = self.clips[c].parent.unwrap_or(0);
        for i in 0..n {
            let code = (self.pack.u16(conds + 8 * i)? >> 9) as usize;
            if code == 0 {
                continue;
            }
            let [now, before] = self.keys[code];
            let bit = match (now, before) {
                (true, false) => 4,
                (false, true) => 8,
                _ => continue,
            };
            for j in 0..n {
                if self.pack.u16(conds + 8 * j)? & bit != 0 {
                    let script = self.pack.u32(conds + 8 * j + 4)?;
                    self.run(parent, script)?;
                }
            }
        }
        Ok(())
    }

    fn frame_count(&self, c: usize) -> u16 {
        let ch = self.clips[c].character;
        if matches!(ch.kind, 0 | 2) { self.pack.frame_count(ch.address).unwrap_or(1) } else { 1 }
    }

    /// FUN_0020F9C8 then FUN_0020D358.
    fn sprite_frame(&mut self, c: usize) -> Result<()> {
        let records = self.pack.frame(self.clips[c].character.address, self.clips[c].frame)?;
        for r in records {
            if self.clips[c].playing {
                self.execute(c, r, true)?;
            } else if r.kind == 1 && self.pack.u32(r.address + 0x18)? & 2 != 0 {
                // vt+0x14 FUN_00213008: the record's CLIP_FRAME events on the clip at its depth.
                if let Some(&child) = self.clips[c].children.get(&self.pack.u16(r.address + 0x0C)?) {
                    self.clip_events(r, child, 2)?;
                }
            }
        }
        let clip = &mut self.clips[c];
        if clip.stop_request {
            clip.playing = false;
            clip.stop_request = false;
        }
        if clip.play_request {
            clip.play_request = false;
            clip.playing = true;
        }
        if self.clips[c].playing {
            let n = self.frame_count(c);
            let next = if self.clips[c].frame + 1 >= n { 0 } else { self.clips[c].frame + 1 };
            self.goto(c, next as i32)?;
        }
        Ok(())
    }

    /// FUN_0020C140.
    fn goto(&mut self, c: usize, frame: i32) -> Result<()> {
        let n = self.frame_count(c) as i32;
        if frame < 0 || frame >= n {
            return Ok(());
        }
        for _ in 0..100_000 {
            if self.clips[c].frame as i32 == frame {
                break;
            }
            self.clips[c].frame += 1;
            if self.clips[c].frame as i32 == n {
                let children: Vec<usize> = self.clips[c].children.values().copied().collect();
                for ch in children {
                    self.clips[ch].placed = false;
                }
                self.clips[c].frame = 0;
            }
            for r in self.pack.frame(self.clips[c].character.address, self.clips[c].frame)? {
                self.execute(c, r, false)?;
            }
        }
        Ok(())
    }

    /// FUN_00212C80: the place record's events (+0x1C count, +0x20 12-byte entries {bits, script}) whose bits meet
    /// `bit`, run on `clip`.
    fn clip_events(&mut self, r: Record, clip: usize, bit: u32) -> Result<()> {
        let events = self.pack.u32(r.address + 0x20)?;
        for i in 0..self.pack.u32(r.address + 0x1C)? {
            if events == 0 {
                break;
            }
            let e = events + 12 * i;
            let code = self.pack.u32(e + 4)?;
            if self.pack.u32(e)? & bit != 0 && code != 0 {
                self.run(clip, code)?;
            }
        }
        Ok(())
    }

    fn execute(&mut self, c: usize, r: Record, actions: bool) -> Result<()> {
        match r.kind {
            0 | 1 => {
                let p = self.pack.place(r.address)?;
                let clip = match p.character {
                    None => self.clips[c].children.get(&p.depth).copied(),
                    Some(id) => match self.pack.character(id) {
                        // The sprite's vt+0x24 FUN_0020C900: the clip at the depth, else a new one (FUN_0020BFA8:
                        // playing) inserted in depth order; then FUN_0020C0E8 sets its character, rewinding a sprite
                        // whose frame count is not above the clip's frame.
                        Some(ch) => {
                            let n = match self.clips[c].children.get(&p.depth).copied() {
                                Some(e) => e,
                                None => {
                                    self.clips.push(Clip::new(ch, Some(c)));
                                    let n = self.clips.len() - 1;
                                    self.clips[c].children.insert(p.depth, n);
                                    n
                                }
                            };
                            self.clips[n].character = ch;
                            if matches!(ch.kind, 0 | 2) {
                                let count = self.pack.frame_count(ch.address).unwrap_or(0);
                                if count != 0 && count <= self.clips[n].frame {
                                    self.clips[n].frame = 0;
                                }
                            }
                            Some(n)
                        }
                        None => None,
                    },
                };
                let Some(clip) = clip else { return Ok(()) };
                self.clips[clip].placed = true;
                if let Some(m) = p.matrix {
                    self.clips[clip].place = m;
                }
                if let Some(cx) = p.color {
                    self.clips[clip].place_cx = cx;
                }
                // FUN_00212F10 (also the record's vt+0x10, so frame jumps run it too): a new-character place
                // names the clip in the parent; then CLIP_LOAD once per parent (its flag bit 4) and CLIP_FRAME,
                // both from this record, also for a modify (id 0xFFFF).
                if r.kind == 1 {
                    if p.character.is_some() {
                        let name = self.pack.u32(r.address + 0x24)?;
                        if name != 0 {
                            let n = self.pack.cstr(name)?;
                            self.clips[c].vars.insert(key(&n), Value::Object(Obj::Clip(clip)));
                        }
                    }
                    let bits = self.pack.u32(r.address + 0x18)?;
                    if bits & 1 != 0 && !self.clips[c].loaded {
                        self.clips[c].loaded = true;
                        self.clip_events(r, clip, 1)?;
                    }
                    if bits & 2 != 0 {
                        self.clip_events(r, clip, 2)?;
                    }
                }
            }
            2 => {
                let depth = self.pack.u16(r.address + 2)?;
                if let Some(gone) = self.clips[c].children.remove(&depth) {
                    self.clips[gone].placed = false;
                }
            }
            3 if actions => {
                let code = self.pack.u32(r.address + 0x0C)?;
                self.run(c, code)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// The variable object's lookup (vtable 0x6248B8 vt+0x28, FUN_0020C540) past its own members: the movie's
    /// top-level table DAT_0070F1A0 (FUN_0020DA88: `Math`, `_global`; the `Array` / `Sound` / `Color` constructors
    /// are reached through NewObject), then `_global`'s members.
    fn fallback(&self, name: &str) -> Value {
        match name {
            "Math" => Value::Object(Obj::Plain(1)),
            "_global" => Value::Object(self.global),
            _ => match self.global {
                Obj::Plain(g) => self.objects[g].get(&key(name)).cloned().unwrap_or(Value::Undefined),
                Obj::Clip(_) => Value::Undefined,
            },
        }
    }

    /// FUN_0020C2A8 (clips) or a plain object's member (FUN_0020C540: `this`, its members, then `fallback`).
    pub fn get(&self, obj: Obj, name: &str) -> Value {
        match obj {
            Obj::Plain(_) if name == "this" => Value::Object(obj),
            Obj::Plain(i) => self.objects[i].get(&key(name)).cloned().unwrap_or_else(|| self.fallback(name)),
            Obj::Clip(i) => {
                let c = &self.clips[i];
                match name {
                    "this" => Value::Object(obj),
                    "_root" => Value::Object(Obj::Clip(0)),
                    "_global" => Value::Object(self.global),
                    "textColor" => Value::Int(c.text_color as i32),
                    "_parent" => Value::Object(Obj::Clip(c.parent.unwrap_or(i))),
                    "_x" => Value::Float(c.x),
                    "_y" => Value::Float(c.y),
                    "_xscale" => Value::Float(c.xscale),
                    "_yscale" => Value::Float(c.yscale),
                    "_alpha" => Value::Float(c.alpha as f32 * 100.0 / 255.0),
                    "_rotation" => Value::Float(c.rotation as f32),
                    // Then the clip's variable object (+0x64, FUN_0020C540): its members, then `fallback`.
                    _ => c.vars.get(&key(name)).cloned().unwrap_or_else(|| self.fallback(name)),
                }
            }
        }
    }

    /// FUN_0020C618 (clips) or a plain object's member.
    pub fn set(&mut self, obj: Obj, name: &str, v: Value) {
        match obj {
            Obj::Plain(i) => {
                self.objects[i].insert(key(name), v);
            }
            Obj::Clip(i) => {
                let c = &mut self.clips[i];
                match name {
                    "_x" => c.x = v.float(),
                    "_y" => c.y = v.float(),
                    "_xscale" => c.xscale = v.float(),
                    "_yscale" => c.yscale = v.float(),
                    "text" => c.text = Some(v.text()),
                    "_alpha" => c.alpha = (v.int() * 0xFF / 100) as u8,
                    "textColor" => c.text_color = v.int() as u32 & 0xFFFFFF,
                    "_rotation" => c.rotation = (v.int() % 360) as u16,
                    _ => {
                        c.vars.insert(key(name), v);
                    }
                }
            }
        }
    }

    /// A `_global` member (the engine side of the game ↔ movie interface).
    #[allow(dead_code)]
    pub fn set_global(&mut self, name: &str, v: Value) {
        self.set(self.global, name, v);
    }
    /// An element of a `_global` array (FUN_0020B070 through FUN_003208B0): member `index` of the object `name`.
    pub fn set_global_elem(&mut self, name: &str, index: usize, v: Value) {
        if let Value::Object(o) = self.get(self.global, name) {
            self.set(o, &index.to_string(), v);
        }
    }
    #[allow(dead_code)]
    pub fn get_global(&self, name: &str) -> Value {
        self.get(self.global, name)
    }

    fn call_method(&mut self, obj: &Value, name: &str, args: &[Value]) -> Result<Value> {
        if let Value::Object(o) = obj {
            if let Value::Native(n) = self.get(*o, name) {
                return Ok(self.call_native(*o, n, args));
            }
        }
        let Value::Object(Obj::Clip(c)) = obj else { return Ok(Value::Undefined) };
        let c = *c;
        let frame = || args.first().map_or(0, |a| a.int()) - 1;
        let n = self.frame_count(c) as i32;
        let cur = self.clips[c].frame as i32;
        match name {
            "gotoAndPlay" => {
                self.goto(c, frame())?;
                self.clips[c].play_request = true;
            }
            "gotoAndStop" => {
                self.goto(c, frame())?;
                self.clips[c].stop_request = true;
            }
            "play" => self.clips[c].play_request = true,
            "stop" => self.clips[c].stop_request = true,
            "nextFrame" => self.goto(c, if cur + 1 >= n { 0 } else { cur + 1 })?,
            "prevFrame" => self.goto(c, if cur == 0 { n - 1 } else { cur - 1 })?,
            _ => {}
        }
        Ok(Value::Undefined)
    }

    fn call_native(&mut self, this: Obj, n: Native, args: &[Value]) -> Value {
        match n {
            Native::Sin => Value::Float(args.first().map_or(0.0, |a| a.float()).sin()),
            // FUN_0020D990: the `_target` clip's +0x4C / +0x4D / +0x4E = the value's low, middle and high bytes (the
            // reverse of the `textColor` property's order).
            Native::SetRgb => {
                if let Value::Object(Obj::Clip(t)) = self.get(this, "_target") {
                    let v = args.first().map_or(0, |a| a.int()) as u32;
                    self.clips[t].text_color = (v & 0xFF) << 16 | (v & 0xFF00) | ((v >> 16) & 0xFF);
                }
                Value::Undefined
            }
            // FUN_0020D7A8: `soundName` = the argument; FUN_0020D7D0 / FUN_0020D878 hand it to the game.
            Native::AttachSound => {
                let name = args.first().cloned().unwrap_or(Value::Undefined);
                self.set(this, "soundName", name);
                Value::Undefined
            }
            Native::SoundStart => {
                let name = self.get(this, "soundName").text();
                self.sounds.push(Some(name));
                Value::Undefined
            }
            Native::SoundStop => {
                self.sounds.push(None);
                Value::Undefined
            }
        }
    }

    /// NewObject with a top-level constructor (FUN_0020DA88): `Array` (FUN_0020D6F8: the arguments as "0".."n − 1"
    /// and `length`), `Sound` (FUN_0020D8E0: its three natives), `Color` (FUN_0020DA10: `setRGB` and `_target`, the
    /// first argument); anything else a plain object.
    fn construct(&mut self, name: &str, args: Vec<Value>) -> Value {
        let mut o = HashMap::new();
        match name {
            "Array" => {
                o.insert("length".to_string(), Value::Int(args.len() as i32));
                for (i, a) in args.into_iter().enumerate() {
                    o.insert(i.to_string(), a);
                }
            }
            "Sound" => {
                o.insert("attachsound".into(), Value::Native(Native::AttachSound));
                o.insert("start".into(), Value::Native(Native::SoundStart));
                o.insert("stop".into(), Value::Native(Native::SoundStop));
            }
            "Color" => {
                o.insert("setrgb".into(), Value::Native(Native::SetRgb));
                o.insert("_target".into(), args.into_iter().next().unwrap_or(Value::Undefined));
            }
            _ => {}
        }
        self.objects.push(o);
        Value::Object(Obj::Plain(self.objects.len() - 1))
    }

    /// FUN_00211720: runs a script (u16 prefix, then SWF actions) with clip `c` as `this`.
    pub fn run(&mut self, c: usize, code: u32) -> Result<()> {
        let mut stack: Vec<Value> = Vec::new();
        let mut pool: Vec<String> = Vec::new();
        let mut regs = vec![Value::Undefined; 256];
        let pop = |s: &mut Vec<Value>| s.pop().unwrap_or(Value::Undefined);
        let this = Obj::Clip(c);
        let mut a = code + 2;
        for _ in 0..9999 {
            let op = self.pack.u8(a)?;
            if op == 0 {
                break;
            }
            let (len, body) = if op & 0x80 != 0 { (self.pack.u16(a + 1)? as u32, a + 3) } else { (0, a + 1) };
            let mut next = body + len;
            let n = self.frame_count(c) as i32;
            let cur = self.clips[c].frame as i32;
            match op {
                0x04 => self.goto(c, if cur + 1 >= n { 0 } else { cur + 1 })?,
                0x05 => self.goto(c, if cur == 0 { n - 1 } else { cur - 1 })?,
                0x06 => self.clips[c].play_request = true,
                0x07 => self.clips[c].stop_request = true,
                0x0A..=0x0D => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(match (op, &x, &b) {
                        (0x0A, Value::Int(p), Value::Int(q)) => Value::Int(p.wrapping_add(*q)),
                        (0x0B, Value::Int(p), Value::Int(q)) => Value::Int(p.wrapping_sub(*q)),
                        (0x0A, ..) => Value::Float(x.float() + b.float()),
                        (0x0B, ..) => Value::Float(x.float() - b.float()),
                        (0x0C, ..) => Value::Float(x.float() * b.float()),
                        _ if b.float() == 0.0 => Value::Str("#ERROR#".into()),
                        _ => Value::Float(x.float() / b.float()),
                    });
                }
                0x0E => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(Value::Bool((b.float() - x.float()).abs() < 1e-5));
                }
                0x0F => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(Value::Bool(x.float() < b.float()));
                }
                0x10 | 0x11 => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(Value::Bool(if op == 0x10 { b.truthy() && x.truthy() } else { b.truthy() || x.truthy() }));
                }
                0x12 => {
                    let v = pop(&mut stack);
                    stack.push(Value::Bool(!v.truthy()));
                }
                0x13 => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(Value::Bool(b.text() == x.text()));
                }
                0x14 | 0x31 => {
                    let v = pop(&mut stack);
                    stack.push(Value::Int(v.text().len() as i32));
                }
                0x15 | 0x35 => {
                    let (count, index, s) = (pop(&mut stack).int(), pop(&mut stack).int(), pop(&mut stack).text());
                    let out = if index >= 0 && (index as usize) < s.len() { s.chars().skip(index as usize).take(count.max(0) as usize).collect() } else { String::new() };
                    stack.push(Value::Str(out));
                }
                0x17 | 0x26 => {
                    pop(&mut stack);
                }
                0x18 => {
                    let v = pop(&mut stack);
                    stack.push(Value::Int(v.int()));
                }
                0x1C => {
                    let name = pop(&mut stack).text();
                    stack.push(self.get(this, &name));
                }
                0x1D | 0x3C | 0x41 => {
                    let v = pop(&mut stack);
                    let name = pop(&mut stack).text();
                    self.set(this, &name, v);
                }
                0x21 => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(Value::Str(x.text() + &b.text()));
                }
                0x29 => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(Value::Bool(x.text() < b.text()));
                }
                0x30 => {
                    let n = pop(&mut stack).int();
                    self.rand = self.rand.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
                    stack.push(Value::Int(if n == 0 { 0 } else { (self.rand >> 16) as i32 % n }));
                }
                0x32 | 0x36 => {
                    let s = pop(&mut stack).text();
                    stack.push(Value::Int(s.bytes().next().map_or(0, |b| b as i8 as i32)));
                }
                0x33 | 0x37 => {
                    let v = pop(&mut stack).int();
                    stack.push(Value::Str(((v & 0xFF) as u8 as char).to_string()));
                }
                0x34 => stack.push(Value::Int(0)),
                0x3F => {
                    let (b, x) = (pop(&mut stack).int(), pop(&mut stack).int());
                    stack.push(Value::Float(if b == 0 { 0.0 } else { (x % b) as f32 }));
                }
                0x40 => {
                    let name = pop(&mut stack).text();
                    let n = pop(&mut stack).int();
                    let args: Vec<Value> = (0..n.max(0)).map(|_| pop(&mut stack)).collect();
                    let v = self.construct(&name, args);
                    stack.push(v);
                }
                0x44 => {
                    let v = pop(&mut stack);
                    stack.push(Value::Str(
                        match v {
                            Value::Str(_) => "string",
                            Value::Int(_) | Value::Float(_) => "number",
                            Value::Object(_) => "object",
                            Value::Bool(_) => "boolean",
                            Value::Undefined | Value::Native(_) => "undefined",
                        }
                        .into(),
                    ));
                }
                0x47 => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(if x.is_str() || b.is_str() { Value::Str(x.text() + &b.text()) } else { Value::Float(x.float() + b.float()) });
                }
                0x48 | 0x67 => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    let lt = if op == 0x48 { (x.clone(), b.clone()) } else { (b.clone(), x.clone()) };
                    stack.push(Value::Bool(if x.is_str() || b.is_str() { lt.0.text() < lt.1.text() } else { lt.0.float() < lt.1.float() }));
                }
                0x49 => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(Value::Bool(if x.is_str() || b.is_str() {
                        x.text() == b.text()
                    } else if matches!(x, Value::Float(_)) || matches!(b, Value::Float(_)) {
                        x.float() == b.float()
                    } else if matches!(x, Value::Int(_)) || matches!(b, Value::Int(_)) {
                        x.int() == b.int()
                    } else {
                        true
                    }));
                }
                0x4C => {
                    let v = pop(&mut stack);
                    stack.push(v.clone());
                    stack.push(v);
                }
                0x4D => {
                    let (b, x) = (pop(&mut stack), pop(&mut stack));
                    stack.push(b);
                    stack.push(x);
                }
                0x4E => {
                    let name = pop(&mut stack).text();
                    let obj = pop(&mut stack);
                    stack.push(match obj {
                        Value::Object(o) => self.get(o, &name),
                        Value::Str(s) if name == "length" => Value::Int(s.len() as i32),
                        _ => Value::Undefined,
                    });
                }
                0x4F => {
                    let v = pop(&mut stack);
                    let name = pop(&mut stack).text();
                    if let Value::Object(o) = pop(&mut stack) {
                        self.set(o, &name, v);
                    }
                }
                0x50 | 0x51 => {
                    let v = pop(&mut stack).float();
                    stack.push(Value::Float(if op == 0x50 { v + 1.0 } else { v - 1.0 }));
                }
                0x52 => {
                    let name = pop(&mut stack).text();
                    let obj = pop(&mut stack);
                    let count = pop(&mut stack).int();
                    let args: Vec<Value> = (0..count.max(0)).map(|_| pop(&mut stack)).collect();
                    let v = self.call_method(&obj, &name, &args)?;
                    stack.push(v);
                }
                0x60..=0x65 => {
                    let (b, x) = (pop(&mut stack).int(), pop(&mut stack).int());
                    stack.push(Value::Int(match op {
                        0x60 => x & b,
                        0x61 => x | b,
                        0x62 => x ^ b,
                        0x63 => x.wrapping_shl(b as u32 & 31),
                        0x64 => x >> (b & 31),
                        _ => ((x as u32) >> (b & 31)) as i32,
                    }));
                }
                0x81 => {
                    let f = self.pack.u16(body)? as i32;
                    self.goto(c, f)?;
                }
                0x88 => {
                    pool.clear();
                    let mut p = body + 2;
                    for _ in 0..self.pack.u16(body)? {
                        let s = self.pack.cstr(p)?;
                        p += s.len() as u32 + 1;
                        pool.push(s);
                    }
                }
                0x96 => {
                    let mut p = body;
                    while p < next {
                        let t = self.pack.u8(p)?;
                        p += 1;
                        match t {
                            0 => {
                                let s = self.pack.cstr(p)?;
                                p += s.len() as u32 + 1;
                                stack.push(Value::Str(s));
                            }
                            1 => {
                                stack.push(Value::Float(self.pack.f32(p)?));
                                p += 4;
                            }
                            // FUN_00211720 pushes an integer 0 for null / undefined.
                            2 | 3 => stack.push(Value::Int(0)),
                            4 => {
                                stack.push(regs[self.pack.u8(p)? as usize].clone());
                                p += 1;
                            }
                            5 => {
                                stack.push(Value::Bool(self.pack.u8(p)? != 0));
                                p += 1;
                            }
                            6 => {
                                let bits = (self.pack.u32(p)? as u64) << 32 | self.pack.u32(p + 4)? as u64;
                                stack.push(Value::Float(f64::from_bits(bits) as f32));
                                p += 8;
                            }
                            7 => {
                                stack.push(Value::Int(self.pack.u32(p)? as i32));
                                p += 4;
                            }
                            8 | 9 => {
                                let i = if t == 8 { self.pack.u8(p)? as usize } else { self.pack.u16(p)? as usize };
                                p += if t == 8 { 1 } else { 2 };
                                stack.push(pool.get(i).map_or(Value::Undefined, |s| Value::Str(s.clone())));
                            }
                            _ => p = next,
                        }
                    }
                }
                0x99 => next = (next as i32 + self.pack.s16(body)? as i32) as u32,
                0x9D => {
                    if pop(&mut stack).truthy() {
                        next = (next as i32 + self.pack.s16(body)? as i32) as u32;
                    }
                }
                _ => {}
            }
            let _ = &mut regs;
            a = next;
        }
        Ok(())
    }
}

/// A texture the draw needs: a bitmap character or a font page's texture object (its address).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureKey {
    White,
    Bitmap(u32),
    Object(u32),
    /// The pictures of keyboard keys (`keycaps`, PC-only).
    Keys,
}

/// A vertex in stage pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Triangles sharing a texture, in draw order.
#[derive(Clone, Debug)]
pub struct Batch {
    pub texture: TextureKey,
    pub vertices: Vec<Vertex>,
}

fn rgba_f(c: u32, alpha_mul: f32) -> [f32; 4] {
    [(c & 0xFF) as f32 / 255.0, ((c >> 8) & 0xFF) as f32 / 255.0, ((c >> 16) & 0xFF) as f32 / 255.0, ((c >> 24) & 0xFF) as f32 / 255.0 * alpha_mul]
}

/// FUN_0020F050: one stroke segment (twips) as a 6-vertex GS triangle fan (FUN_00530200(5, 6)). The segment is widened
/// by the line width (h = width >> 1 on one side, r = width − h on the other) across the axis that changes least, and
/// each end is capped by a point on the segment's line pushed out by h at the start and r at the end.
pub fn stroke_fan(x0: i32, y0: i32, x1: i32, y1: i32, width: i32) -> [(i32, i32); 6] {
    let (h, r) = (width >> 1, width - (width >> 1));
    if (y1 - y0).abs() < (x1 - x0).abs() {
        let (end, start) = if x1 > x0 { (r, -h) } else { (-r, h) };
        [(x0, y0 - h), (x1, y1 - h), (x1 + end, y1), (x1, y1 + r), (x0, y0 + r), (x0 + start, y0)]
    } else {
        let (start, end) = if y1 > y0 { (-h, r) } else { (h, -r) };
        [(x0 - h, y0), (x0, y0 + start), (x0 + r, y0), (x1 + r, y1), (x1, y1 + end), (x1 - h, y1)]
    }
}

/// Where a movie draws the pad's buttons (PC-only, for the keyboard's prompts).
#[derive(Clone, Debug, Default)]
struct Buttons {
    /// Bitmaps of a whole button (`prompts::icon`): address and button bit.
    icons: Vec<(u32, u32)>,
    /// Sprites that show only the blank button, on which the map's movies draw a symbol with lines and rings.
    blanks: Vec<u16>,
    /// Texts that are a button's name (`L1`, `SELECT`), beside the shape of the button in a sprite.
    names: Vec<(u16, u32)>,
}

impl Buttons {
    fn find(pack: &FlashPack) -> Buttons {
        let mut out = Buttons::default();
        let mut blank = Vec::new();
        for (a, t) in pack.bitmaps(32) {
            match crate::prompts::icon(t.width, t.height, &t.rgba) {
                Some(crate::prompts::BLANK) => blank.push(a),
                Some(bit) => out.icons.push((a, bit)),
                None => {}
            }
        }
        for c in &pack.characters {
            match c.kind {
                2 if !blank.is_empty() => {
                    let places: Vec<mc3_assets::flash::Place> = pack.frame(c.address, 0).unwrap_or_default().iter().filter(|r| r.kind < 2).filter_map(|r| pack.place(r.address).ok()).collect();
                    if let [one] = places.as_slice()
                        && let Some(shape) = one.character.and_then(|i| pack.character(i)).filter(|c| c.kind == 1)
                    {
                        let mut d = Draw { pack, buttons: &out, batches: Vec::new(), alpha: 1.0 };
                        if d.shape(shape.address, &IDENTITY, &NO_CX).is_ok() && matches!(d.batches.as_slice(), [Batch { texture: TextureKey::Bitmap(a), .. }] if blank.contains(a)) {
                            out.blanks.push(c.id);
                        }
                    }
                }
                6 | 7 => {
                    let bit = if c.kind == 6 {
                        static_button(pack, c.address)
                    } else {
                        pack.u32(c.address + 8).and_then(|a| if a == 0 { Ok(None) } else { Ok(crate::prompts::button_name(&pack.cstr(a)?)) })
                    };
                    out.names.extend(bit.ok().flatten().map(|bit| (c.id, bit)));
                }
                _ => {}
            }
        }
        out
    }
}

/// The button a static text (FUN_00210820's glyph runs) names. Its font has only the letters the movie uses and maps
/// the others to glyph 0, so the names are looked up in the font, not the glyphs.
fn static_button(p: &FlashPack, text: u32) -> Result<Option<u32>> {
    let (mut glyphs, mut font) = (Vec::new(), 0);
    let mut r = p.u32(text + 0x20)?;
    while r != 0 && glyphs.len() < 16 {
        let op = p.u16(r)?;
        r += 2;
        r += match op {
            1 => {
                font = p.character(p.s16(r)? as u16).filter(|c| c.kind == 5).map_or(0, |c| c.address);
                4
            }
            2 => 4,
            3 | 4 => 2,
            5 => {
                let n = p.s16(r)?.max(0) as u32;
                for i in 0..n.min(16) {
                    glyphs.push(p.s16(r + 2 + 4 * i)?);
                }
                2 + 4 * n
            }
            _ => break,
        };
    }
    if font == 0 {
        return Ok(None);
    }
    let named = |name: &str| name.len() == glyphs.len() && name.bytes().zip(&glyphs).all(|(c, &g)| p.u8(font + 0x18 + u32::from(c)).is_ok_and(|i| i16::from(i) == g));
    Ok(crate::prompts::plates().find(|&(name, _)| named(name)).map(|(_, bit)| bit))
}

/// The corners (x0, y0, x1, y1) around `vertices`, and the first one's alpha.
fn bounds<'v>(vertices: impl Iterator<Item = &'v Vertex>) -> Option<([f32; 4], f32)> {
    vertices.fold(None, |b, v| {
        let [x, y] = v.pos;
        let ([x0, y0, x1, y1], alpha) = b.unwrap_or(([x, y, x, y], v.color[3]));
        Some(([x0.min(x), y0.min(y), x1.max(x), y1.max(y)], alpha))
    })
}

struct Draw<'a> {
    pack: &'a FlashPack,
    buttons: &'a Buttons,
    batches: Vec<Batch>,
    alpha: f32,
}

impl Draw<'_> {
    fn push(&mut self, texture: TextureKey, tri: [Vertex; 3]) {
        match self.batches.last_mut() {
            Some(b) if b.texture == texture => b.vertices.extend_from_slice(&tri),
            _ => self.batches.push(Batch { texture, vertices: tri.to_vec() }),
        }
    }

    fn at(w: &[f32; 6], x: f32, y: f32) -> [f32; 2] {
        [w[0] * x + w[2] * y + w[4], w[1] * x + w[3] * y + w[5]]
    }

    /// A key's picture for a button at `rect` (stage corners): as high as the button, at most `widest` of its height
    /// wide (else smaller), about the point `anchor` (0 left, 1 right) of its width.
    fn key_at(&mut self, c: char, [x0, y0, x1, y1]: [f32; 4], widest: f32, anchor: f32, alpha: f32) {
        let aspect = crate::keycaps::atlas().aspect(c);
        let h = (y1 - y0) * (widest / aspect).min(1.0);
        let (x, y) = (x0 + (x1 - x0) * anchor - aspect * h * anchor, (y0 + y1 - h) * 0.5);
        self.key(c, [x, y, x + aspect * h, y + h], &IDENTITY, alpha);
    }

    /// The corners and the alpha of a shape's or a static text's (`text`) vertices, drawn aside.
    fn bounds_of(&self, a: u32, text: bool, w: &[f32; 6], cx: &[i8; 8], alpha: f32) -> Option<([f32; 4], f32)> {
        let mut d = Draw { pack: self.pack, buttons: self.buttons, batches: Vec::new(), alpha };
        if text { d.static_text(a, w, cx) } else { d.shape(a, w, cx) }.ok()?;
        bounds(d.batches.iter().flat_map(|b| &b.vertices))
    }

    /// A key's picture between two corners (x0, y0, x1, y1) under `w`.
    fn key(&mut self, c: char, [x0, y0, x1, y1]: [f32; 4], w: &[f32; 6], alpha: f32) {
        let [u0, v0, u1, v1] = crate::keycaps::atlas().uv(c);
        let v = |x: f32, y: f32, uu: f32, vv: f32| Vertex { pos: Self::at(w, x, y), uv: [uu, vv], color: [1.0, 1.0, 1.0, alpha] };
        let (a, b, c, d) = (v(x0, y0, u0, v0), v(x1, y0, u1, v0), v(x1, y1, u1, v1), v(x0, y1, u0, v1));
        self.push(TextureKey::Keys, [a, b, c]);
        self.push(TextureKey::Keys, [a, c, d]);
    }

    /// FUN_0020F1B8.
    fn shape(&mut self, shape: u32, w: &[f32; 6], cx: &[i8; 8]) -> Result<()> {
        let p = self.pack;
        let (fills, lines, mut cmd) = (p.u32(shape + 8)?, p.u32(shape + 0x0C)?, p.u32(shape + 0x10)?);
        let (mut fill, mut line_color, mut line_width) = (0u32, 0xFFFF_FFFFu32, 20i32);
        for _ in 0..1 << 20 {
            if cmd == 0 {
                break;
            }
            let op = p.s16(cmd)?;
            cmd += 2;
            match op {
                0 => break,
                1 => {
                    let n = p.s16(cmd)? as u32;
                    cmd += 2;
                    let color = rgba_f(transform(line_color, cx), self.alpha);
                    for i in 0..n.saturating_sub(1) {
                        let q = |k: u32| -> Result<i32> { Ok(p.s16(cmd + 4 * i + k)? as i32) };
                        let (x0, y0, x1, y1) = (q(0)?, q(2)?, q(4)?, q(6)?);
                        let v = |(x, y): (i32, i32)| Vertex { pos: Self::at(w, x as f32 * 0.05, y as f32 * 0.05), uv: [0.0; 2], color };
                        let fan = stroke_fan(x0, y0, x1, y1, line_width).map(v);
                        for k in 1..5 {
                            self.push(TextureKey::White, [fan[0], fan[k], fan[k + 1]]);
                        }
                    }
                    cmd += 4 * n;
                }
                2 => {
                    let n = p.s16(cmd)? as u32;
                    cmd += 2;
                    let mut vs = Vec::with_capacity(n as usize);
                    for i in 0..n {
                        vs.push(self.vertex(p.s16(cmd + 4 * i)?, p.s16(cmd + 4 * i + 2)?, fill, w, cx)?);
                    }
                    cmd += 4 * n;
                    let bitmap = if fill != 0 { p.u32(fill + 0x20)? } else { 0 };
                    let tex = if bitmap != 0 && p.character_at(bitmap).is_some_and(|c| c.kind == 4) { TextureKey::Bitmap(bitmap) } else { TextureKey::White };
                    // PC-only: a pad button's picture is the bound key's while the keyboard is in use, inside its
                    // slot: the front end's movies cut off what goes past it.
                    if let Some(key) = self.buttons.icons.iter().find(|(a, _)| *a == bitmap).and_then(|&(_, bit)| crate::prompts::key_for(bit)) {
                        if let Some((rect, alpha)) = bounds(vs.iter()) {
                            self.key_at(key, rect, 1.2, 0.5, alpha);
                        }
                        continue;
                    }
                    for i in 1..vs.len().saturating_sub(1) {
                        self.push(tex, [vs[0], vs[i], vs[i + 1]]);
                    }
                }
                3 => cmd += 4,
                4 => {
                    let i = p.s16(cmd)?;
                    cmd += 2;
                    if i != 0 {
                        fill = fills + 0x28 * (i as u32 - 1);
                    }
                }
                5 => {
                    let i = p.s16(cmd)?;
                    cmd += 2;
                    if i != 0 {
                        let l = lines + 8 * (i as u32 - 1);
                        line_width = p.u16(l)? as i32;
                        line_color = p.u32(l + 4)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn vertex(&self, x: i16, y: i16, fill: u32, w: &[f32; 6], cx: &[i8; 8]) -> Result<Vertex> {
        let p = self.pack;
        let (px, py) = (x as f32 * 0.05, y as f32 * 0.05);
        let mut v = Vertex { pos: Self::at(w, px, py), ..Default::default() };
        let mut color = 0xFFFF_FFFFu32;
        if fill != 0 {
            color = p.u32(fill + 4)?;
            let m: Vec<f32> = (0..6).map(|k| p.f32(fill + 8 + 4 * k)).collect::<Result<_>>()?;
            v.uv = [m[0] * px + m[2] * py + m[4], m[1] * px + m[3] * py + m[5]];
            let g = p.u32(fill + 0x24)?;
            if g != 0 {
                let gm: Vec<f32> = (0..6).map(|k| p.f32(g + 4 * k)).collect::<Result<_>>()?;
                let (gx, gy) = (gm[0] * x as f32 + gm[2] * y as f32 + gm[4], gm[1] * x as f32 + gm[3] * y as f32 + gm[5]);
                let t = if p.u8(g + 0x19)? == 0 { (gx + 16384.0) * 0.007_781_982 } else { (gx * gx + gy * gy).max(0.0).sqrt() / 64.250_984 };
                let ti = t.clamp(0.0, 255.0) as i32;
                let (stops, ratios, colors) = (p.u8(g + 0x18)? as u32, p.u32(g + 0x1C)?, p.u32(g + 0x20)?);
                color = p.u32(colors)?;
                for i in 0..stops.saturating_sub(1) {
                    let (r0, r1) = (p.u8(ratios + i)? as i32, p.u8(ratios + i + 1)? as i32);
                    if r0 <= ti && ti <= r1 {
                        if r1 == r0 {
                            break;
                        }
                        let (c0, c1) = (p.u32(colors + 4 * i)?, p.u32(colors + 4 * i + 4)?);
                        color = 0;
                        for k in 0..4 {
                            let (a, b) = (((c0 >> (8 * k)) & 0xFF) as i32, ((c1 >> (8 * k)) & 0xFF) as i32);
                            color |= (((a + (b - a) * (ti - r0) / (r1 - r0)) & 0xFF) as u32) << (8 * k);
                        }
                        break;
                    }
                }
            }
        }
        v.color = rgba_f(transform(color, cx), self.alpha);
        Ok(v)
    }

    /// FUN_00210258: one glyph quad from a font page.
    fn glyph(&mut self, page: u32, idx: i32, x: i32, y: i32, scale: f32, w: &[f32; 6], color: [f32; 4]) -> Result<()> {
        let p = self.pack;
        let map = p.u32(page + 0x0C)?;
        let ti = if map == 0 { 0 } else { p.u8(map + idx as u32)? as u32 };
        let tex = p.u32(p.u32(page)? + 4 * ti)?;
        let g = p.u32(page + 4)? + 12 * idx as u32;
        let (u, v, gw, gh) = (p.u8(g)? as f32, p.u8(g + 1)? as f32, p.u8(g + 2)? as f32, p.u8(g + 3)? as f32);
        let (u0, v0, u1, v1) = (u / 128.0 + 1.0 / 256.0, v / 128.0 + 1.0 / 256.0, (u + gw) / 128.0 + 1.0 / 256.0, (v + gh) / 128.0 + 1.0 / 256.0);
        let (l, t, r, b) = (x + p.s16(g + 4)? as i32, y + p.s16(g + 6)? as i32, x + p.s16(g + 8)? as i32, y + p.s16(g + 10)? as i32);
        let vx = |px: i32, py: i32, uu: f32, vv: f32| Vertex { pos: Self::at(w, px as f32 * scale, py as f32 * scale), uv: [uu, vv], color };
        let (a, bb, c, d) = (vx(l, t, u0, v0), vx(r, t, u1, v0), vx(r, b, u1, v1), vx(l, b, u0, v1));
        self.push(TextureKey::Object(tex), [a, bb, c]);
        self.push(TextureKey::Object(tex), [a, c, d]);
        Ok(())
    }

    /// FUN_00210820.
    fn static_text(&mut self, text: u32, world: &[f32; 6], cx: &[i8; 8]) -> Result<()> {
        let p = self.pack;
        let tm: [f32; 6] = (0..6).map(|k| p.f32(text + 8 + 4 * k)).collect::<Result<Vec<_>>>()?.try_into().unwrap();
        let w = mul(&tm, world);
        let mut r = p.u32(text + 0x20)?;
        let (mut font, mut color, mut height, mut x, mut y, mut scale) = (0u32, 0xFFFF_FFFFu32, 0i32, 0i32, 0i32, 0.0f32);
        for _ in 0..1 << 16 {
            if r == 0 {
                break;
            }
            let op = p.u16(r)?;
            r += 2;
            match op {
                0 => break,
                1 => {
                    font = p.character(p.s16(r)? as u16).filter(|c| c.kind == 5).map_or(0, |c| c.address);
                    height = p.s16(r + 2)? as i32;
                    scale = height as f32 / 20480.0;
                    r += 4;
                }
                2 => {
                    color = p.u16(r)? as u32 | (p.u16(r + 2)? as u32) << 16;
                    r += 4;
                }
                3 | 4 => {
                    let v = if height == 0 { 0 } else { ((p.s16(r)? as i32) << 10) / height };
                    if op == 3 { y = v } else { x = v }
                    r += 2;
                }
                5 => {
                    let n = p.s16(r)?.max(0) as u32;
                    r += 2;
                    let page = if font == 0 { None } else { p.font_page(font, height as i16)? };
                    let col = rgba_f(transform(color, cx), self.alpha);
                    for i in 0..n {
                        let (idx, adv) = (p.s16(r + 4 * i)? as i32, p.s16(r + 4 * i + 2)? as i32);
                        if let Some(page) = page {
                            self.glyph(page, idx, x, y, scale, &w, col)?;
                        }
                        if height != 0 {
                            x += (adv << 10) / height;
                        }
                    }
                    r += 4 * n;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// FUN_00210D80 with the clip's run-time text (+0x40), or the initial text (+0x08, when u16 +0x10 is set).
    fn edit_text(&mut self, edit: u32, runtime: Option<&str>, w: &[f32; 6], cx: &[i8; 8]) -> Result<()> {
        let p = self.pack;
        let text = match runtime {
            Some(t) => crate::prompts::menu(t).as_bytes().to_vec(),
            None if p.u16(edit + 0x10)? != 0 && p.u32(edit + 8)? != 0 => crate::prompts::menu(&p.cstr(p.u32(edit + 8)?)?).as_bytes().to_vec(),
            None => return Ok(()),
        };
        let Some(font) = p.character(p.u16(edit + 0x18)?).filter(|c| c.kind == 5) else { return Ok(()) };
        let font = font.address;
        let (height, width, align) = (p.u16(edit + 0x1A)? as i32, p.u32(edit + 0x1C)? as i32, p.u8(edit + 0x2C)?);
        let scale = height as f32 / 20480.0;
        let page = p.font_page(font, height as i16)?;
        let advances = p.u32(font + 0x14)?;
        // A key's picture (PC-only) is glyph −(its character): as high as a line's ascent and a little.
        let cap_h = p.s16(font + 0x9A)? as f32 * 1.1;
        let key_of = |g: i32| char::from_u32(g.unsigned_abs()).filter(|_| g < 0);
        let advance = |g: i32| -> Result<i32> { Ok(if let Some(c) = key_of(g) { (cap_h * (crate::keycaps::atlas().aspect(c) + 0.1)) as i32 } else if advances == 0 { 800 } else { p.u16(advances + 2 * g as u32)? as i32 }) };
        let glyph_index = |code: u32| -> Result<i32> {
            if code < 0x80 {
                return Ok(p.u8(font + 0x18 + code)? as i32);
            }
            if char::from_u32(code).is_some_and(crate::keycaps::is_key) {
                return Ok(-(code as i32));
            }
            let list = p.u32(font + 0x10)?;
            for i in 0..p.s16(font + 8)?.max(0) as u32 {
                if p.u16(list + 2 * i)? as u32 == code {
                    return Ok(i as i32);
                }
            }
            Ok(0)
        };
        let next_code = |s: &[u8], i: &mut usize| -> u32 {
            let b = s[*i] as u32;
            *i += 1;
            if b < 0x80 {
                b
            } else if (b as u8).wrapping_add(0x40) < 0x20 && *i < s.len() {
                *i += 1;
                (s[*i - 1] as u32 & 0x3F) | (b & 0x1F) << 6
            } else if (b as u8).wrapping_add(0x20) < 0x10 && *i + 1 < s.len() {
                *i += 2;
                (s[*i - 1] as u32 & 0x3F) | (b & 0xF) << 12 | (s[*i - 2] as u32 & 0x3F) << 6
            } else {
                0x20
            }
        };
        let color = rgba_f(transform(p.u32(edit + 0x14)?, cx), self.alpha);
        let ascent = p.s16(font + 0x9A)? as i32;
        let step = ascent + p.s16(font + 0x9C)? as i32 + p.s16(edit + 0x12)? as i32;
        let (mut y, mut pos) = (ascent, 0usize);
        for _ in 0..256 {
            if pos >= text.len() {
                break;
            }
            let mut i = pos;
            while i < text.len() && (text[i] == b' ' || text[i] == b'\r') {
                i += 1;
            }
            let (mut count, mut line_w, mut at_space, mut n, mut last) = (0, 0, 0, 0, false);
            if i < text.len() && text[i] != b'\r' {
                let (mut j, mut wsum) = (i, 0);
                loop {
                    let before = wsum;
                    n += 1;
                    if text[j] == b' ' {
                        count = n;
                        at_space = before;
                    }
                    wsum += advance(glyph_index(next_code(&text, &mut j))?)?;
                    if width < wsum {
                        if at_space == 0 {
                            count = n - 1;
                            line_w = before;
                        } else {
                            line_w = at_space;
                        }
                        break;
                    }
                    if j >= text.len() || text[j] == b'\r' {
                        count = n;
                        line_w = wsum;
                        last = true;
                        break;
                    }
                }
            } else {
                last = true;
            }
            if line_w == 0 && count == 0 {
                break;
            }
            let off = match align {
                1 => width - line_w,
                2 => (width - line_w) >> 1,
                _ => 0,
            };
            let extra = if align == 3 && !last && count > 1 { (width - line_w) / (count - 1) } else { 0 };
            pos = i;
            let mut x = 0;
            for _ in 0..count {
                if pos >= text.len() {
                    break;
                }
                let g = glyph_index(next_code(&text, &mut pos))?;
                if let Some(c) = key_of(g) {
                    // Centred on the capitals, which stand about 0.72 of the ascent above the baseline `y`.
                    let (l, mid) = ((x + off) as f32, y as f32 - ascent as f32 * 0.36);
                    let r = [l, mid - cap_h * 0.5, l + cap_h * crate::keycaps::atlas().aspect(c), mid + cap_h * 0.5];
                    self.key(c, r.map(|v| v * scale), w, color[3]);
                } else if let Some(page) = page {
                    self.glyph(page, g, x + off, y, scale, w, color)?;
                }
                x += advance(g)? + extra;
            }
            y += step;
        }
        Ok(())
    }

    /// FUN_0020FF18 in the up state.
    fn button(&mut self, player: &Player, button: u32, world: &[f32; 6], cx: &[i8; 8]) -> Result<()> {
        let p = self.pack;
        let recs = p.u32(button + 0x0C)?;
        for i in 0..p.u8(button + 9)? as u32 {
            let r = recs + 0x28 * i;
            if p.u8(r)? & 1 == 0 {
                continue;
            }
            let Some(c) = p.character_at(p.u32(r + 0x24)?) else { continue };
            let m: [f32; 6] = (0..6).map(|k| p.f32(r + 4 + 4 * k)).collect::<Result<Vec<_>>>()?.try_into().unwrap();
            let w = mul(&m, world);
            let own: [i8; 8] = p.bytes(r + 0x1C, 8)?.iter().map(|&b| b as i8).collect::<Vec<_>>().try_into().unwrap();
            let cx2 = concat(&own, cx);
            match c.kind {
                1 => self.shape(c.address, &w, &cx2)?,
                6 => self.static_text(c.address, &w, &cx2)?,
                7 => self.edit_text(c.address, None, &w, &cx2)?,
                _ => {}
            }
        }
        let _ = player;
        Ok(())
    }
}

impl Player {
    /// The display as triangle batches in stage pixels (FUN_0020D3D0's world and colour composition, the leaf
    /// draws).
    pub fn draw(&self) -> Result<Vec<Batch>> {
        let mut d = Draw { pack: &self.pack, buttons: &self.buttons, batches: Vec::new(), alpha: 1.0 };
        self.draw_clip(&mut d, 0, &IDENTITY, &NO_CX, 255, 0xFFFFFF, 0)?;
        Ok(d.batches)
    }

    /// PC-only: the keys for the buttons that `children` of a sprite make up together, while the keyboard is in use;
    /// returns the children they stand for.
    fn draw_keys(&self, d: &mut Draw, children: &[usize], world: &[f32; 6], cx: &[i8; 8]) -> Vec<usize> {
        let mut hidden = Vec::new();
        let character = |ch: usize| self.clips[ch].character;
        let place = |ch: usize| {
            let c = &self.clips[ch];
            mul(&mul(&[c.xscale / 100.0, 0.0, 0.0, c.yscale / 100.0, c.x, c.y], &c.place), world)
        };
        // The map's: a blank button, then its symbol: three lines a triangle, a line and its mirror a cross, two
        // rings a circle.
        for (i, &ch) in children.iter().enumerate().filter(|(_, ch)| self.buttons.blanks.contains(&character(**ch).id)) {
            let Some(&first) = children.get(i + 1) else { continue };
            let parts = children[i + 1..].iter().take_while(|&&c| character(c).id == character(first).id).count();
            let bit = match parts {
                3 => 0x10,
                2 if self.clips[children[i + 2]].place[0] < 0.0 => 0x40,
                2 => 0x20,
                _ => continue,
            };
            let Some(key) = crate::prompts::key_for(bit) else { continue };
            let shape = self.pack.frame(character(ch).address, 0).ok().and_then(|f| self.pack.place(f.iter().find(|r| r.kind < 2)?.address).ok());
            let Some(at) = shape.and_then(|p| {
                let w = p.matrix.map_or(place(ch), |m| mul(&m, &place(ch)));
                d.bounds_of(self.pack.character(p.character?)?.address, false, &w, cx, 1.0)
            }) else { continue };
            d.key_at(key, at.0, 1.5, 1.0, at.1);
            hidden.extend(&children[i..=i + parts]);
        }
        // The shoulder buttons and SELECT: names on one shape.
        let mut names: Vec<(usize, u32)> = children.iter().filter_map(|&ch| {
            let bit = self.buttons.names.iter().find(|(id, _)| *id == character(ch).id)?.1;
            self.clips[ch].text.as_deref().is_none_or(|t| crate::prompts::button_name(t) == Some(bit)).then_some((ch, bit))
        }).collect();
        names.sort_by(|a, b| place(a.0)[4].total_cmp(&place(b.0)[4]));
        let shapes: Vec<usize> = children.iter().copied().filter(|&ch| character(ch).kind == 1).collect();
        // The garage's SELECT stands under a small plate, so the names count too.
        let texts = names.iter().map(|n| n.0).filter(|&ch| character(ch).kind == 6);
        let all = shapes.iter().copied().chain(texts).filter_map(|ch| d.bounds_of(character(ch).address, character(ch).kind == 6, &place(ch), cx, self.clips[ch].alpha as f32 / 255.0)).reduce(|(a, t), (b, _)| ([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])], t));
        // The arcade's movie prints SELECT twice, a little apart, to make it bold: one button, one key.
        let mut bits: Vec<u32> = names.iter().map(|n| n.1).collect();
        bits.dedup();
        let keys: Vec<char> = bits.into_iter().filter_map(crate::prompts::key_for).collect();
        if let Some(([x0, y0, x1, y1], alpha)) = all.filter(|_| !keys.is_empty()) {
            let part = (x1 - x0) / keys.len() as f32;
            for (i, &key) in keys.iter().enumerate() {
                let left = x0 + part * i as f32;
                d.key_at(key, [left, y0, left + part, y1], part * 0.94 / (y1 - y0).max(0.01), 0.5, alpha);
            }
            hidden.extend(shapes);
            hidden.extend(names.iter().map(|n| n.0));
        }
        hidden
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_clip(&self, d: &mut Draw, c: usize, parent: &[f32; 6], parent_cx: &[i8; 8], parent_alpha: u8, parent_color: u32, depth: usize) -> Result<()> {
        if depth > 32 {
            return Ok(());
        }
        let clip = &self.clips[c];
        let rad = clip.rotation as f32 * 0.017_453_292;
        let s = [clip.xscale / 100.0, 0.0, 0.0, clip.yscale / 100.0, 0.0, 0.0];
        let r = [rad.cos(), rad.sin(), -rad.sin(), rad.cos(), 0.0, 0.0];
        let t = [1.0, 0.0, 0.0, 1.0, clip.x, clip.y];
        let world = mul(&mul(&mul(&mul(&s, &r), &t), &clip.place), parent);
        let mut cx = concat(&clip.place_cx, parent_cx);
        cx[3] = (cx[3] as i32 * parent_alpha as i32 / 0xFF) as i8;
        cx[0] = (cx[0] as i32 * (parent_color & 0xFF) as i32 / 0xFF) as i8;
        cx[1] = (cx[1] as i32 * ((parent_color >> 8) & 0xFF) as i32 / 0xFF) as i8;
        cx[2] = (cx[2] as i32 * ((parent_color >> 16) & 0xFF) as i32 / 0xFF) as i8;
        if !clip.children.is_empty() {
            let children: Vec<usize> = clip.children.values().copied().filter(|&ch| self.clips[ch].placed).collect();
            let hidden = self.draw_keys(d, &children, &world, &cx);
            for &ch in children.iter().filter(|ch| !hidden.contains(ch)) {
                self.draw_clip(d, ch, &world, &cx, clip.alpha, clip.text_color, depth + 1)?;
            }
            return Ok(());
        }
        d.alpha = clip.alpha as f32 / 255.0;
        match clip.character.kind {
            1 => d.shape(clip.character.address, &world, &cx)?,
            3 => d.button(self, clip.character.address, &world, &cx)?,
            6 => d.static_text(clip.character.address, &world, &cx)?,
            7 => d.edit_text(clip.character.address, clip.text.as_deref(), &world, &cx)?,
            _ => {}
        }
        d.alpha = 1.0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read live in the garage: the tune's values and the text drawn from them, and the movie's bar figures.
    #[test]
    fn decimals_are_cut_not_rounded() {
        let read = [0.249_977_99, 0.069_978, 1.85, 2.100_797, 2.359_193_8, 2.609_991].map(|v| fixed(v, 3));
        assert_eq!(read, ["0.249", "0.069", "1.850", "2.100", "2.359", "2.609"]);
        let bars = [28.4, 27.4, 13.6, 25.7, 20.7].map(|v: f32| fixed(v, 6)[..4].to_owned());
        assert_eq!(bars, ["28.3", "27.3", "13.6", "25.7", "20.7"]);
        assert_eq!([fixed(-0.5, 1), fixed(3.0, 2), fixed(9.99, 0)], ["-0.5", "3.00", "9"]);
    }

    #[test]
    fn movie_float_text_preserves_the_fraction_before_string_extract() {
        assert_eq!(Value::Float(25.8).text(), "25.799999");
        assert_eq!(Value::Float(13.6).text(), "13.600000");
        assert_eq!(Value::Float(20.7).text(), "20.700000");
        assert_eq!(Value::Float(25.0).text(), "25");
    }

    #[test]
    fn strokes_are_capped_hexagons() {
        // FUN_0020F050 with width 20 (h = r = 10): a horizontal segment left to right and back, a vertical one down.
        assert_eq!(stroke_fan(0, 0, 100, 0, 20), [(0, -10), (100, -10), (110, 0), (100, 10), (0, 10), (-10, 0)]);
        assert_eq!(stroke_fan(100, 0, 0, 0, 20), [(100, -10), (0, -10), (-10, 0), (0, 10), (100, 10), (110, 0)]);
        assert_eq!(stroke_fan(0, 0, 0, 100, 21), [(-10, 0), (0, -10), (11, 0), (11, 100), (0, 111), (-10, 100)]);
        assert_eq!(stroke_fan(0, 100, 0, 0, 21), [(-10, 100), (0, 110), (11, 100), (11, 0), (0, -11), (-10, 0)]);
    }

    #[test]
    fn member_names_fold_case() {
        // FUN_00432850 folds only `A`..`Z`.
        assert_eq!(key("Showcredits"), key("ShowCredits"));
        assert_eq!(key("_X[1]"), "_x[1]");
    }

    #[test]
    fn colour_transforms_concat_and_apply() {
        // FUN_0020E458's ((c · mul) >> 8) · 4 drops the low two bits, even for the identity transform.
        assert_eq!(transform(0xFF80_4020, &NO_CX), 0xFC80_4020);
        let half: [i8; 8] = [32, 32, 32, 32, 0, 0, 0, 0];
        assert_eq!(concat(&half, &NO_CX), half);
        assert_eq!(transform(0xFFFF_FFFF, &half) >> 24, 0x7C);
    }

    /// PC-only: the button pictures the shipped movies build from parts, when the extracted data is present.
    #[test]
    fn composed_buttons_are_found() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash");
        let find = |name: &str| Some(Buttons::find(&FlashPack::parse(mc3_assets::fs::read(dir.join(name)).ok()?).unwrap()));
        let Some(map) = find("navsys.pck") else { return };
        assert_eq!(map.blanks, [31]);
        assert_eq!(map.names, [(18, 4), (19, 8)]);
        assert_eq!(find("navsys_t.pck").unwrap().blanks, [27]);
        assert_eq!(find("garage.pck").unwrap().names, [(32, 0x100)]);
        assert_eq!(find("legal_en.pck").unwrap().names, []);
    }

    /// Against the extracted data when present: legal_en's "legal" clip moves itself onto the stage.
    #[test]
    fn legal_screen_plays_onto_the_stage() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash");
        if !dir.join("legal_en.pck").file_on_disk() { return; }
        for lang in ["en", "fr", "de", "it", "es"] {
            let data = mc3_assets::overlay::read(dir.join(format!("legal_{lang}.pck"))).unwrap();
            let mut p = Player::new(FlashPack::parse(data).unwrap()).unwrap();
            assert_eq!(p.get_global("StartOfTransitionOut").float(), 0.0);
            for _ in 0..60 {
                p.step().unwrap();
            }
            let Value::Object(Obj::Clip(legal)) = p.get(Obj::Clip(0), "legal") else { panic!("no legal clip") };
            assert_eq!(p.clips[legal].x, -700.0);
            let batches = p.draw().unwrap();
            // Shapes, bitmap fills and the text's glyph pages all drawn.
            assert!(batches.iter().any(|b| matches!(b.texture, TextureKey::Bitmap(_))));
            assert!(batches.iter().any(|b| matches!(b.texture, TextureKey::Object(_))));
            assert!(batches.iter().map(|b| b.vertices.len()).sum::<usize>() > 1000);
        }
    }

    /// The loading screen's transition handshake (FUN_001AC1E8 / FUN_001AAB40) on Atlanta's generic loading movie:
    /// after `StartOfTransitionOut` = 1 the movie plays its transition out and sets `EndOfTransitionOut` = 1.
    #[test]
    fn loading_screen_transitions_out_on_request() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/loading_generic_a.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(FlashPack::parse(data).unwrap()).unwrap();
        p.set_global("showMenus", Value::Int(1));
        p.set_global("system", Value::Str("ps2".into()));
        p.set_global("lang", Value::Str("en".into()));
        for _ in 0..120 {
            p.step().unwrap();
        }
        assert_ne!(p.get_global("EndOfTransitionOut").int(), 1);
        assert!(!p.draw().unwrap().is_empty());
        p.set_global("StartOfTransitionOut", Value::Int(1));
        let steps = (0..600).find(|_| {
            p.step().unwrap();
            p.get_global("EndOfTransitionOut").int() == 1
        });
        assert!(steps.is_some(), "no transition out");
    }

    /// The top-level helpers (FUN_0020DA88): `Math.sin`, `new Color(clip).setRGB`, `new Array(…)`.
    #[test]
    fn helpers_follow_the_natives() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/legal_en.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(FlashPack::parse(data).unwrap()).unwrap();
        let Value::Object(math) = p.get(Obj::Clip(0), "Math") else { panic!("no Math") };
        assert_eq!(p.call_method(&Value::Object(math), "sin", &[Value::Float(std::f32::consts::FRAC_PI_2)]).unwrap(), Value::Float(1.0));
        let color = p.construct("Color", vec![Value::Object(Obj::Clip(0))]);
        p.call_method(&color, "setRGB", &[Value::Int(0x112233)]).unwrap();
        // setRGB writes low / middle / high to +0x4C / +0x4D / +0x4E: the property reads it byte-swapped.
        assert_eq!(p.get(Obj::Clip(0), "textColor"), Value::Int(0x332211));
        let Value::Object(arr) = p.construct("Array", vec![Value::Int(7), Value::Int(9)]) else { panic!() };
        assert_eq!((p.get(arr, "length"), p.get(arr, "1")), (Value::Int(2), Value::Int(9)));
        // Sound: attachSound names it, start / stop hand it to the game's front-end voice.
        let sound = p.construct("Sound", Vec::new());
        p.call_method(&sound, "attachSound", &[Value::Str("BODY".into())]).unwrap();
        p.call_method(&sound, "start", &[]).unwrap();
        p.call_method(&sound, "stop", &[]).unwrap();
        assert_eq!(p.sounds, vec![Some("BODY".to_string()), None]);
    }

    /// FUN_0020C540: a name a clip or object lacks is looked up in the top-level table, then in `_global`.
    #[test]
    fn unknown_names_fall_back_to_the_table_then_global() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/legal_en.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(FlashPack::parse(data).unwrap()).unwrap();
        p.set_global("lang", Value::Str("en".into()));
        assert_eq!(p.get(Obj::Clip(0), "lang"), Value::Str("en".into()));
        assert_eq!(p.get(Obj::Clip(0), "_global"), Value::Object(p.global));
        let Value::Object(arr) = p.construct("Array", Vec::new()) else { panic!() };
        assert_eq!(p.get(arr, "lang"), Value::Str("en".into()));
        assert_eq!(p.get(arr, "this"), Value::Object(arr));
        // The clip's own variable wins.
        p.set(Obj::Clip(0), "lang", Value::Int(3));
        assert_eq!(p.get(Obj::Clip(0), "lang"), Value::Int(3));
        assert_eq!(p.get(Obj::Clip(0), "nothing"), Value::Undefined);
    }

    /// The reward movie's button key condition (key 13, Enter): cross held after the panel's animation runs the
    /// button's press actions, which set `_global.continueOn`; the panel then fades out and sets `_global.ready`.
    #[test]
    fn cross_continues_the_reward_movie() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/reward01_en.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(FlashPack::parse(data).unwrap()).unwrap();
        p.set_global("initGlobals", Value::Int(1));
        let dt = 1.0 / p.pack.frame_rate.max(1.0);
        for _ in 0..600 {
            p.update(dt).unwrap();
        }
        assert_ne!(p.get_global("continueOn").int(), 1);
        p.set_pad(0x40);
        p.update(dt).unwrap();
        p.set_pad(0);
        assert_eq!(p.get_global("continueOn").int(), 1);
        let ready = (0..600).find(|_| {
            p.update(dt).unwrap();
            p.get_global("ready").int() == 1
        });
        assert!(ready.is_some(), "no ready");
    }
}

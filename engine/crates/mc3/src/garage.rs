//! The garage's performance upgrades (X-14; customisation.md "Performance upgrades"): the levels a car config holds,
//! the prices its front-end pack lists, the profile's record of the parts bought for the car, the purchase
//! (FUN_0032D920) and Auto Upgrade (FUN_0032E710 / FUN_0032E510 / FUN_0032E2C0).
//!
//! Categories (the garage's indices, FUN_004AE568 / FUN_004AE470):
//! 0 power: exhaust, headers, intake, turbo, engine, computer, nitrous (`EngineState0..6`, config +0x52..+0x58);
//! 1 transmission: clutch, gear kits (`TransState0..1`, +0x59); 2 chassis: suspension, sway bars
//! (`SuspensionState0..1`, +0x5B); 3 brakes (`BrakeState0`, +0x5D); 4 tires (`TireState0`, +0x5E); 5 hydraulics:
//! air suspension, hydraulics (`HydraulicsState0..1`, +0x5F).

use crate::flash::{Player, Value};
use mc3_assets::tune::Tune;

/// The carcfg keys of the 15 level bytes +0x52..+0x60, in order.
pub const STATE_KEYS: [&str; 15] = [
    "EngineState0", "EngineState1", "EngineState2", "EngineState3", "EngineState4", "EngineState5", "EngineState6", "TransState0",
    "TransState1", "SuspensionState0", "SuspensionState1", "BrakeState0", "TireState0", "HydraulicsState0", "HydraulicsState1",
];

/// Each category's first byte (+0x52 + this).
const FIRST: [usize; 6] = [0, 7, 9, 11, 12, 13];

/// The pack's price lists by category and item (FUN_0032E2C0's names; category 5 has none).
pub const PRICE_LISTS: [&[&str]; 5] = [
    &[
        "ExhaustUpgradePrice", "HeadersUpgradePrice", "IntakeUpgradePrice", "TurboUpgradePrice", "EngineUpgradePrice", "ComputerUpgradePrice",
        "NitrousUpgradePrice",
    ],
    &["ClutchUpgradePrice", "GearKitsUpgradePrice"],
    &["SuspensionUpgradePrice", "SwayBarsUpgradePrice"],
    &["BrakesUpgradePrice"],
    &["TiresUpgradePrice"],
];

/// The first ownership bit of each category (FUN_00327950: base + 3 · item, plus the level).
const BIT_BASE: [u32; 6] = [0, 0x15, 0x1B, 0x21, 0x24, 0x28];

/// A car config's upgrade levels and the bits the config changes set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Upgrades {
    pub state: [u8; 15],
    /// Config +4: bit 0x80 set by every level write (the car re-applies its config, vehicle-setup.md).
    pub flags: u32,
    /// Config +0xD8: the garage's part-change bits (FUN_004AE308, set by FUN_00327B28).
    pub changed: u32,
}

impl Upgrades {
    pub fn from_carcfg(cfg: &Tune) -> Upgrades {
        let mut u = Upgrades::default();
        for (s, k) in u.state.iter_mut().zip(STATE_KEYS) {
            *s = cfg.i32(k, 0) as u8;
        }
        u
    }

    /// FUN_004AE568: a level (200 for a category past 5).
    pub fn level(&self, cat: usize, item: usize) -> u8 {
        if cat < 6 { self.state.get(FIRST[cat] + item).copied().unwrap_or(0) } else { 200 }
    }

    /// FUN_004AE470: a level written, the config marked changed. Setting the air suspension (5, 0) to a non-zero
    /// level also sets the profile's airbag pattern (options +0x55E, FUN_004BBD10) to it: returned.
    pub fn set_level(&mut self, cat: usize, item: usize, level: u8) -> Option<u8> {
        let mut pattern = None;
        if cat < 6 {
            if cat == 5 && item == 0 && level != 0 {
                pattern = Some(level);
            }
            if let Some(s) = self.state.get_mut(FIRST[cat] + item) {
                *s = level;
            }
            self.flags |= 0x80;
        }
        pattern
    }
}

/// The pack's price lists (`<Part>UpgradePrice` arrays of `"$<n>.00"` strings, index = level; FUN_00320940 /
/// FUN_003209C0). None where the pack has no list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prices {
    pub lists: [Vec<Option<Vec<String>>>; 5],
}

impl Prices {
    /// From a car's `ms_vp_<car>` movie after its first frame.
    pub fn from_player(p: &Player) -> Prices {
        let mut out = Prices::default();
        for (cat, names) in PRICE_LISTS.iter().enumerate() {
            out.lists[cat] = names
                .iter()
                .map(|n| match p.get_global(n) {
                    Value::Object(o) => {
                        let len = p.get(o, "length").int();
                        Some((0..len.max(0)).map(|k| p.get(o, &k.to_string()).text()).collect())
                    }
                    _ => None,
                })
                .collect();
        }
        out
    }

    /// FUN_00320940: the list's length (−1 without one).
    pub fn len(&self, cat: usize, item: usize) -> i32 {
        match self.lists.get(cat).and_then(|l| l.get(item)) {
            Some(Some(v)) => v.len() as i32,
            _ => -1,
        }
    }

    /// Element `level` parsed with "$%d.00" (FUN_0042FAE0; 0 when it does not parse).
    pub fn price(&self, cat: usize, item: usize, level: usize) -> i32 {
        let Some(Some(v)) = self.lists.get(cat).and_then(|l| l.get(item)) else { return 0 };
        v.get(level).map_or(0, |s| dollars(s))
    }
}

/// `sscanf(s, "$%d.00")`'s first conversion: blanks skipped, a `$`, then a decimal integer (0 when none).
pub fn dollars(s: &str) -> i32 {
    let s = s.trim_start();
    let Some(rest) = s.strip_prefix('$') else { return 0 };
    let rest = rest.trim_start();
    let (neg, digits) = match rest.as_bytes().first() {
        Some(b'-') => (true, &rest[1..]),
        Some(b'+') => (false, &rest[1..]),
        _ => (false, rest),
    };
    let n = digits.bytes().take_while(u8::is_ascii_digit).fold(0i32, |n, d| n.wrapping_mul(10).wrapping_add((d - b'0') as i32));
    if neg { -n } else { n }
}

/// The profile's record of one vehicle (options +0x845C + vehicle · 0x1BC, FUN_004AEC58): what has been spent on it
/// (+4) and its performance parts bought (set 0x23 of FUN_004AF158: the bits at +0x16F).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarRecord {
    pub spent: i32,
    pub perf_owned: u64,
    /// Nonzero visual catalogue bytes (record offset, bits), independent of PC mesh IDs.
    pub visual_owned: Vec<(u16, u8)>,
}

impl CarRecord {
    // FUN_00302CC0 appends the six part tables in mesh order. Record order differs.
    const BODY_OFFSETS: [u16; 6] = [0x18e, 0x191, 0x194, 0x19d, 0x197, 0x1a0];

    pub fn merge_body(&mut self, body: &Body) {
        for (kind, base) in Self::BODY_OFFSETS.into_iter().enumerate() {
            for (i, bits) in body.owned_mask(kind).to_le_bytes()[..3].iter().copied().enumerate() {
                if bits == 0 { continue; }
                let offset = base + i as u16;
                self.remember_visual(offset, bits);
            }
        }
    }

    pub fn restore_body(&self, body: &mut Body) {
        for (kind, base) in Self::BODY_OFFSETS.into_iter().enumerate() {
            for &(offset, byte) in &self.visual_owned {
                if (base..base + 3).contains(&offset) {
                    body.remember(kind, u32::from(byte) << (8 * (offset - base)));
                }
            }
        }
    }

    // FUN_004AF158 slot 6, indexed by decaltextures.txt's all block.
    fn vinyl_bit(index: u16) -> Option<(u16, u8)> {
        (index < 2640).then(|| (0x25 + index / 8, 1 << (index % 8)))
    }

    pub fn owns_vinyl(&self, index: u16) -> bool {
        Self::vinyl_bit(index).is_some_and(|(offset, bit)| {
            self.visual_owned.iter().any(|&(at, value)| at == offset && value & bit != 0)
        })
    }

    fn logo_bit(strip: usize, index: usize) -> Option<(u16, u8)> {
        let (base, count) = if strip < 2 { (8, 136) } else { (0x19, 96) };
        (strip < 14 && index < count).then(|| (base + index as u16 / 8, 1 << (index % 8)))
    }

    pub fn owns_logo(&self, strip: usize, index: usize) -> bool {
        Self::logo_bit(strip, index).is_some_and(|(offset, bit)| {
            self.visual_owned.iter().any(|&(at, byte)| at == offset && byte & bit != 0)
        })
    }

    pub fn remember_logo(&mut self, strip: usize, index: usize) {
        if let Some((offset, bit)) = Self::logo_bit(strip, index) {
            self.remember_visual(offset, bit);
        }
    }

    pub fn remember_visual(&mut self, offset: u16, bit: u8) {
        if let Some(entry) = self.visual_owned.iter_mut().find(|e| e.0 == offset) {
            entry.1 |= bit;
        } else {
            self.visual_owned.push((offset, bit));
        }
    }

    pub fn remember_vinyl(&mut self, index: u16) {
        if let Some((offset, bit)) = Self::vinyl_bit(index) {
            self.remember_visual(offset, bit);
        }
    }

    fn bit(cat: usize, item: usize, level: u8) -> u32 {
        BIT_BASE[cat] + 3 * item as u32 + level as u32
    }

    /// FUN_004AEF08(set 0x23).
    pub fn owns(&self, cat: usize, item: usize, level: u8) -> bool {
        self.perf_owned >> Self::bit(cat, item, level) & 1 != 0
    }

    /// FUN_004AEE60(set 0x23, bit, 0).
    fn own(&mut self, cat: usize, item: usize, level: u8) {
        self.perf_owned |= 1 << Self::bit(cat, item, level);
    }

    /// The record's bytes as the PS2 options hold them (customisation.md "The profile's car records"): +4 the money
    /// spent (little-endian), the performance set at +0x16F, bit b in byte b >> 3 at 1 << (b & 7) (FUN_004AEF08).
    /// Only the visual ranges from FUN_004AF158 can be restored from the sparse PC field.
    pub fn to_bytes(&self) -> [u8; RECORD_SIZE] {
        let mut b = [0u8; RECORD_SIZE];
        b[4..8].copy_from_slice(&self.spent.to_le_bytes());
        for &(offset, bits) in &self.visual_owned {
            if matches!(offset, 8..=0x16e | 0x175..=0x1b9) {
                b[usize::from(offset)] |= bits;
            }
        }
        for i in 0..PERF_BITS {
            if self.perf_owned >> i & 1 != 0 {
                b[PERF_SET + i / 8] |= 1 << (i % 8);
            }
        }
        b
    }

    /// The inverse of `to_bytes`, including visual-only records with no spend.
    pub fn from_bytes(b: &[u8; RECORD_SIZE]) -> Self {
        let spent = i32::from_le_bytes(b[4..8].try_into().unwrap());
        let perf_owned = (0..PERF_BITS).filter(|&i| b[PERF_SET + i / 8] >> (i % 8) & 1 != 0).fold(0u64, |m, i| m | 1 << i);
        let visual_owned = (8u16..0x16f).chain(0x175..0x1ba)
            .filter_map(|offset| {
                let bits = b[usize::from(offset)];
                (bits != 0).then_some((offset, bits))
            })
            .collect();
        CarRecord { spent, perf_owned, visual_owned }
    }
}

/// A car record's size (options +0x845C, 69 of them).
pub const RECORD_SIZE: usize = 0x1BC;
/// FUN_004AF158(0x23) / FUN_004AF0D8(0x23): the performance set's offset and bit count.
const PERF_SET: usize = 0x16F;
const PERF_BITS: usize = 45;

/// FUN_00327B28 in the performance menu (garage mode +0x780 = 3): the config's part-change bit. The other modes'
/// bits follow the menu in +0x46C (U-xx, X-15).
pub fn perf_change_bit(cat: usize, item: usize) -> u32 {
    match (cat, item) {
        (0, 0..=6) => 0x20_0000 << item,
        (1, 0) => 0x2000_0000,
        (1, 1) => 0x4000_0000,
        (2, 0) => 0x1000_0000,
        (2, 1) => 0x8000_0000,
        (3, _) => 0x4000,
        (4, _) => 0x2000,
        (5, 0) => 0x1_0000,
        (5, 1) => 0x2_0000,
        _ => 0,
    }
}

/// What the garage works on: the car's config, its profile record, the prices and the career's money (knowledge
/// base +0xAC0).
pub struct Shop<'a> {
    pub cfg: &'a mut Upgrades,
    pub rec: &'a mut CarRecord,
    pub prices: &'a Prices,
    pub money: &'a mut i32,
    /// The garage mode +0x780 is the performance menu (3): the purchase marks the part changed.
    pub perf_menu: bool,
    /// The last airbag pattern a level write asked for (options +0x55E).
    pub airbag_pattern: Option<u8>,
    /// DAT_006F2CBC: the profile changed.
    pub dirty: bool,
}

/// The upgrade levels the car's group has unlocked (FUN_0032E710's head): 3 / 2 / 1 by `PERF (group, level)`, 0 for
/// a car outside groups A–D; the unlock cheat (DAT_00619B22) gives 3.
pub fn max_level(unlocked: impl Fn(i32, i32) -> bool, group: i32, cheat: bool) -> u8 {
    let mut m = 0;
    if (0..4).contains(&group) {
        m = if unlocked(group, 3) {
            3
        } else if unlocked(group, 2) {
            2
        } else {
            unlocked(group, 1) as u8
        };
    }
    if cheat { 3 } else { m }
}

/// What Auto Upgrade did: the parts bought and what they cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoUpgrade {
    pub count: i32,
    pub cost: i32,
}

impl Shop<'_> {
    /// FUN_0032E2C0: the price of taking an item to `level` when the pack lists it, the car is below that level and
    /// the money covers it; 0 otherwise.
    pub fn price(&self, cat: usize, item: usize, level: u8) -> i32 {
        if self.prices.len(cat, item) < 1 {
            return 0;
        }
        if self.cfg.level(cat, item) < level {
            let p = self.prices.price(cat, item, level as usize);
            if p <= *self.money {
                return p;
            }
        }
        0
    }

    /// FUN_0032D920: the level set; a part not bought before for this car costs its price (a preview leaves the
    /// record alone), and a real purchase records it.
    pub fn buy(&mut self, cat: usize, item: usize, level: u8, price: i32, preview: bool) {
        if let Some(p) = self.cfg.set_level(cat, item, level) {
            self.airbag_pattern = Some(p);
        }
        let owned = self.rec.owns(cat, item, level);
        if !owned {
            *self.money -= price;
        }
        if !preview && !owned {
            if self.perf_menu {
                self.cfg.changed |= perf_change_bit(cat, item);
            }
            self.rec.own(cat, item, level);
            self.rec.spent += price;
            self.dirty = true;
        }
    }

    /// FUN_00327D08 in the performance menu: a single part the menu movie sold (it charged the money itself and
    /// handed it back through [`update_money`]) and then flagged with `gotoinstallation` or `ColorpickerPurchased`.
    /// The part is marked changed and its bit set at the car's current level, except that category 5 (air
    /// suspension, hydraulics) uses the item where the level goes: bit 0x28 + 4 · item, not FUN_0032D920's
    /// 0x28 + 3 · item + level. The other menus' records (visual parts, paint; sets 0 and 1) are C-03's.
    pub fn installed(&mut self, cat: usize, item: usize) {
        self.cfg.changed |= perf_change_bit(cat, item);
        let level = if cat == 5 { item as u8 } else { self.cfg.level(cat, item) };
        self.rec.own(cat, item, level);
    }

    /// FUN_0032E510: one purchase in a category, the first item that has one: tires may go straight to level 3,
    /// anything to level 2 when the car's group allows it, else level 1. Category 5 is the nitrous (power item 6).
    fn buy_one(&mut self, cat: usize, max: u8, count: &mut i32, preview: bool) -> bool {
        let items = match cat {
            0 => 6,
            1 | 2 => 2,
            3..=5 => 1,
            _ => 0,
        };
        let (cat, first) = if cat == 5 { (0, 6) } else { (cat, 0) };
        for item in first..first + items {
            for level in [3u8, 2, 1] {
                if level == 3 && !(cat == 4 && max == 3) || level == 2 && max < 2 {
                    continue;
                }
                let p = self.price(cat, item, level);
                if p != 0 {
                    *count += 1;
                    self.buy(cat, item, level, p, preview);
                    return true;
                }
            }
        }
        false
    }

    /// FUN_0032E710: buy what the money and the group's level allow, category by category (5, 0, 2, 4, 3, 1, one
    /// part each) until nothing more is bought. A preview restores the money and the config afterwards; a real run
    /// leaves the config changed (+4 = 0x81 after a preview).
    pub fn auto_upgrade(&mut self, max: u8, preview: bool) -> AutoUpgrade {
        let saved = self.cfg.clone();
        let money = *self.money;
        let mut count = 0;
        loop {
            let mut any = false;
            for cat in [5, 0, 2, 4, 3, 1] {
                any |= self.buy_one(cat, max, &mut count, preview);
            }
            if !any {
                break;
            }
        }
        let cost = money - *self.money;
        if preview {
            *self.money = money;
            *self.cfg = saved;
            self.cfg.flags = 0x81;
        }
        AutoUpgrade { count, cost }
    }
}

/// The shop movies' purchase hand-back (the garage update FUN_003375C0): the single-part, visual-part and paint
/// prices are charged by the `ds_` / `ms_` / `ps_` / `vs_vp_<car>` movies' own ActionScript, which lowers its
/// `Fortune` text and sets `updateMoney` to 1. The game then reads `Fortune` back with sscanf `"$%d"` (0 when the
/// variable is missing or does not parse), adds the drop to the current car's spent money (FUN_00337328: the old
/// money − the new) and takes the new money as the career's. The caller then clears the movie's `updatemoney`,
/// shows the new `Fortune` on the HUD movie and sets its `updatemoney` to 1.
pub fn update_money(fortune: Option<&str>, rec: &mut CarRecord, money: &mut i32) {
    let new = fortune.map_or(0, dollars);
    rec.spent = rec.spent.wrapping_add(money.wrapping_sub(new));
    *money = new;
}

/// Installed levels (+0x52..+0x60), part changes (+0xD8) and rating (+0xDC) belong
/// to one configuration. The profile's purchase record is shared across cars of that model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Performance {
    pub parts: [u8; 15],
    pub changed_bits: u32,
    pub rating: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DecalFinish {
    pub chrome: bool,
    pub index: u8,
    pub custom: Option<[u8; 3]>,
}

impl DecalFinish {
    pub fn apply(self, cfg: &mut Tune) {
        cfg.set_i32("UseChromeDecals", i32::from(self.chrome));
        let (key, prefix) = if self.chrome { ("ChromeDecalColorIdx", "ChromeDecalCustom") } else { ("DecalColorIdx", "NormalDecalCustom") };
        cfg.set_i32(key, self.index.into());
        if let Some(xya) = self.custom {
            for (suffix, value) in ["X", "Y", "A"].into_iter().zip(xya) {
                cfg.set_i32(&format!("{prefix}{suffix}"), value.into());
            }
        }
    }
}

/// The custom window lettering, carcfg +0x61..+0x72 and +0x92: a switch and eight letters (0..25 A to Z, 26..35 1 to 9
/// and 0, 36 blank) for the front and the rear window, and the font of both.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lettering {
    pub on: [u8; 2],
    pub letters: [[u8; 8]; 2],
    pub font: u8,
}

impl Lettering {
    const SIDES: [&str; 2] = ["Front", "Rear"];

    pub fn read(cfg: &Tune) -> Lettering {
        let get = |key: String| cfg.i32(&key, 0) as u8;
        Lettering {
            on: Self::SIDES.map(|w| get(format!("UseCustomLogos{w}"))),
            letters: Self::SIDES.map(|w| std::array::from_fn(|i| get(format!("Custom{w}Msg{}", i + 1)))),
            font: get("CustomWindowFontRear".into()),
        }
    }

    pub fn apply(&self, cfg: &mut Tune) {
        for ((w, on), letters) in Self::SIDES.into_iter().zip(self.on).zip(self.letters) {
            cfg.set_i32(&format!("UseCustomLogos{w}"), on.into());
            cfg.set_i32(&format!("CustomWindowFont{w}"), self.font.into());
            for (i, letter) in letters.into_iter().enumerate() {
                cfg.set_i32(&format!("Custom{w}Msg{}", i + 1), letter.into());
            }
        }
    }
}

/// `BlowerIdx` of the scoop kits: five kits (`mscp_<kit>_lv<n>`) at three sizes follow the stock entry 1. Returns the
/// same kit at the turbo level's size (FUN_0032D7F0 rewrites the name's last digit; other levels have no name, so the
/// setter leaves the kit alone).
pub fn scoop_level(blower: u8, turbo: u8) -> u8 {
    if blower < 2 || turbo > 2 { blower } else { 2 + (blower - 2) % SCOOPS + SCOOPS * turbo }
}
/// A third of the blower list, the modulus of FUN_00327D08 (all 14 cars with scoops list 17 entries).
pub const SCOOPS: u8 = 5;

/// Per-version PS2 fields that do not belong to a performance level or
/// a named bumper/paint selection. Keep the camber bit pattern on export.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fitment {
    pub camber_bits: [u32; 2],
    pub dimensions: [u8; 10],
    pub models: [u8; 4],
    pub accessories: [u8; 12],
}

impl Fitment {
    pub fn read(cfg: &[u8]) -> Self {
        Self {
            camber_bits: [8, 12].map(|at| u32::from_le_bytes(cfg[at..at + 4].try_into().unwrap())),
            dimensions: cfg[0x10..0x1a].try_into().unwrap(),
            models: cfg[0x1c..0x20].try_into().unwrap(),
            accessories: crate::garage::Fitment::ACCESSORIES.map(|(_, offset)| cfg[offset]),
        }
    }

    pub const ACCESSORIES: [(&'static str, usize); 12] = [
        ("BodyIdx", 0x23), ("CarbonFiberHood", 0x26), ("BlowerIdx", 0x27),
        ("WheelieBarIdx", 0x28), ("OneShotKitIdx", 0x29), ("BrushGuardIdx", 0x2a),
        ("FrontGrillIdx", 0x2b), ("RiderIdx", 0x2d), ("TaillightMaterialIdx", 0x2e),
        ("ExhaustRear", 0x2f), ("UseSideExhaust", 0x30), ("ExhaustSide", 0x31),
    ];

    fn apply(&self, cfg: &mut Tune) {
        for (axle, bits) in self.camber_bits.into_iter().enumerate() {
            let value = f32::from_bits(bits);
            if value.is_finite() { cfg.set_f32(&format!("Camber{axle}"), value); }
        }
        for (field, values) in ["TireOffset", "RideHeight", "TireWidth", "RimSize", "TireProfile"]
            .into_iter().zip(self.dimensions.chunks_exact(2))
        {
            for (axle, &byte) in values.iter().enumerate() {
                let value = if field == "TireProfile" && byte == 255 { -1 } else { i32::from(byte) };
                cfg.set_i32(&format!("{field}{axle}"), value);
            }
        }
        for (key, value) in ["RimMdlIdx", "TireMdlIdx", "BikeTireMdlIdx", "BrakeMdlIdx"]
            .into_iter().zip(self.models)
        {
            cfg.set_i32(key, value.into());
        }
        for ((key, _), value) in Self::ACCESSORIES.into_iter().zip(self.accessories) {
            cfg.set_i32(key, value.into());
        }
    }
}

/// Indices in the exported vehicle tables, not positions in the shop carousel.
/// Selection belongs to a version. Ownership is mirrored to every version of the model.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Body {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fitment: Option<Fitment>,
    pub selected: [Option<u8>; 4],
    pub owned: [u32; 4],
    // Keep the original four-element arrays readable in existing saves.
    #[serde(default)]
    pub style: [Option<u8>; 2],
    #[serde(default)]
    pub style_owned: [u32; 2],
    #[serde(default)]
    pub paint: Option<[u8; 2]>,
    /// PaintType through NumGradients for a custom paint job (preset -1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_paint: Option<[u8; 23]>,
    /// Each vinyl channel stores the signed palette byte, X, Y and alpha.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vinyl_colors: Option<[[u8; 4]; 2]>,
    #[serde(default)]
    pub plate: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate_letters: Option<[u8; 7]>,
    /// Window, side and badge strips in FUN_002C966C order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logos: Option<[i16; 14]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lettering: Option<Lettering>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_tint: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_tint: Option<[u8; 3]>,
    /// Active decal finish, preserving the other list index when inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decal_finish: Option<DecalFinish>,
    #[serde(default)]
    pub vinyl: Option<u16>,
    /// Named decal.pck colour indices in COMPONENT_KEYS order.
    #[serde(default)]
    pub colors: [Option<u8>; 6],
    /// Wheel coordinates and intensity for index 255, in COMPONENT_KEYS order.
    #[serde(default)]
    pub custom_colors: [Option<[u8; 3]>; 6],
    /// The trim's and the exhaust's chrome colour, in CHROME_KEYS order.
    #[serde(default, skip_serializing_if = "unset")]
    pub chrome: [Option<u8>; 2],
    #[serde(default, skip_serializing_if = "unset")]
    pub custom_chrome: [Option<[u8; 3]>; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neon_flash_rate: Option<u8>,
    /// The in-race tuner's bytes +0xD3..+0xD5 (rear grip, front grip, aero damping; `CarSim::set_grip`), 100 each
    /// when not tuned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grip: Option<[i8; 3]>,
}

fn unset<T>(values: &[Option<T>; 2]) -> bool {
    values.iter().all(Option::is_none)
}

impl Body {
    pub fn apply_parts(&self, cfg: &mut Tune) {
        if let Some(fitment) = self.fitment { fitment.apply(cfg); }
        for (key, value) in Self::KEYS.into_iter().zip(self.selected.into_iter().chain(self.style)) {
            if let Some(index) = value.filter(|i| *i < 24) { cfg.set_i32(key, index.into()); }
        }
    }

    pub fn apply_custom_paint(&self, cfg: &mut Tune) {
        let Some(bytes) = self.custom_paint.filter(|_| self.paint.is_none()) else { return };
        cfg.set_i32("PaintType", bytes[0].into());
        cfg.set_i32("PaintPreset", 255);
        for i in 0..5 {
            for (channel, offset) in [("X", 0), ("Y", 1), ("A", 2)] {
                cfg.set_i32(&format!("PaintColor{channel}{i}"), bytes[2 + 3 * i + offset].into());
            }
            cfg.set_i32(&format!("ColorShift{i}"), bytes[17 + i].into());
        }
        cfg.set_i32("NumGradients", bytes[22].into());
    }

    pub fn vinyl_choice(&self, cli: Option<usize>) -> Option<mc3_assets::vinyl::CarVinyl> {
        let index = cli.or(self.vinyl.map(usize::from))?;
        let colors = self.vinyl_colors.filter(|_| cli.is_none());
        let [a, b] = colors.unwrap_or_default().map(|[i, x, y, alpha]| (i as i8, x, y, alpha));
        Some(mc3_assets::vinyl::CarVinyl { index, use_default_colors: colors.is_none(), a, b })
    }

    pub const CHROME_KEYS: [&'static str; 2] = ["ChromeColor", "ExhaustChromeColor"];
    pub const COMPONENT_KEYS: [&'static str; 6] = ["RimChromecolor", "RimInsertColor", "CaliperColor", "NeonIdx", "NitrousColor", "HudColor"];
    pub const KEYS: [&'static str; 6] = ["FrontBumperIdx", "RearBumperIdx", "SideSkirtIdx", "SpoilerIdx", "HoodIdx", "TaillightGeomIdx"];

    pub fn choose(&mut self, kind: usize, mesh: u8) {
        if kind < 4 { self.selected[kind] = Some(mesh) } else { self.style[kind - 4] = Some(mesh) }
    }

    pub fn owned_mask(&self, kind: usize) -> u32 {
        if kind < 4 { self.owned[kind] } else { self.style_owned[kind - 4] }
    }

    pub fn remember(&mut self, kind: usize, mask: u32) {
        if kind < 4 { self.owned[kind] |= mask } else { self.style_owned[kind - 4] |= mask }
    }

    pub fn value(&self, key: &str, cfg: Option<&Tune>) -> i32 {
        Self::KEYS.iter().position(|k| *k == key).and_then(|i| if i < 4 { self.selected[i] } else { self.style[i - 4] }).filter(|v| *v < 24)
            .or_else(|| {
                let i = Fitment::ACCESSORIES.iter().position(|(k, _)| *k == key)?;
                Some(self.fitment?.accessories[i])
            })
            .map_or_else(|| cfg.map_or(0, |c| c.f32(key, 0.0) as i32), i32::from)
    }

    pub fn empty(&self) -> bool {
        *self == Self::default()
    }
}

/// One garage slot: a car configuration (0x104 bytes) known by its vehicle (`TypeName`, config +0xDF, which also
/// picks the profile's car record: FUN_004AF820 → FUN_004B2A90) and its profile name (`ProfileName1..13`, +0xF5,
/// at most 12 characters: FUN_004AF750 copies 13 bytes and zeroes +0x101). An emptied slot is named `blank`.
/// Every slot's config has +0xDE = 1 (the garage copy flag: its only writers are the purchases FUN_00333D28 /
/// FUN_00334E80 and the reward FUN_0032EE98, which set it, the carcfg reset FUN_004ADC38 which clears it and the
/// copy FUN_004ADD90 which keeps it), so no per-slot field holds it: a car taken from a slot has it
/// (main.rs `Args::garage_slot`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub body: Body,
    pub car: String,
    pub name: String,
    /// The `.carcfg` the slot's configuration record was loaded from (a reward's `<name>.carcfg`, FUN_004AFE60), when
    /// not the car's stock one.
    pub config: Option<String>,
    /// None keeps the levels supplied by the stock or reward config.
    pub performance: Option<Performance>,
}

/// FUN_004AF750: the profile name as stored, cut to 12 characters.
pub fn profile_name(name: &str) -> String {
    name.chars().take(12).collect()
}

/// The garage's car slots (options +0x568: 30 configuration records; the count DAT_006E08FC, the current slot
/// DAT_006E08FD). Several slots may hold the same car: they are its saved configurations ("profiles").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Garage {
    pub slots: Vec<Slot>,
    pub current: u8,
}

/// FUN_0032EE98's limit: a 31st car is refused.
pub const GARAGE_SLOTS: usize = 30;

impl Garage {
    /// FUN_0032EE98(config, value, name) through FUN_0032EDE8(carcfg name, value, name): a car **reward** (the
    /// post-race reward handler FUN_003DD9B8 gives every reward of type 1 its `<name>.carcfg` loaded onto a default
    /// config, FUN_004AFE60; a missing file hangs the game). A car already in the garage, or a full garage, pays the
    /// reward's value as money and gives false. Otherwise the config goes to the next slot (+0xDE = 1; with a name
    /// string, its profile name), the car record's spent money becomes the value (not added to) and the profile is
    /// marked changed (DAT_006F2CBC). The handler then posts the event `k$CE` with the value.
    pub fn add(&mut self, car: &str, name: Option<&str>, value: i32, rec: &mut CarRecord, money: &mut i32) -> bool {
        if self.slots.iter().any(|c| c.car == car) || self.slots.len() >= GARAGE_SLOTS {
            *money = money.wrapping_add(value);
            return false;
        }
        self.slots.push(Slot { car: car.to_string(), name: name.map(profile_name).unwrap_or_default(), config: None, body: Body::default(), performance: None });
        rec.spent = value;
        true
    }

    /// The garage's `readytoduplicate` action (FUN_00333D28, garage mode 5, the showroom's purchase once the movie
    /// charged the shown car's price through [`update_money`], which lands on that car's spent money): the shown
    /// config is first saved back into its slot (garage +0x731, FUN_004ADD90), then copied to a new last slot (+0xDE =
    /// 1) named from the movie's `selected1..12` letters (FUN_00334D00), whose performance rating +0xDC is set
    /// ([`rating`], FUN_0032F578); the count grows and the new slot becomes the current one (DAT_006E08FD and
    /// +0x731). The garage asks for it only below 31 cars (`choice1` 3, FUN_003375C0).
    pub fn duplicate(&mut self, shown: &Slot, name: &str) -> usize {
        let cur = self.current as usize;
        if let Some(s) = self.slots.get_mut(cur) {
            *s = shown.clone();
        }
        self.slots.push(Slot { name: profile_name(name), ..shown.clone() });
        let n = self.slots.len() - 1;
        self.current = n as u8;
        n
    }

    /// `readytorename` (FUN_00333D28): the movie's letters become the profile name of the listed slot (`Names`
    /// index +0x490 − 1) and of the shown car.
    pub fn rename(&mut self, slot: usize, name: &str) {
        if let Some(s) = self.slots.get_mut(slot) {
            s.name = profile_name(name);
        }
    }

    /// FUN_004BB6A0(options, i): slot i is removed, the later ones moving down (each copy marks options +0x12924),
    /// the freed last record is named `blank`, the count drops and the current slot becomes 0. `DeleteProfile`
    /// (FUN_00333D28) removes the listed slot this way and shows slot 0.
    pub fn remove(&mut self, i: usize) {
        if i < self.slots.len() {
            self.slots.remove(i);
        }
        self.current = 0;
    }

    /// The garage's `readytosell` action (FUN_00333D28, garage mode 5): the car's record is cleared (FUN_004AEF78
    /// clears +8..+0x1BA, so every part bit), the money gains 80 % of its spent money (`(int)((float)spent · 0.8f)`,
    /// truncated), spent becomes 0, every slot holding that car is removed from the last down (FUN_004BB6A0) and the
    /// current slot becomes 0. Gives the new money.
    pub fn sell(&mut self, car: &str, rec: &mut CarRecord, money: &mut i32) -> i32 {
        let spent = rec.spent;
        *rec = CarRecord::default();
        *money = money.wrapping_add((spent as f32 * 0.8f32) as i32);
        for i in (0..self.slots.len()).rev() {
            if self.slots[i].car == car {
                self.remove(i);
            }
        }
        self.current = 0;
        *money
    }
}

/// FUN_0032F578: the config's performance rating +0xDC (FUN_004ADD60) from its `vehMods` stats
/// (carsim::upgrade::stats) and levels: (6 · `EngineHP` + `AngDamp` + `ShiftTime` + 33 · tire level + 50 · gear-kit
/// level + `BrakeCoef`) / 11, truncated, stored as a byte. Set when a car is duplicated, by the performance menu
/// (FUN_00330A70) and by FUN_00334E80; read by the config copy and by the arcade difficulty key FUN_004C3330
/// (`difficulty::arcade_key`), which the port feeds −1 until the slots keep their configuration records (C-05).
pub fn rating(mods: &crate::carsim::upgrade::Mods, state: &[u8; 15]) -> i8 {
    use crate::carsim::upgrade::stats;
    let p = stats(&mods.power, &state[0..7], 9);
    let t = stats(&mods.trans, &state[7..9], 4);
    let c = stats(&mods.chassis, &state[9..11], 10);
    let b = stats(&mods.brakes, &state[11..12], 2);
    ((p[0] * 6 + c[9] + t[0] + state[12] as i32 * 33 + state[8] as i32 * 50 + b[0]) / 11) as i8
}

/// The `BrakeMdlIdx` a brake level shows (FUN_0032E710 / FUN_00330A70 / FUN_00331EC8 for cars, model +0x3814 ≠ 2: slot
/// 9 by name): `brake_drilled`, `brake_slotdrill`, else `brake_plain`, by their places in `customwheels.txt`.
pub fn brake_model(level: u8) -> u8 {
    match level {
        1 => 2,
        2 => 3,
        _ => 0,
    }
}

/// `tune/garage/garage.garageshared` (`garageShared`, the front end's +0x8C8, made by FUN_00324010 in the front
/// end's constructor FUN_00324DC8 and registered by FUN_00338C48; customisation.md "Garage").
#[derive(Clone, Debug, PartialEq)]
pub struct Shared {
    /// Per city (DAT_00619D4C's order: sd, atlanta, detroit, tokyo) `CarSpot<city>` (+0x0C + 12 · city) and
    /// `CarAngle<city>` (+0x3C + 4 · city).
    pub car_spot: [glam::Vec3; 4],
    pub car_angle: [f32; 4],
    /// `OverviewSpot` (+0x4C) and `OverviewLookatSpot` (+0x58).
    pub overview: glam::Vec3,
    pub overview_lookat: glam::Vec3,
    /// `AmbientColor` (+0x8C), `LightIntensity` (+0x90), `LightColor` (+0x94).
    pub ambient: f32,
    pub light_intensity: f32,
    pub light_color: f32,
    /// `CameraTransitionTime` (+0x64) and `CameraFOV` (+0x68, 40 from FUN_00324010).
    pub transition_time: f32,
    pub fov: f32,
}

/// The cities' names as FUN_00338C48 builds the keys (`CarSpot%s` / `CarAngle%s` with the city record's name).
pub const SHARED_CITIES: [&str; 4] = ["sd", "atlanta", "detroit", "tokyo"];

impl Default for Shared {
    /// FUN_00324010: the FOV +0x68 (and +0x70) 40; the front-end constructor FUN_00324DC8 then sets every car spot
    /// to (0.883911, 0.099964, 9.152587), every angle to −0.969253 and the transition time to 0.6. The overview and
    /// the lights are not set (taken as 0 here; the shipped file sets every key).
    fn default() -> Shared {
        Shared {
            car_spot: [glam::Vec3::new(0.883_911, 0.099_964, 9.152_587); 4],
            car_angle: [-0.969_253; 4],
            overview: glam::Vec3::ZERO,
            overview_lookat: glam::Vec3::ZERO,
            ambient: 0.0,
            light_intensity: 0.0,
            light_color: 0.0,
            transition_time: 0.6,
            fov: 40.0,
        }
    }
}

impl Shared {
    pub fn from_tune(t: &Tune) -> Shared {
        let d = Shared::default();
        Shared {
            car_spot: std::array::from_fn(|i| t.vec3(&format!("CarSpot{}", SHARED_CITIES[i]), d.car_spot[i])),
            car_angle: std::array::from_fn(|i| t.f32(&format!("CarAngle{}", SHARED_CITIES[i]), d.car_angle[i])),
            overview: t.vec3("OverviewSpot", d.overview),
            overview_lookat: t.vec3("OverviewLookatSpot", d.overview_lookat),
            ambient: t.f32("AmbientColor", d.ambient),
            light_intensity: t.f32("LightIntensity", d.light_intensity),
            light_color: t.f32("LightColor", d.light_color),
            transition_time: t.f32("CameraTransitionTime", d.transition_time),
            fov: t.f32("CameraFOV", d.fov),
        }
    }

    /// FUN_00325B38: the turn (about y, FUN_00244F20) from the first city's car angle to the session city's
    /// (DAT_00619B10 +0).
    pub fn turn(&self, city: usize) -> f32 {
        self.car_angle.get(city).copied().unwrap_or(self.car_angle[0]) - self.car_angle[0]
    }

    /// A view's point (camera or look-at, given in the first city's frame) in the city: turned by `turn`
    /// (FUN_00244F20: x' = z sin a + x cos a, z' = z cos a − x sin a) and added to the car spot.
    pub fn place(&self, city: usize, p: glam::Vec3) -> glam::Vec3 {
        let (s, c) = self.turn(city).sin_cos();
        self.car_spot[city] + glam::Vec3::new(p.z * s + p.x * c, p.y, p.z * c - p.x * s)
    }

    /// View 10, the overview (FUN_00326588): the camera and the point it looks at.
    pub fn overview_view(&self, city: usize) -> (glam::Vec3, glam::Vec3) {
        (self.place(city, self.overview), self.place(city, self.overview_lookat))
    }
}

/// The garage camera's 22 views (the table at 0x6179D0); view 10, `Car Overview`, is the `garageShared` overview.
pub const VIEW_NAMES: [&str; 22] = [
    "Front Bumper", "Side Panel", "Rear Bumper", "Spoiler", "Hood", "Tires", "Front Window", "Rear Window", "Door Decals", "Vinyl",
    "Car Overview", "License Plate", "Rear Panel", "Front Wheels", "All Wheels", "Exhaust", "Wheelie Bar", "Middle Panel", "Tail Lights",
    "Side Exhaust", "Side Badges", "Rear Badges",
];

/// The overview's index in `VIEW_NAMES`.
pub const OVERVIEW: usize = 10;

/// Visible fraction of a garage frame (PCSX2 Buy Vehicles, 640 × 360 in 640 × 480).
pub fn picture_height(aspect: f32) -> f32 {
    (aspect * 9.0 / 16.0).min(1.0)
}

/// A car's `tune/garage/<vp>.mcgarage` (`mcGarage`, the front end's +0x4D8; FUN_00338B48): per view the camera point
/// (`<View> Camera`, +0x0C + 12 · v) and the look-at point (`Look <View>`, +0x114 + 12 · v), the registry dropping the
/// spaces; view 10 is not read. The points are in the first city's frame (`Shared::place`).
#[derive(Clone, Debug, PartialEq)]
pub struct Views {
    pub camera: [glam::Vec3; 22],
    pub look: [glam::Vec3; 22],
}

impl Views {
    /// FUN_00324DC8: every view the 350Z's `Vinyl` pair, then view 10 the shared overview (+0x55C / +0x664).
    pub fn new(shared: &Shared) -> Views {
        let mut v = Views { camera: [glam::Vec3::new(-0.025_634, 3.032_985, -5.257_568); 22], look: [glam::Vec3::new(-0.199_462, 1.208_96, -0.375_61); 22] };
        v.camera[OVERVIEW] = shared.overview;
        v.look[OVERVIEW] = shared.overview_lookat;
        v
    }

    pub fn from_tune(t: &Tune, shared: &Shared) -> Views {
        let mut v = Views::new(shared);
        for (i, name) in VIEW_NAMES.iter().enumerate().filter(|&(i, _)| i != OVERVIEW) {
            let key = name.replace(' ', "");
            v.camera[i] = t.vec3(&format!("{key}Camera"), v.camera[i]);
            v.look[i] = t.vec3(&format!("Look{key}"), v.look[i]);
        }
        v
    }
}

/// The garage camera (the car's camera object, front end +0xC): an orbit about a target (+0x79C) at a distance
/// (+0xA4) with a heading (+0xA8) and an elevation (−+0xAC), and the FOV (+0x88). The game keeps the angles as the
/// eulers of the look-at matrix (FUN_0023FB18); here they are the direction from the target to the eye (heading
/// atan2(x, z), elevation asin(y)), which the moves interpolate the same way.
#[derive(Clone, Debug, PartialEq)]
pub struct GarageCamera {
    pub target: glam::Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    /// The view moved to last (+0x4D4).
    pub view: usize,
    moving: Option<Move>,
    /// The zoom's FOV (+0x938): the garage's at each move, then L1 / R1.
    pub fov_target: f32,
    /// The garage's FOV (+0x930, `CameraFOV`).
    pub garage_fov: f32,
    /// The last move's heading (+0x7B4), which the stick keeps within 1.1 rad of outside the overview.
    pub base_yaw: f32,
    /// +0xA08: the move keeps the angles (only the target and distance move).
    pub keep_angles: bool,
    /// +0xA09: the idle tour is on.
    pub tour: bool,
    /// DAT_006179C8: the idle time, then the tour's time at a view.
    pub idle: f32,
    /// DAT_006179CC: the tour's next view (an index into `TOUR`).
    pub tour_step: usize,
}

/// The idle tour's views (0x651568): Front Bumper, Rear Bumper, Hood, Spoiler, All Wheels, Car Overview.
pub const TOUR: [usize; 6] = [0, 2, 4, 3, 13, 10];

/// The pad as FUN_00336690 reads it (player 0's record, DAT_006BB540 + P · 0x1C0): the right stick's bytes
/// (+4 / +5, 0..255, 0 left / up), the L1 and R1 pressure bytes (+0x10 / +0x11) and the button word (+0x3C, the
/// `PadState` layout: 0x200 L3, 0x400 R3, 0x800 Start).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GaragePad {
    pub rx: u8,
    pub ry: u8,
    pub l1: u8,
    pub r1: u8,
    pub buttons: u32,
}

/// What the car gives FUN_00336690: its body's height (+0x18 → +0x38), whether it is a bike (FUN_002C31D8) and
/// whether its hydraulics are on (+4 → +0x18C → +0x10).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GarageCar {
    pub y: f32,
    pub bike: bool,
    pub hydraulics_on: bool,
}

/// FUN_0058EF38: the dead zone `dz` taken off and the rest scaled back to 0..1.
pub(crate) fn dead_zone(v: f32, dz: f32) -> f32 {
    if dz < v {
        (v - dz) / (1.0 - dz)
    } else if -dz <= v {
        0.0
    } else {
        (v + dz) / (1.0 - dz)
    }
}

fn stick(b: u8) -> f32 {
    dead_zone(((b as f32 - 127.5) * 0.007_843_138).clamp(-1.0, 1.0), 0.35)
}

#[derive(Clone, Debug, PartialEq)]
struct Move {
    start: f32,
    end: f32,
    from: (glam::Vec3, f32, f32, f32, f32),
    to: (glam::Vec3, f32, f32, f32, f32),
}

/// The shown car leaving for the next one (the garage's vehicle state +0x734 with its end time +0x738): FUN_00332090
/// starts it and FUN_003375C0 runs it. `Burnout` is state 2, `Leaving` state 3, `Done` states 4 and 5 (the swap).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriveOut {
    Burnout(f32),
    Leaving(f32),
    Done,
}

impl DriveOut {
    /// The camera move FUN_00332090 starts (+0x92C = 0.6 s), which also ends the burn-out.
    pub const MOVE: f32 = 0.6;

    pub fn start(clock: f32) -> DriveOut {
        DriveOut::Burnout(clock + Self::MOVE)
    }

    /// One frame at `clock` (DAT_0070E524); true when the nitro goes off (state 2's end, then 0.65 s more).
    pub fn step(&mut self, clock: f32) -> bool {
        match *self {
            DriveOut::Burnout(end) if end <= clock => {
                *self = DriveOut::Leaving(clock + 0.65);
                return true;
            }
            DriveOut::Leaving(end) if end <= clock => *self = DriveOut::Done,
            _ => {}
        }
        false
    }

    /// The car simulation's throttle +0x70 and handbrake +0x78.
    pub fn inputs(&self) -> (f32, bool) {
        match self {
            DriveOut::Burnout(_) => (1.0, true),
            DriveOut::Leaving(_) => (1.0, false),
            DriveOut::Done => (0.0, false),
        }
    }
}

fn orbit(eye: glam::Vec3, target: glam::Vec3) -> (f32, f32, f32) {
    let d = eye - target;
    let len = d.length();
    let n = if len > 0.0 { d / len } else { glam::Vec3::Z };
    (len, n.x.atan2(n.z), n.y.clamp(-1.0, 1.0).asin())
}

impl GarageCamera {
    /// FUN_00326588: the camera at the overview's point looking at its target (FUN_00332A50 takes the orbit from
    /// them), with the garage's FOV; no move.
    pub fn new(shared: &Shared, views: &Views, city: usize) -> GarageCamera {
        let eye = shared.place(city, views.camera[OVERVIEW]);
        let target = shared.place(city, views.look[OVERVIEW]);
        let (distance, yaw, pitch) = orbit(eye, target);
        GarageCamera { target, distance, yaw, pitch, fov: shared.fov, view: OVERVIEW, moving: None, fov_target: shared.fov, garage_fov: shared.fov, base_yaw: yaw, keep_angles: false, tour: false, idle: 0.0, tour_step: 0 }
    }

    /// FUN_00326228(time, view, …): a move from the current orbit and FOV to the view's (its target, its points'
    /// distance, its angles with the heading taken within π of the current one by FUN_00325FF0, the garage's FOV
    /// +0x930) over `time` seconds from `clock` (DAT_0070E524).
    /// Without `force` a move to the current view does nothing (the last argument).
    pub fn move_to(&mut self, shared: &Shared, views: &Views, city: usize, view: usize, time: f32, clock: f32, force: bool) {
        if self.view == view && !force {
            return;
        }
        let eye = shared.place(city, views.camera[view]);
        let target = shared.place(city, views.look[view]);
        let (distance, mut yaw, pitch) = orbit(eye, target);
        if std::f32::consts::PI < (self.yaw - yaw).abs() {
            yaw += if yaw > 0.0 { -std::f32::consts::TAU } else { std::f32::consts::TAU };
        }
        self.view = view;
        self.base_yaw = yaw;
        self.fov_target = self.garage_fov;
        self.moving = Some(Move { start: clock, end: clock + time, from: (self.target, self.distance, self.yaw, self.pitch, self.fov), to: (target, distance, yaw, pitch, shared.fov) });
    }

    /// FUN_00326430, each frame of the drive-out's state 3: the camera stays where it is and its target closes 15 %
    /// on the point 1 m over the car (FUN_00332A50 takes the orbit from them).
    pub fn follow(&mut self, car: glam::Vec3) {
        let eye = self.eye();
        self.target += (car + glam::Vec3::Y - self.target) * 0.15;
        (self.distance, self.yaw, self.pitch) = orbit(eye, self.target);
    }

    pub fn moving(&self) -> bool {
        self.moving.is_some()
    }

    /// FUN_00332B58 at `clock`: t over the move, eased (1 − cos πt) / 2; the target, FOV and angles are lerped by
    /// it, and the distance too unless the heading turns by more than π/2, when it first goes to 5.5 m (eased over
    /// the first half) and then to the view's (over the second). Past the end the move is over.
    pub fn update(&mut self, clock: f32) {
        let Some(m) = &self.moving else { return };
        let span = m.end - m.start;
        let t = if span > 0.0 { (clock - m.start) / span } else { f32::INFINITY };
        let ease = |t: f32| (1.0 - if t <= 0.0 { 1.0 } else if t < 1.0 { (t * std::f32::consts::PI).cos() } else { -1.0 }) * 0.5;
        let (from, to) = (m.from, m.to);
        if 1.0 < t {
            (self.target, self.distance) = (to.0, to.1);
            if !self.keep_angles {
                (self.yaw, self.pitch) = (to.2, to.3);
            }
            self.fov = self.fov_target;
            self.moving = None;
            self.keep_angles = false;
            return;
        }
        let e = ease(t);
        // +0x934 → +0x938: the zoom can change during the move.
        self.fov = from.4 + (self.fov_target - from.4) * e;
        self.target = from.0 + (to.0 - from.0) * e;
        self.distance = if self.keep_angles || (from.2 - to.2).abs() <= std::f32::consts::FRAC_PI_2 {
            from.1 + (to.1 - from.1) * e
        } else if t < 0.5 {
            from.1 + (5.5 - from.1) * ease(t + t)
        } else {
            5.5 + (to.1 - 5.5) * ease((t - 0.5) * 2.0)
        };
        if !self.keep_angles {
            self.yaw = from.2 + (to.2 - from.2) * e;
            self.pitch = from.3 + (to.3 - from.3) * e;
        }
    }

    /// FUN_00336690, the garage's camera control each frame (FUN_00337180, before the move's step FUN_00332B58),
    /// with no garage screen up (the menu stack +0x448 empty, so FUN_0032D4B8 picks no view, and +0x780 = 5, the
    /// front-end constructor's): the right stick turns the camera (3.5 rad/s, within 1.1 rad of the view's heading
    /// outside the overview, wrapped there) and raises it (2.5 rad/s, at most 0.44, not below the car's height
    /// + 0.12 at the view's look-at height, and −0.05 once under −0.03); L1 / R1 zoom 3° a frame between 25° (15° on a
    /// bike) and 65°, the camera's FOV 5 % of the way back to the garage's; L3 goes back to the overview in 0.3 s.
    /// After 15 s without input (and the hydraulics off) the idle tour starts: the overview in 3 s, then every
    /// 1.9 s of frames (the idle time counts twice) the next of `TOUR` in 3 s, until any input brings the overview
    /// back in 0.3 s with the angles kept. `dt` is the frame time (DAT_00618E20), `clock` the game clock.
    #[allow(clippy::too_many_arguments)]
    pub fn control(&mut self, shared: &Shared, views: &Views, city: usize, pad: GaragePad, car: GarageCar, dt: f32, clock: f32) {
        let mut x = stick(pad.rx);
        let mut y = -stick(pad.ry);
        // −(L1 − R1); 0 while the movie's `boxisonscreen` is set (no garage screens).
        let mut z = -(pad.l1 as f32 / 255.0 - pad.r1 as f32 / 255.0);
        let input = |x: f32, y: f32, z: f32| pad.buttons != 0 || x != 0.0 || y != 0.0 || z != 0.0;
        let moving = self.moving.is_some();
        let mut common = true;
        if !moving {
            if self.tour {
                common = false;
                if input(x, y, z) {
                    self.move_to(shared, views, city, OVERVIEW, 0.3, clock, true);
                    self.tour = false;
                    self.keep_angles = true;
                }
                self.idle += dt;
                if 0.0 <= self.idle {
                    self.idle += dt;
                    (x, y, z) = (0.0, 0.0, 0.0);
                    if 3.8 < self.idle {
                        self.move_to(shared, views, city, TOUR[self.tour_step], 3.0, clock, true);
                        self.idle = 0.1;
                        self.tour_step = (self.tour_step + 1) % TOUR.len();
                    }
                } else {
                    (x, y, z) = (0.1, 0.0, 0.0);
                }
            }
        } else if self.tour {
            if !input(x, y, z) {
                return;
            }
            // FUN_0032D4B8(…, 1) picks nothing with the tour on; +0x780 is 5.
            self.move_to(shared, views, city, OVERVIEW, 0.3, clock, true);
            self.tour = false;
            self.keep_angles = true;
            return;
        }
        if common {
            if input(x, y, z) {
                self.idle = 0.0;
            }
            self.idle += dt;
            if 15.0 < self.idle && !car.hydraulics_on {
                self.keep_angles = false;
                self.tour = true;
                self.move_to(shared, views, city, OVERVIEW, 3.0, clock, true);
                self.idle = 0.1;
            }
        }
        if pad.buttons & 0x200 != 0 && self.view != OVERVIEW {
            // At the overview FUN_0032D4B8 would move to it again, which does nothing.
            self.move_to(shared, views, city, OVERVIEW, 0.3, clock, true);
        }
        let min = if car.bike { 15.0 } else { 25.0 };
        self.fov_target = (self.fov_target - z * 3.0).min(65.0).max(min);
        self.fov = self.fov_target + (self.garage_fov - self.fov_target) * 0.05;
        self.yaw += x * dt * 3.5;
        use std::f32::consts::{PI, TAU};
        if self.view == OVERVIEW {
            if self.yaw < -PI {
                self.yaw = PI - ((-PI - self.yaw) - ((-PI - self.yaw) / TAU).trunc() * TAU);
            } else if PI < self.yaw {
                self.yaw = ((self.yaw - PI) - ((self.yaw - PI) / TAU).trunc() * TAU) - PI;
            }
        } else {
            if PI < self.base_yaw {
                self.base_yaw -= TAU;
            } else if self.base_yaw < -PI {
                self.base_yaw += TAU;
            }
            // The shortest move from overview to the rear can end below -pi.
            // Clamp the angular difference on the same turn as the wrapped base.
            let delta = (self.yaw - self.base_yaw + PI).rem_euclid(TAU) - PI;
            self.yaw = self.base_yaw + delta.clamp(-1.1, 1.1);
        }
        let before = self.pitch;
        self.pitch += y * dt * 2.5;
        if 0.44 < self.pitch {
            self.pitch = 0.44;
        }
        let low = if self.view == 7 || self.view == 6 || self.moving.is_some() { 0.0 } else { -0.314_159_27 };
        self.pitch = self.pitch.min(0.942_477_9).max(low);
        // The view's look-at height as the tune gives it (+0x5F0 + 12 · view, not placed).
        if views.look[self.view].y + self.pitch.sin() * self.distance <= car.y + 0.12 {
            self.pitch = before;
        }
        if self.pitch < -0.03 {
            self.pitch = -0.05;
        }
    }

    pub fn eye(&self) -> glam::Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + glam::Vec3::new(sy * cp, sp, cy * cp) * self.distance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drive_out_burns_then_leaves() {
        let mut d = DriveOut::start(10.0);
        assert!(!d.step(10.5));
        assert_eq!(d.inputs(), (1.0, true));
        assert!(d.step(10.6));
        assert_eq!(d.inputs(), (1.0, false));
        assert!(!d.step(11.2));
        assert!(matches!(d, DriveOut::Leaving(_)));
        assert!(!d.step(11.3));
        assert_eq!(d, DriveOut::Done);
    }

    #[test]
    fn garage_camera_control_like_fun_00336690() {
        let shared = Shared::from_tune(&Tune::parse("garageShared {
  OverviewSpot -4.4 1.5 4.0
  OverviewLookatSpot 0 1.1 0.1
  CarSpotsd 10 0 20
  CarAnglesd 3.1
}
"));
        let views = Views::from_tune(&Tune::parse("mcGarage {
  LookRearBumper 0.1 0.66 -1.9
  RearBumperCamera 0.24 0.99 -5.37
}
"), &shared);
        let car = GarageCar { y: 0.3, bike: false, hydraulics_on: false };
        let still = GaragePad { rx: 128, ry: 128, ..GaragePad::default() };
        let dt = 1.0 / 60.0;
        let mut cam = GarageCamera::new(&shared, &views, 0);
        // The dead zone: a stick byte of 128 is no input.
        assert_eq!(stick(128), 0.0);
        assert!((stick(255) - 1.0).abs() < 1e-3);
        // R1 held zooms in 3° a frame down to 25°.
        let mut clock = 0.0;
        for _ in 0..30 {
            clock += dt;
            cam.control(&shared, &views, 0, GaragePad { r1: 255, buttons: 8, ..still }, car, dt, clock);
        }
        assert_eq!(cam.fov_target, 25.0);
        assert!((cam.fov - (25.0 + (shared.fov - 25.0) * 0.05)).abs() < 1e-4);
        // Stick right turns the overview at 3.5 rad/s.
        let yaw = cam.yaw;
        cam.control(&shared, &views, 0, GaragePad { rx: 255, ..still }, car, dt, clock);
        assert!((cam.yaw - yaw - 3.5 * dt).abs() < 1e-3);
        // Outside the overview the heading stays within 1.1 rad of the view's.
        cam.move_to(&shared, &views, 0, 2, 0.0, clock, false);
        cam.update(clock + 1.0);
        for _ in 0..120 {
            cam.control(&shared, &views, 0, GaragePad { rx: 255, ..still }, car, dt, clock);
        }
        assert!((cam.yaw - (cam.base_yaw + 1.1)).abs() < 1e-4);
        // L3 goes back to the overview in 0.3 s.
        cam.control(&shared, &views, 0, GaragePad { buttons: 0x200, ..still }, car, dt, clock);
        assert_eq!(cam.view, OVERVIEW);
        clock += 1.0;
        cam.update(clock);
        // 15 s without input start the tour: the overview in 3 s, then the tour's views.
        let mut views_seen = vec![];
        for _ in 0..(60 * 40) {
            clock += dt;
            cam.control(&shared, &views, 0, still, car, dt, clock);
            if cam.moving() {
                cam.update(clock);
            }
            if views_seen.last() != Some(&cam.view) {
                views_seen.push(cam.view);
            }
        }
        assert!(cam.tour);
        assert_eq!(&views_seen[..4], &[OVERVIEW, 0, 2, 4], "{views_seen:?}");
        // Any input ends it.
        cam.control(&shared, &views, 0, GaragePad { buttons: 0x40, ..still }, car, dt, clock);
        assert!(!cam.tour && cam.view == OVERVIEW && cam.keep_angles);
        // With the hydraulics on the tour does not start.
        let mut cam = GarageCamera::new(&shared, &views, 0);
        for i in 0..(60 * 20) {
            cam.control(&shared, &views, 0, still, GarageCar { hydraulics_on: true, ..car }, dt, i as f32 * dt);
        }
        assert!(!cam.tour);
    }

    #[test]
    fn garage_views_and_the_camera_move() {
        let shared = Shared::from_tune(&Tune::parse("garageShared {\n  OverviewSpot -4.4 1.5 4.0\n  OverviewLookatSpot 0 1.1 0.1\n  CarSpotsd 10 0 20\n  CarAnglesd 3.1\n}\n"));
        let views = Views::from_tune(&Tune::parse("mcGarage {\n  LookRearBumper 0.1 0.66 -1.9\n  RearBumperCamera 0.24 0.99 -5.37\n  LookCarOverview 9 9 9\n}\n"), &shared);
        assert_eq!(views.camera[2], glam::Vec3::new(0.24, 0.99, -5.37));
        assert_eq!(views.look[OVERVIEW], glam::Vec3::new(0.0, 1.1, 0.1));
        assert_eq!(views.camera[0], glam::Vec3::new(-0.025_634, 3.032_985, -5.257_568));
        let mut cam = GarageCamera::new(&shared, &views, 0);
        assert!((cam.eye() - (shared.car_spot[0] + shared.overview)).length() < 1e-4);
        cam.move_to(&shared, &views, 0, 2, 0.6, 1.0, false);
        cam.update(1.3);
        // From the front-left round to the rear: the heading turns past π/2, so half way it is at 5.5 m.
        assert!((cam.distance - 5.5).abs() < 1e-4, "{}", cam.distance);
        cam.update(1.7);
        assert!(!cam.moving());
        assert!((cam.eye() - (shared.car_spot[0] + views.camera[2])).length() < 1e-4);
        assert!((cam.target - (shared.car_spot[0] + views.look[2])).length() < 1e-5);
        let eye = cam.eye();
        cam.control(&shared, &views, 0, GaragePad { rx: 128, ry: 128, ..GaragePad::default() }, GarageCar::default(), 1.0 / 60.0, 1.8);
        assert!((cam.eye() - eye).length() < 1e-4);
        assert_eq!(picture_height(4.0 / 3.0), 0.75);
        assert_eq!(picture_height(16.0 / 9.0), 1.0);
    }

    #[test]
    fn garage_shared_from_the_tune() {
        let t = Tune::parse("garageShared {
  OverviewSpot -4.405394 1.487188 4.008463
  CarSpotatlanta 318.587402 0.049989 145.357864
  CarAnglesd 3.099997
  CarAngleatlanta 1.234237
  CameraTransitionTime 0.3
}
");
        let s = Shared::from_tune(&t);
        assert_eq!(s.overview, glam::Vec3::new(-4.405394, 1.487188, 4.008463));
        assert_eq!(s.car_spot[1], glam::Vec3::new(318.587402, 0.049989, 145.357864));
        assert_eq!(s.car_spot[0], glam::Vec3::new(0.883_911, 0.099_964, 9.152_587));
        assert_eq!((s.transition_time, s.fov), (0.3, 40.0));
        let (eye, _) = s.overview_view(0);
        assert_eq!(eye, s.car_spot[0] + s.overview);
        let p = s.place(1, glam::Vec3::Z);
        let a = s.turn(1);
        assert!((p - s.car_spot[1] - glam::Vec3::new(a.sin(), 0.0, a.cos())).length() < 1e-5);
        assert!((s.turn(1) - (1.234237 - 3.099997)).abs() < 1e-6);
        assert_eq!(s.turn(0), 0.0);
    }

    #[test]
    fn car_record_bytes_follow_the_ps2_layout() {
        let mut r = CarRecord { spent: 12_345, ..Default::default() };
        r.own(0, 0, 1);
        r.own(5, 0, 2);
        let b = r.to_bytes();
        assert_eq!(&b[4..8], &12_345i32.to_le_bytes());
        assert_eq!(b[0x16F], 0b10);
        let bit = 0x28 + 2;
        assert_eq!(b[0x16F + bit / 8], 1 << (bit % 8));
        assert_eq!(CarRecord::from_bytes(&b), r);
    }

    fn prices(list: &[(usize, usize, &[i32])]) -> Prices {
        let mut p = Prices::default();
        for (cat, names) in PRICE_LISTS.iter().enumerate() {
            p.lists[cat] = vec![None; names.len()];
        }
        for &(c, i, v) in list {
            p.lists[c][i] = Some(v.iter().map(|n| format!("${n}.00")).collect());
        }
        p
    }

    #[test]
    fn prices_parse_like_sscanf() {
        assert_eq!((dollars("$480.00"), dollars(" $1008.00"), dollars("480"), dollars("$x")), (480, 1008, 0, 0));
    }

    #[test]
    fn a_bought_part_is_free_again_and_recorded_once() {
        let pr = prices(&[(3, 0, &[0, 660, 1392])]);
        let (mut cfg, mut rec, mut money) = (Upgrades::default(), CarRecord::default(), 1000);
        let mut s = Shop { cfg: &mut cfg, rec: &mut rec, prices: &pr, money: &mut money, perf_menu: true, airbag_pattern: None, dirty: false };
        assert_eq!(s.price(3, 0, 2), 0, "beyond the money");
        let p = s.price(3, 0, 1);
        s.buy(3, 0, 1, p, false);
        assert_eq!((*s.money, s.rec.spent, s.rec.owns(3, 0, 1), s.cfg.level(3, 0), s.cfg.changed), (340, 660, true, 1, 0x4000));
        s.cfg.set_level(3, 0, 0);
        s.buy(3, 0, 1, 660, false);
        assert_eq!((*s.money, s.rec.spent), (340, 660));
        assert_eq!(s.price(3, 0, 1), 0, "already at the level");
    }

    #[test]
    fn a_menu_install_records_the_current_level() {
        let pr = Prices::default();
        let (mut cfg, mut rec, mut money) = (Upgrades::default(), CarRecord::default(), 0);
        cfg.set_level(2, 1, 2);
        let mut s = Shop { cfg: &mut cfg, rec: &mut rec, prices: &pr, money: &mut money, perf_menu: true, airbag_pattern: None, dirty: false };
        s.installed(2, 1);
        s.installed(5, 1);
        assert_eq!((s.rec.perf_owned, s.cfg.changed), (1 << (0x1B + 3 + 2) | 1 << (0x28 + 4), 0x8000_0000 | 0x2_0000));
    }

    #[test]
    fn auto_upgrade_buys_by_category_order_and_previews() {
        let pr = prices(&[(0, 6, &[0, 2520, 5292]), (0, 0, &[0, 480, 1008]), (4, 0, &[0, 1440, 3024, 4320]), (1, 0, &[0, 720, 1512])]);
        let (mut cfg, mut rec, mut money) = (Upgrades::default(), CarRecord::default(), 5000);
        let mut s = Shop { cfg: &mut cfg, rec: &mut rec, prices: &pr, money: &mut money, perf_menu: false, airbag_pattern: None, dirty: false };
        // Level 1 only: nitrous 2520, exhaust 480, tires 1440 (= 4440), then the clutch (720) no longer fits.
        let preview = s.auto_upgrade(1, true);
        assert_eq!((preview, *s.money, s.cfg.state, s.cfg.flags), (AutoUpgrade { count: 3, cost: 4440 }, 5000, [0; 15], 0x81));
        let done = s.auto_upgrade(1, false);
        assert_eq!(done, preview);
        assert_eq!((s.cfg.level(0, 6), s.cfg.level(0, 0), s.cfg.level(4, 0), s.cfg.level(1, 0), *s.money), (1, 1, 1, 0, 560));
        // At level 3 the nitrous (5292) and the exhaust (1008) go first; the tires' level 3 (4320) no longer fits,
        // so they take level 2 (3024), and 676 is left.
        *s.money = 10_000;
        let r = s.auto_upgrade(3, false);
        assert_eq!((s.cfg.level(0, 6), s.cfg.level(0, 0), s.cfg.level(4, 0), r, *s.money), (2, 2, 2, AutoUpgrade { count: 3, cost: 9324 }, 676));
        // With the money for it, the tires go straight to 3.
        let tires = prices(&[(4, 0, &[0, 1440, 3024, 4320])]);
        let (mut cfg, mut rec, mut money) = (Upgrades::default(), CarRecord::default(), 4320);
        let mut s = Shop { cfg: &mut cfg, rec: &mut rec, prices: &tires, money: &mut money, perf_menu: false, airbag_pattern: None, dirty: false };
        assert_eq!((s.auto_upgrade(3, false), s.cfg.level(4, 0)), (AutoUpgrade { count: 1, cost: 4320 }, 3));
    }

    #[test]
    fn the_group_unlocks_the_levels() {
        assert_eq!(max_level(|_, l| l <= 2, 1, false), 2);
        assert_eq!(max_level(|_, _| false, 0, false), 0);
        assert_eq!(max_level(|_, _| true, 5, false), 0);
        assert_eq!(max_level(|_, _| false, 0, true), 3);
    }

    #[test]
    fn the_350z_pack_lists_its_prices() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/ms_vp_350z_04.pck");
        let Ok(data) = mc3_assets::overlay::read(path) else { return };
        let mut p = Player::new(mc3_assets::flash::FlashPack::parse(data).unwrap()).unwrap();
        p.step().unwrap();
        let pr = Prices::from_player(&p);
        assert_eq!((pr.price(0, 0, 1), pr.price(0, 0, 2), pr.price(0, 6, 2), pr.price(4, 0, 3), pr.len(4, 0)), (480, 1008, 5292, 4320, 4));
        assert_eq!((pr.price(1, 1, 1), pr.price(2, 0, 2), pr.price(3, 0, 1)), (1260, 4032, 660));
    }

    #[test]
    fn the_movie_hands_back_the_money() {
        let (mut rec, mut money) = (CarRecord { spent: 100, ..Default::default() }, 5000);
        update_money(Some("$4250"), &mut rec, &mut money);
        assert_eq!((rec.spent, money), (850, 4250));
        update_money(None, &mut rec, &mut money);
        assert_eq!((rec.spent, money), (5100, 0));
    }

    #[test]
    fn the_garage_adds_refunds_duplicates_and_sells() {
        let mut g = Garage::default();
        let (mut rec, mut money) = (CarRecord::default(), 1000);
        assert!(g.add("350z_04", Some("A long profile name"), 999, &mut rec, &mut money));
        assert_eq!((rec.spent, money, g.slots[0].name.as_str()), (999, 1000, "A long profi"));
        assert!(!g.add("350z_04", None, 500, &mut rec, &mut money));
        assert_eq!((rec.spent, money), (999, 1500));
        let shown = g.slots[0].clone();
        assert_eq!(g.duplicate(&shown, "Second"), 1);
        assert_eq!((g.current, g.slots[1].car.as_str()), (1, "350z_04"));
        for i in 2..GARAGE_SLOTS {
            g.add(&format!("car{i}"), None, 0, &mut CarRecord::default(), &mut money);
        }
        assert!(!g.add("full", None, 7, &mut CarRecord::default(), &mut money));
        assert_eq!((g.slots.len(), money), (GARAGE_SLOTS, 1507));
        g.rename(5, "Renamed");
        assert_eq!(g.slots[5].name, "Renamed");
        rec.perf_owned = 0b101;
        g.current = 5;
        assert_eq!(g.sell("350z_04", &mut rec, &mut money), 1507 + 799);
        assert_eq!((rec, g.current, g.slots.len()), (CarRecord::default(), 0, GARAGE_SLOTS - 2));
        g.remove(0);
        assert_eq!(g.slots.len(), GARAGE_SLOTS - 3);
    }

    #[test]
    fn the_rating_weights_power_gears_and_tires() {
        let row = |w: &[i32]| [vec![0, 2, 0, 50, 100, 100], w.to_vec()].concat();
        let mods = crate::carsim::upgrade::Mods {
            power: vec![row(&[100, 0, 0, 0, 0, 0, 0, 0, 0])],
            trans: vec![row(&[40, 0, 0, 0])],
            chassis: vec![row(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 20])],
            brakes: vec![row(&[30, 0])],
            tires: vec![],
        };
        let mut s = [0u8; 15];
        (s[0], s[7], s[9], s[11], s[12], s[8]) = (2, 2, 2, 2, 3, 1);
        // (600 + 20 + 40 + 99 + 50 + 30) / 11 = 76.
        assert_eq!(rating(&mods, &s), 76);
    }
}

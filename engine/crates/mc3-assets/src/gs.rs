//! GS render states of a model draw (R-08; models.md "Material render states").
//!
//! The game keeps the render state in the scratchpad block DAT_70000060[id] (state ids as the `.shadert` keywords
//! compile them, FUN_002B0AC0 → FUN_002B04B0). A renderer's object draw starts from the defaults table 0x615D10
//! (FUN_002A4EF0; the scene loop FUN_0024A810 calls it before the begin of the renderers in slots 0, 2..6 and 8),
//! the renderer's begin sets its own states over them, and each material's draw (FUN_002B3B30 / FUN_002B2158 /
//! FUN_002B2418) replays its pass's state stream (FUN_002B1F40) and restores exactly the template's state mask
//! afterwards, so a material draws with the renderer's state plus its own and leaves nothing behind.

use crate::Pass;

/// The states a pass's stream can set that decide how a texel is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderState {
    /// State 0 `cull`: none 0, front 1, back 2.
    pub cull: u8,
    /// State 3 blend set: a preset index (FUN_002AD1D8's 7-entry table) or, with bit 0x10000, the raw GS ALPHA low
    /// byte with FIX in bits 8..15.
    pub blend: u32,
    /// State 4 `alphafunc` (GS ATST: never 0, always 1, less 2, lessequal 3, equal 4, greaterequal 5, greater 6,
    /// notequal 7).
    pub atst: u8,
    /// State 5 `alpharef`, raw (0..255); the GS AREF is `gs_aref`.
    pub aref: u32,
    /// State 7 `depthwrite`.
    pub zwrite: bool,
    /// State 9 `colorwrite` (r 1, g 2, b 4, a 8).
    pub colorwrite: u8,
    /// State 11 `alphablend` (PRMODE ABE).
    pub alphablend: bool,
    /// State 12 `failalpha` (GS AFAIL: keep 0, fb only 1, zb only 2, rgb only 3).
    pub afail: u8,
}

/// FUN_002AD1D8's blend-set presets → GS ALPHA (low byte A | B << 2 | C << 4 | D << 6, FIX << 32 shown as bits
/// 8..15 here): normal, add, sub, lightmap, matte, overwrite, destalphainvdestalpha.
const BLEND_SETS: [u32; 7] = [0x44, 0x8068, 0x8062, 0x81, 0x58, 0x80A8, 0x54];

const ALWAYS: u8 = 1;
const GEQUAL: u8 = 5;
const LESS: u8 = 2;
const GREATER: u8 = 6;
const NOTEQUAL: u8 = 7;

/// The carpaint instances' state list (the shader object's pass record +8 → +0, replayed by its draw FUN_003B6DC8 through
/// FUN_003B68D8 → FUN_002B2118 → FUN_002B1F40, vu1.md "Blend"; corrected 2026-12-21, GU-126): every car pack's
/// `carpaint.shadert` instance holds `01 01 06 02 03 00 09 0F 04 01 FF`: lighting dir, depthfunc 2, blend set 0,
/// colorwrite rgba, alphafunc always. (`01 01 03 00 09 07` is `colored_glass`'s / `licenseplate`'s.) The gu128_onoff
/// PCSX2 save's DMA list shows it: the Jetta's 14 carpaint uploads (`UNPACK` 0x6C0C4300) follow ALPHA 0x44, TEST
/// 0x50003, FRAME 0x80040 (FBMSK 0). So the passes blend normally under ALWAYS and write As (the last pass's).
pub const CARPAINT_STATES: [(u8, u32); 5] = [(1, 1), (6, 2), (3, 0), (9, 0xF), (4, 1)];

impl RenderState {
    /// The defaults table 0x615D10 (FUN_002A4EF0): cull 0, blend set 0 (normal), alphafunc 7 (NOTEQUAL) with
    /// alpharef 0, depthwrite 1, colorwrite 0xF, alphablend 1, failalpha 0.
    pub const DEFAULTS: RenderState = RenderState { cull: 0, blend: 0, atst: NOTEQUAL, aref: 0, zwrite: true, colorwrite: 0xF, alphablend: true, afail: 0 };

    /// The traffic renderer (traffic pack root +0x120: slot 5, pass mask 0x34; vtable 0x624DA8) in pass 0x20, where
    /// FUN_0022AEC8 poses and draws the cars: the loop's defaults, then its begin FUN_00222860's pass-0x20 branch:
    /// blend set 0x10001 (raw ALPHA 0x01, (Cd − Cs)·As + Cs), ATST 1 (ALWAYS), AREF 0, ABE 1 (and lighting, base
    /// colour 0x00FFFFFF).
    pub const TRAFFIC: RenderState = RenderState { blend: 0x10001, atst: ALWAYS, aref: 0, alphablend: true, ..RenderState::DEFAULTS };

    /// A car's own materials: the defaults (FUN_002A4EF0, copied per car by FUN_002FD4A8 and per pass by the scene
    /// loop), then the model draw's sweep states (FUN_00304278 before each body sweep 0..4 in pass 0x100,
    /// FUN_003033E8 before the glass sweeps 5 / 6 in pass 0x400): cull 2 (back), depthwrite 1, alphablend 1 and the
    /// lighting.
    pub const CARS: RenderState = RenderState { cull: 2, zwrite: true, alphablend: true, ..RenderState::DEFAULTS };

    /// The states carpaint's draw leaves for the car materials after it: FUN_003B6DC8 replays its list (lighting dir,
    /// depthfunc 2, blend set 0, colorwrite rgba, alphafunc always) and restores nothing; it only marks states 3, 4 and
    /// 9 for resend (0x3B6E58..0x3B6E98: their cached values set to −1, dirty bits 0x218). Blend set 0, depthfunc 2
    /// and colorwrite 0xF are the defaults', so the frame alpha write is unchanged; the alpha test is not: ATST ALWAYS
    /// stays for the rest of the car's pass 0x100. A later material's draw saves the block, replays its own stream and
    /// restores what it saved (models.md "Who sets what"), so the ALWAYS comes back after a material with a test of its
    /// own. Nothing resets it before the next car: its paint map FUN_002CE830 ends in the defaults copy FUN_002A4EF0
    /// (0x2CEC98), which also opens the first car's walk; the tyre class's draw FUN_003BF000 copies the defaults, saves
    /// the block and restores that copy, so after a tyre the block holds the defaults again (GU-126). Checked draw by
    /// draw in the gu128_onoff save `x_off`'s DMA list (EE 0x10C0CC..0x1176FC, the player's Jetta): TEST 0x5000F
    /// (NOTEQUAL) at the car's start and at each tyre, 0x50003 (ALWAYS) at every carpaint and for every later draw that
    /// sets no test (`masked_chrome` pass 1 after `lit_textured`'s GEQUAL is sent 0x50003 again, `aa_trim`'s AA1
    /// draws ATST ALWAYS). Applied per batch from the car's draw order (`Material::pass_after_carpaint`,
    /// `Scene::resolve_material_states`).
    pub const CARS_AFTER_CARPAINT: RenderState = RenderState { blend: 0, atst: ALWAYS, colorwrite: 0xF, ..RenderState::CARS };

    /// The trains (slot 6, FUN_0022FF80, pass mask 0x20): the loop's defaults; the begin FUN_0022FFD8 and the car
    /// draw FUN_00213DD0 set only the lighting.
    pub const TRAINS: RenderState = RenderState::DEFAULTS;

    /// This state with a material pass's stream (`Instance::states`) applied; ids that do not decide the texel write
    /// (lighting, fog, base colour, …) are ignored.
    pub fn with(mut self, states: &[(u8, u32)]) -> RenderState {
        for &(id, v) in states {
            match id {
                0 => self.cull = v as u8,
                3 => self.blend = v,
                4 => self.atst = v as u8,
                5 => self.aref = v,
                7 => self.zwrite = v != 0,
                9 => self.colorwrite = v as u8,
                11 => self.alphablend = v != 0,
                12 => self.afail = v as u8,
                _ => {}
            }
        }
        self
    }

    /// The GS AREF (0x80 = 1.0): (v + (v >> 7)) >> 1 (city.md "Render passes").
    pub fn gs_aref(&self) -> u32 {
        let v = self.aref & 0xFF;
        (v + (v >> 7)) >> 1
    }

    /// The GS ALPHA register's operands and FIX: (A, B, C, D, FIX).
    pub fn alpha(&self) -> (u32, u32, u32, u32, u32) {
        let v = if self.blend & 0x10000 != 0 { self.blend & 0xFFFF } else { BLEND_SETS.get(self.blend as usize).copied().unwrap_or(0x44) };
        (v & 3, v >> 2 & 3, v >> 4 & 3, v >> 6 & 3, v >> 8 & 0xFF)
    }

    /// True when the written colour is Cs whatever the alpha: blending off, (A − B) = 0 or C = FIX with FIX 0
    /// with D = Cs, or (Cs − 0)·FIX + 0 with FIX 0x80 (the `overwrite` blend set).
    pub fn writes_source(&self) -> bool {
        let (a, b, c, d, fix) = self.alpha();
        !self.alphablend || (d == 0 && (a == b || (c == 2 && fix == 0))) || (a == 0 && b == 2 && c == 2 && d == 2 && fix == 0x80)
    }

    /// True for (Cs − Cd)·As + Cd.
    pub fn normal_blend(&self) -> bool {
        self.alphablend && self.alpha() == (0, 1, 0, 1, 0)
    }

    /// The engine pass and whether back faces are culled: `pass` for a state without cull, or whose pass culls itself
    /// (`TypeCutoutDepth`); with cull 2 (back) otherwise the unculled state's pass drawn with back faces culled (the
    /// renderer's culled pipelines; None: the model's default pass, culled). Cull 1 (front) has no engine pass.
    pub fn pass_and_cull(&self) -> (Option<Pass>, bool) {
        match self.cull {
            2 => match self.pass() {
                Some(p) => (Some(p), false),
                // Pass::BaseColor has no culled pipeline: the model's default pass, culled.
                None => (RenderState { cull: 0, ..*self }.pass().filter(|&p| p != Pass::BaseColor), true),
            },
            _ => (self.pass(), false),
        }
    }

    /// The engine pass that draws texels as this state does, when it has one (None: the model keeps its pass).
    /// The frame alpha write (colorwrite's a bit) is the renderer's (`Batch::rgb_only`); AFAIL FB_ONLY's alpha write
    /// is not modelled (GU-128).
    pub fn pass(&self) -> Option<Pass> {
        // A test that only drops As = 0 texels: GREATER / NOTEQUAL against AREF 0.
        let drops_zero = matches!(self.atst, GREATER | NOTEQUAL) && self.gs_aref() == 0;
        if self.writes_source() {
            return match (self.atst, self.gs_aref(), self.afail, self.cull, self.zwrite) {
                (ALWAYS, _, _, 0, true) => Some(Pass::TypeOpaque),
                // Only As = 0 texels fail, and they are dropped (`aa_trim`, `aa_chrome`: ABE off over NOTEQUAL 0).
                (_, _, 0, 0, true) if drops_zero => Some(Pass::TypeSource),
                // `alpharef 5` → AREF 2 (wgsl TYPE_CUTOUT_REF).
                (GREATER, 2, 0, 0, true) => Some(Pass::TypeCutout),
                (GREATER, 2, 2, 2, true) => Some(Pass::TypeCutoutDepth),
                _ => None,
            };
        }
        // (Cd − Cs)·As + Cs (`ps2blend Cd Cs 0 As 0`: the traffic begin's raw 0x01, and `ambient_body`'s own) under
        // ALWAYS with depth: Pass::BaseColor, whose As is the texture alpha × the base colour's (the Tokyo shells,
        // whose one vertex of alpha 1 kept them out of the exporter's opaque part; program 15 reads no vertex colour).
        if self.alphablend && matches!(self.alpha(), (1, 0, 0, 0, _)) {
            return match (self.atst, self.cull, self.zwrite) {
                (ALWAYS, 0, true) => Some(Pass::BaseColor),
                _ => None,
            };
        }
        if !self.normal_blend() || self.cull != 0 {
            return None;
        }
        match (self.atst, self.zwrite) {
            (ALWAYS, true) => Some(Pass::TypeBlendAlways),
            (ALWAYS, false) => Some(Pass::TypeBlendAlwaysNoZ),
            // alphafunc less with AREF 0 fails every texel; failalpha rgbaonly then blends it without depth
            // (`cp_flarebg`, `cp_flaretop`).
            (LESS, _) if self.gs_aref() == 0 && self.afail == 1 => Some(Pass::TypeBlendAlwaysNoZ),
            // A failing (As = 0) texel either is dropped (keep) or blends with As = 0, which leaves Cd (rgb only).
            _ if drops_zero && matches!(self.afail, 0 | 3) => Some(if self.zwrite { Pass::TypeBlend } else { Pass::TypeBlendNoZ }),
            // `lit_textured`: alphafunc greaterequal, alpharef 32 (AREF 16), failalpha rgbaonly: passing texels blend
            // with depth, failing ones blend without (wgsl TYPE_GEQUAL_REF).
            (GEQUAL, true) if self.gs_aref() == 16 && matches!(self.afail, 1 | 3) => Some(Pass::TypeBlendGequal),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The first-pass state streams of the templates the traffic and trains use (TemplateStates.States).
    const AMBIENT_WHEEL: &[(u8, u32)] = &[(3, 0), (4, 6), (5, 0), (9, 7), (12, 3)];
    const AMBIENT_BODY: &[(u8, u32)] = &[(3, 0x10001), (4, 1), (5, 0), (9, 15)];
    const AMBIENT_SHADOW: &[(u8, u32)] = &[(3, 0), (7, 0), (9, 7)];
    const EMISSIVE_HEADLIGHT: &[(u8, u32)] = &[(3, 0), (4, 1)];
    const AMBIENT_EMISSIVE_BRAKELIGHT: &[(u8, u32)] = &[(3, 0)];
    const TRAIN_INSIDE: &[(u8, u32)] = &[(0, 2), (3, 0x1000A), (4, 6), (5, 5), (9, 0xF), (12, 2)];
    const TRAIN_PEOPLE: &[(u8, u32)] = &[(0, 0), (3, 0x1000A), (4, 6), (5, 5), (9, 0xF), (12, 0)];
    const TRAIN_SHADOW: &[(u8, u32)] = &[(3, 0x10044), (4, 1), (5, 0), (9, 7)];
    const TRAIN_ADS: &[(u8, u32)] = &[(3, 0x1000A), (4, 1), (9, 7)];

    #[test]
    fn alpharef_converts_as_the_state_replay() {
        assert_eq!(RenderState { aref: 5, ..RenderState::DEFAULTS }.gs_aref(), 2);
        assert_eq!(RenderState { aref: 45, ..RenderState::DEFAULTS }.gs_aref(), 22);
        assert_eq!(RenderState { aref: 255, ..RenderState::DEFAULTS }.gs_aref(), 128);
    }

    #[test]
    fn blend_sets_and_raw_blends_decode() {
        assert!(RenderState::DEFAULTS.normal_blend());
        assert!(RenderState { blend: 5, ..RenderState::DEFAULTS }.writes_source(), "overwrite: Cs · FIX/128, FIX 0x80");
        assert!(!RenderState { blend: 5, ..RenderState::DEFAULTS }.normal_blend());
        // ps2blend 0 0 As Cs 0 = Cs; ps2blend Cs Cd As Cd 0 = normal.
        assert!(RenderState::DEFAULTS.with(&[(3, 0x1000A)]).writes_source());
        assert!(RenderState::DEFAULTS.with(&[(3, 0x10044)]).normal_blend());
        // The traffic begin's raw 0x01 is (Cd − Cs)·As + Cs: neither.
        assert!(!RenderState::TRAFFIC.writes_source() && !RenderState::TRAFFIC.normal_blend());
        assert!(RenderState::DEFAULTS.with(&[(11, 0)]).writes_source(), "ABE off");
    }

    #[test]
    fn traffic_materials_resolve_over_the_pass_0x20_begin() {
        let t = |s| RenderState::TRAFFIC.with(s).pass();
        assert_eq!(t(AMBIENT_WHEEL), Some(Pass::TypeBlend));
        // No alphafunc of its own: the begin's ATST ALWAYS.
        assert_eq!(t(AMBIENT_SHADOW), Some(Pass::TypeBlendAlwaysNoZ));
        assert_eq!(t(EMISSIVE_HEADLIGHT), Some(Pass::TypeBlendAlways));
        assert_eq!(t(AMBIENT_EMISSIVE_BRAKELIGHT), Some(Pass::TypeBlendAlways));
        // A template that sets no blend keeps the begin's (Cd − Cs)·As + Cs: Pass::BaseColor.
        assert_eq!(t(&[(9, 7)]), Some(Pass::BaseColor));
        // `ambient_body` (`ps2blend Cd Cs 0 As 0`, `alphafunc always`, `colorwrite rgba`) as the Tokyo shells
        // (va_bus_t, va_cargotruck_t, va_cop_t, va_taxi_t) export it.
        assert_eq!(t(AMBIENT_BODY), Some(Pass::BaseColor));
        // Without depth, with another test or culled it has no engine pass.
        assert_eq!(t(&[(3, 0x10001), (7, 0)]), None);
        assert_eq!(t(&[(3, 0x10001), (4, 6)]), None);
        assert_eq!(RenderState::TRAFFIC.with(AMBIENT_BODY).with(&[(0, 2)]).pass_and_cull(), (None, true));
    }

    #[test]
    fn train_materials_resolve_over_the_defaults() {
        let t = |s| RenderState::TRAINS.with(s).pass();
        assert_eq!(t(TRAIN_INSIDE), Some(Pass::TypeCutoutDepth));
        assert_eq!(t(TRAIN_PEOPLE), Some(Pass::TypeCutout));
        assert_eq!(t(TRAIN_SHADOW), Some(Pass::TypeBlendAlways));
        assert_eq!(t(TRAIN_ADS), Some(Pass::TypeOpaque));
        // Over the defaults (NOTEQUAL 0) a bare `blendset normal` drops only As = 0 texels.
        assert_eq!(t(AMBIENT_EMISSIVE_BRAKELIGHT), Some(Pass::TypeBlend));
        assert_eq!(t(AMBIENT_SHADOW), Some(Pass::TypeBlendNoZ));
    }

    // Car shader instances' first-pass lists as the packs hold them (the 350Z).
    const LIT_TEXTURED: &[(u8, u32)] = &[(3, 0), (4, 5), (5, 32), (9, 7), (12, 1)];
    const BLACK_MATTE: &[(u8, u32)] = &[(3, 0x1000A), (4, 1), (7, 1), (9, 15)];
    const AA_TRIM: &[(u8, u32)] = &[(3, 0x10144), (7, 1), (9, 7), (11, 0)];
    const AA_CHROME: &[(u8, u32)] = &[(3, 0), (7, 1), (9, 7), (11, 0)];
    const CAR_WINDOW: &[(u8, u32)] = &[(3, 0), (4, 1), (9, 15)];
    const LICENSEPLATE: &[(u8, u32)] = &[(3, 0), (9, 7)];
    // `default_shiny`'s pass 1 (body and rims alike; the Jetta's trim in the x_off save: TEST 0x5110B, ALPHA 0x44, FBMSK 0).
    const DEFAULT_SHINY: &[(u8, u32)] = &[(3, 0), (4, 5), (5, 32), (9, 15), (12, 1)];

    #[test]
    fn car_materials_resolve_over_the_sweep_states_culled() {
        let t = |s| RenderState::CARS.with(s).pass_and_cull();
        assert_eq!(t(LIT_TEXTURED), (Some(Pass::TypeBlendGequal), true));
        assert_eq!(t(BLACK_MATTE), (Some(Pass::TypeOpaque), true));
        assert_eq!(t(AA_TRIM), (Some(Pass::TypeSource), true), "ABE off over NOTEQUAL 0");
        assert_eq!(t(AA_CHROME), (Some(Pass::TypeSource), true));
        assert_eq!(t(CAR_WINDOW), (Some(Pass::TypeBlendAlways), true));
        assert_eq!(t(EMISSIVE_HEADLIGHT), (Some(Pass::TypeBlendAlways), true));
        assert_eq!(t(LICENSEPLATE), (Some(Pass::TypeBlend), true));
        // GU-127: the two-pass `default_shiny` takes the GEQUAL pipelines (the premultiplied two-pass fold), also after a
        // carpaint (its own test replaces carpaint's leftover ALWAYS).
        assert_eq!(t(DEFAULT_SHINY), (Some(Pass::TypeBlendGequal), true));
        assert_eq!(RenderState::CARS.with(&CARPAINT_STATES).with(DEFAULT_SHINY).pass_and_cull(), (Some(Pass::TypeBlendGequal), true));
        // A template's `cull none` (lit_textured_bike_forks) draws both faces.
        assert_eq!(RenderState::CARS.with(&[(0, 0), (3, 0), (4, 5), (5, 32), (9, 7), (12, 1)]).pass_and_cull(), (Some(Pass::TypeBlendGequal), false));
        // No pass of its own: the default pass, culled.
        assert_eq!(RenderState::CARS.with(&[(3, 1)]).pass_and_cull(), (None, true));
    }

    #[test]
    fn unculled_renderers_resolve_as_before() {
        // The traffic and trains keep their passes; train_inside's culled cutout is a pass of its own.
        assert_eq!(RenderState::TRAFFIC.with(AMBIENT_WHEEL).pass_and_cull(), (Some(Pass::TypeBlend), false));
        assert_eq!(RenderState::TRAINS.with(TRAIN_INSIDE).pass_and_cull(), (Some(Pass::TypeCutoutDepth), false));
        assert_eq!(RenderState::TRAINS.with(&[(0, 1)]).pass_and_cull(), (None, false), "cull front");
    }

    #[test]
    fn marker_flares_blend_every_texel_without_depth() {
        // cp_flarebg / cp_flaretop's first pass over the marker draw's defaults (FUN_003CB6E8): blendset normal,
        // colorwrite rgb, alpharef 0, alphafunc less, failalpha rgbaonly, alphablend 1 (Pass::MarkerFlare unfogged).
        let flare: &[(u8, u32)] = &[(3, 0), (4, 2), (5, 0), (9, 7), (11, 1), (12, 1)];
        assert_eq!(RenderState::DEFAULTS.with(flare).pass(), Some(Pass::TypeBlendAlwaysNoZ));
    }

    #[test]
    fn carpaint_draws_normal_blend_always_culled() {
        let s = RenderState::CARS.with(&CARPAINT_STATES);
        assert_eq!(s, RenderState::CARS_AFTER_CARPAINT);
        assert!(s.normal_blend() && s.zwrite && s.atst == ALWAYS && s.colorwrite == 0xF);
        assert_eq!(s.pass_and_cull(), (Some(Pass::TypeBlendAlways), true));
    }

    #[test]
    fn carpaint_leftovers() {
        // Materials with an alpha test of their own resolve as over `CARS`.
        for s in [LIT_TEXTURED, BLACK_MATTE, CAR_WINDOW, EMISSIVE_HEADLIGHT] {
            assert_eq!(RenderState::CARS.with(s).pass_and_cull(), RenderState::CARS_AFTER_CARPAINT.with(s).pass_and_cull());
        }
        // Those that keep the defaults' NOTEQUAL 0 take the left-over ALWAYS after a carpaint (GU-126): `aa_trim` /
        // `aa_chrome` write every texel, `licenseplate` blends its As = 0 texels too, with depth.
        assert_eq!(RenderState::CARS_AFTER_CARPAINT.with(AA_TRIM).pass_and_cull(), (Some(Pass::TypeOpaque), true));
        assert_eq!(RenderState::CARS_AFTER_CARPAINT.with(AA_CHROME).pass_and_cull(), (Some(Pass::TypeOpaque), true));
        assert_eq!(RenderState::CARS_AFTER_CARPAINT.with(LICENSEPLATE).pass_and_cull(), (Some(Pass::TypeBlendAlways), true));
        // The sweep-0 cases that set no test (`lit_textured_damage` with `blendset normal` / `colorwrite rgb`, the
        // body's `drop_shadow` with `colorwrite rgb` alone) likewise.
        assert_eq!(RenderState::CARS.with(&[(9, 7)]).pass_and_cull(), (Some(Pass::TypeBlend), true));
        assert_eq!(RenderState::CARS_AFTER_CARPAINT.with(&[(9, 7)]).pass_and_cull(), (Some(Pass::TypeBlendAlways), true));
    }

    #[test]
    fn the_x_off_saves_test_registers_decode_as_the_states() {
        // GS TEST as the flush FUN_002AD1D8 builds it: ATE 1 | ATST << 1 | AREF << 4 | AFAIL << 12 | ZTE << 16 |
        // ZTST GEQUAL << 17. The save's car draws carry 0x5000F (the defaults' NOTEQUAL 0), 0x50003 (carpaint's ALWAYS)
        // and 0x5110B (`lit_textured`: GEQUAL, AREF 16, failalpha 1).
        let test = |s: RenderState| 1 | (s.atst as u32) << 1 | s.gs_aref() << 4 | (s.afail as u32) << 12 | 1 << 16 | 2 << 17;
        assert_eq!(test(RenderState::CARS), 0x5000F);
        assert_eq!(test(RenderState::CARS_AFTER_CARPAINT), 0x50003);
        assert_eq!(test(RenderState::CARS_AFTER_CARPAINT.with(LIT_TEXTURED)), 0x5110B);
        // `masked_chrome` and `aa_trim` set no test: after the carpaint they are sent ALWAYS.
        assert_eq!(test(RenderState::CARS_AFTER_CARPAINT.with(AA_TRIM)) & 0xF, 0x3);
    }

    #[test]
    fn unmodelled_states_keep_the_models_pass() {
        let d = RenderState::DEFAULTS;
        // AREF other than 0 with a blend, a cutout at another reference, culled blends, FB_ONLY fails.
        assert_eq!(d.with(&[(4, 6), (5, 64)]).pass(), None);
        assert_eq!(d.with(&[(3, 5), (4, 6), (5, 64)]).pass(), None);
        assert_eq!(d.with(&[(0, 2)]).pass(), None);
        assert_eq!(d.with(&[(12, 1)]).pass(), None);
        assert_eq!(d.with(&[(3, 1)]).pass(), None, "add");
    }
}

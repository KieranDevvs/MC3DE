//! Cheat codes (G-12, cheats.md): the options screen `CM_Cheat_Codes` passes the entered text to FUN_0034A4B0, which
//! encodes it with FUN_0034A438 and compares it with sixteen stored strings (0x653ADC..0x653B63). The engine takes
//! the text from MenuCheats (screen 0x32, `update_cheat_codes`) or the debug console (`cheat <code>`).

use crate::ability::Kind;

/// FUN_0034A438: character i becomes 'A' + (c + 0x45 + i − 0x41) mod 58 ('{' + … below 0x41, which no printable
/// input reaches).
pub fn encode(text: &str) -> String {
    text.bytes()
        .enumerate()
        .map(|(i, c)| {
            let v = c as i32 + 0x45 + i as i32;
            if v < 0x41 { char::from((b'{' as i32 + (v - 0x41).rem_euclid(58)) as u8) } else { char::from((0x41 + (v - 0x41) % 58) as u8) }
        })
        .collect()
}

/// A recognised code's effect (FUN_0034A4B0's branches).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cheat {
    /// `roadtrip` / `crosscountry` / `urbansprawl`: DAT_00619B1C = DAT_00619B1D = 1 (every city and race is open in
    /// the arcade choosers: FUN_004D42A8 / FUN_004D43B0 pass).
    Unlock,
    /// `hyperagro`: DAT_0061B1B8 = 1 (the ability tune's Force and PlayerAccel overridden, FUN_0050FC20).
    HyperAgro,
    /// `allin` / `dfens` / `Rjnr`: DAT_00619ACC = 0 / 1 / 2 (every car gets Zone / Agro / Roar).
    ForceAbility(Kind),
    /// `ontheroad`: DAT_0061624D = 1 (the contact callback FUN_002D2CC8 returns before the damage response).
    OnTheRoad,
    /// `rimbuk` / `kubmir`: the profile's money (DAT_00619E00 +0x0C → +0xAC0) − 1 while > 0 / + 1 while ≤ 99999.
    Money(i32),
    /// `trythisathome`: toggles DAT_00619D64 (the two-wheeler fire effect and its sound).
    BikeFire,
    /// `getheadj..m`: DAT_00619D68 = 0..3 (the rider's novelty head: `shared_tex.ppf` slots 17..20, happy face,
    /// pumpkin, bunny ears, snowman; cheats.md).
    Head(u8),
    /// `mdktjr`: DAT_0061489E = 1 (the online news preview URL; online services are out of scope).
    NewsPreview,
}

/// The stored (encoded) strings and their effects, in the executable's order.
pub const CODES: [(&str, Cheat); 16] = [
    ("CAnrIHzH", Cheat::Unlock),
    ("nDBGHsFMGNMU", Cheat::Unlock),
    ("FDooCIGJtQG", Cheat::Unlock),
    ("sKCsGqxJH", Cheat::HyperAgro),
    ("orrBH", Cheat::ForceAbility(Kind::Agro)),
    ("lxywC", Cheat::ForceAbility(Kind::Zone)),
    ("]vAF", Cheat::ForceAbility(Kind::Roar)),
    ("zzGvtHFsw", Cheat::OnTheRoad),
    ("CuzpJA", Cheat::Money(-1)),
    ("vGoAxH", Cheat::Money(1)),
    ("EDLHwyJsMBJIB", Cheat::BikeFire),
    ("rqGvtquB", Cheat::Head(0)),
    ("rqGvtquC", Cheat::Head(1)),
    ("rqGvtquD", Cheat::Head(2)),
    ("rqGvtquE", Cheat::Head(3)),
    ("xpxHyH", Cheat::NewsPreview),
];

/// FUN_0034A4B0: the effect of the entered text, None when it matches no code (the comparison is exact, so case counts).
pub fn lookup(text: &str) -> Option<Cheat> {
    let e = encode(text);
    CODES.iter().find(|(s, _)| *s == e).map(|&(_, c)| c)
}

/// The cheat globals (cheats.md "What the globals do"), all off at boot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cheats {
    pub unlock: bool,
    pub hyper_agro: bool,
    /// DAT_00619ACC: −1 (None) by default.
    pub force_ability: Option<Kind>,
    pub on_the_road: bool,
    pub bike_fire: bool,
    /// DAT_00619D68: −1 (None) by default.
    pub head: Option<u8>,
    pub news_preview: bool,
}

impl Cheats {
    /// Applies a matched code. Money has no profile in the engine yet (S-01), so it is reported, not stored.
    pub fn apply(&mut self, c: Cheat) {
        match c {
            Cheat::Unlock => self.unlock = true,
            Cheat::HyperAgro => self.hyper_agro = true,
            Cheat::ForceAbility(k) => self.force_ability = Some(k),
            Cheat::OnTheRoad => self.on_the_road = true,
            Cheat::Money(_) => {}
            Cheat::BikeFire => self.bike_fire = !self.bike_fire,
            Cheat::Head(h) => self.head = Some(h),
            Cheat::NewsPreview => self.news_preview = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sixteen_codes_decode() {
        let plain = [
            "roadtrip", "crosscountry", "urbansprawl", "hyperagro", "dfens", "allin", "Rjnr", "ontheroad", "rimbuk", "kubmir",
            "trythisathome", "getheadj", "getheadk", "getheadl", "getheadm", "mdktjr",
        ];
        for ((stored, effect), p) in CODES.iter().zip(plain) {
            assert_eq!(encode(p), *stored, "{p}");
            assert_eq!(lookup(p), Some(*effect));
        }
        assert_eq!(lookup("rjnr"), None);
        assert_eq!(lookup("ontheroads"), None);
    }

    #[test]
    fn effects_set_the_globals() {
        let mut c = Cheats::default();
        for p in ["ontheroad", "dfens", "hyperagro", "trythisathome", "trythisathome", "getheadl"] {
            c.apply(lookup(p).unwrap());
        }
        assert!(c.on_the_road && c.hyper_agro && !c.bike_fire);
        assert_eq!((c.force_ability, c.head), (Some(Kind::Agro), Some(2)));
    }
}

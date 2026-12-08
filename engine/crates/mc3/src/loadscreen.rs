//! The loading screen's movie and `_global` values (FUN_001AB138, the front end's loading-screen builder; object
//! constructor FUN_001AB090). docs/engine/frontend.md "Loading screens".

use crate::strings::Strings;

/// The mode names (table 0x6390C8, indexed by the builder's +0x17): `ModeID`, and `ls_<mode>` for `Mode`.
pub const MODES: [&str; 6] = ["garage", "career", "arcade", "network", "generic", "challenge"];
/// Mode +0x17 of an offline race from the front end outside career mode.
pub const ARCADE: usize = 2;
/// Mode +0x17 of a restart / a city load (type 0 / 3).
pub const GENERIC: usize = 4;
/// Modes 1 / 5: a career race (`career`), in Tokyo the challenge (`challenge`).
pub const CAREER: usize = 1;
pub const CHALLENGE: usize = 5;

/// +0x18's names (0x639080), `Game` / `GameID`.
pub const GAMES: [&str; 5] = ["filler", "hookman", "tournament", "classrace", "worldchamp"];

/// What the current career race record is, for the career loading screen (FUN_001AB138 type 2 in career; the record
/// FUN_004C7D28).
#[derive(Clone, Debug, PartialEq)]
pub enum CareerRace {
    /// No current race, or a filler (FUN_004C9D40).
    Filler,
    /// A side quest (`SideQuestIdx` +0x06): its class index (0x639200: culture … sportbike).
    Class(usize),
    /// A task's race (`TaskType` +0x1E): the task's type and instance names (FUN_004D38D0, FUN_004C9E30).
    Task(String, String),
    /// A hookman's race: the city's hookman name (city record +0x2C).
    Hookman(String),
}

/// The career loading screen's texts (FUN_001AB138 +0x5A..+0x95), set by the record's kind: `reward` the
/// `RewardType` index (0x6391B8: none, cash, ability, vehicle; a filler or hookman race 1, a side quest or tournament
/// 3), `prize` the record's `PrizeMoney` (+0x28, shown when above 1), `event` (+99) / `events` (+100), and the
/// string-table keys of the hookman (+0x65), the tournament (+0x75) and the class club (`ls_<class>`, +0x95), with the
/// class name itself (+0x85).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CareerTexts {
    pub reward: usize,
    pub prize: Option<f32>,
    pub event: i32,
    pub events: i32,
    pub hookman: String,
    pub tournament: String,
    pub class: String,
    pub class_club: String,
}

/// 0x6391B8.
pub const REWARD_TYPES: [&str; 4] = ["none", "cash", "ability", "vehicle"];

/// The class names of the side-quest loading screens (0x639200).
const CLASSES: [&str; 7] = ["culture", "suv", "performance", "luxury", "muscle", "chopper", "sportbike"];

/// FUN_001AB138's career pack and +0x18 (`GAMES`): a filler (or none) `loadscreen_career_filler_<letter>NN` with NN
/// `rand() % 10 + 1`; a side quest `loadscreen_career_class_<class>1` (3); a `TokyoTournament` task
/// `loadscreen_career_tokyo_<instance>` and a `Tournament` one `loadscreen_career_tournament_<instance>` (2), another
/// task's race the filler pack; a hookman's race `loadscreen_career_<hookman>` (1). The caller falls back to the
/// generic pack when the file is missing (FUN_0042A2B8).
pub fn career_pack(race: &CareerRace, letter: &str, rand: &mut crate::sound::GameRand) -> (String, usize) {
    let mut filler = || format!("loadscreen_career_filler_{letter}{:02}", rand.next() % 10 + 1);
    match race {
        CareerRace::Filler => (filler(), 0),
        CareerRace::Class(c) => match CLASSES.get(*c) {
            Some(n) => (format!("loadscreen_career_class_{n}1"), 3),
            None => (String::new(), 0),
        },
        CareerRace::Task(ty, inst) if ty.eq_ignore_ascii_case("TokyoTournament") => (format!("loadscreen_career_tokyo_{}", inst.to_ascii_lowercase()), 2),
        CareerRace::Task(ty, inst) if ty.eq_ignore_ascii_case("Tournament") => (format!("loadscreen_career_tournament_{}", inst.to_ascii_lowercase()), 2),
        CareerRace::Task(..) => (filler(), 0),
        // The names keep their case (`Culture_1_part_1`); the disc's lookup ignores it, the exported files are
        // lower case.
        CareerRace::Hookman(h) => (format!("loadscreen_career_{}", h.to_ascii_lowercase()), 1),
    }
}

/// The `RacetypeID` of race type `t` with `laps` laps: table 0x639140 (`None` for its null entry, type 3), or
/// `circuit` for the ordered types 7..=9 over more than one lap.
pub fn racetype_id(t: usize, laps: i32) -> Option<&'static str> {
    const IDS: [Option<&str>; 23] = [
        Some("cruise"),
        Some("cruise"),
        Some("cruise"),
        None,
        Some("unordered"),
        Some("unordered"),
        Some("unordered"),
        Some("ordered"),
        Some("ordered"),
        Some("ordered"),
        Some("capture the flag"),
        Some(""),
        Some(""),
        Some("tag"),
        Some(""),
        Some("capture the flag"),
        Some(""),
        Some(""),
        Some("frenzy"),
        Some("last man out"),
        Some("paint"),
        Some("autocross"),
        Some("track race"),
    ];
    if (7..=9).contains(&t) && 1 < laps {
        return Some("circuit");
    }
    IDS.get(t).copied().flatten()
}

/// The string id of race type `t`'s name (FUN_0033EBD0): type 7 is `HM_Ordered` over one lap, `HM_Circuit` over more.
pub fn racetype_key(t: usize, laps: i32) -> Option<&'static str> {
    Some(match t {
        0 | 1 => "HS_short_Cruise",
        4 => "HM_Unordered",
        7 if laps == 1 => "HM_Ordered",
        7 => "HM_Circuit",
        8 => "HM_Blitz_Local",
        9 => "HM_Blitz",
        10 | 15 => "CM_Battle_Mode_Capture_The_Flag",
        13 => "CM_Battle_Mode_Tag",
        16 => "HM_Lose_the_Cops",
        17 => "HM_Destroy",
        18 => "CM_Battle_Mode_Frenzy",
        19 => "HM_Last_Man_Out",
        20 => "CM_Battle_Mode_Paint",
        21 => "HM_Autocross",
        22 => "HM_Ordered_Track",
        _ => return None,
    })
}

/// A string the builder copies into a `size`-byte field (FUN_00432778's snprintf): at most size − 1 bytes, cut at a
/// character boundary.
fn field(s: &str, size: usize) -> String {
    let mut end = s.len().min(size - 1);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// The race a loading screen describes: its type index (the session's +0x18), and its `.loc` entry (the race name
/// as listed, its `NumLaps`) when the city's list has it.
pub struct RaceInfo<'a> {
    pub race_type: usize,
    pub listed: Option<(&'a str, i32)>,
}

/// The string `_global` values FUN_001AB138 sets for mode `mode` in city `city` (the city record's +0 name), after
/// `showMenus` 1 and before `system` / `lang` (set by the caller), in its order. The career values (`NameOfGarage`,
/// `RewardType` …, `ClassClubName`) are the constructor's: empty, `RewardType` `none`, `CurrentEvent` /
/// `NumberOfEvent` 1. `MyMoney` is the profile's money +0xAC0 (FUN_003240B0's `$1,234,567`): the engine has no saved
/// profile yet (S-01), so it is a new profile's, `start_money` (`career_start_money`).
pub fn globals(strings: &Strings, mode: usize, game: usize, city: &str, race: Option<&RaceInfo>, career: Option<&CareerTexts>, start_money: i32) -> Vec<(&'static str, Global)> {
    let text = |id: &str, size| Global::Str(field(strings.lookup(id).unwrap_or(""), size));
    let mut out = vec![
        ("City", text(city, 0x14)),
        ("Mode", text(&format!("ls_{}", MODES[mode]), 0x40)),
        ("ModeID", Global::Str(MODES[mode].into())),
        // +0x18 is set only by the career branches (`GAMES`).
        ("Game", Global::Str(GAMES[game].into())),
        ("GameID", Global::Str(GAMES[game].into())),
    ];
    let (mut racetype, mut id, mut name) = (Global::Str(String::new()), None, Global::Str(String::new()));
    if let Some(r) = race {
        // Laps: the `.loc` entry's (0 when the race is not listed; DAT_00619D84's override is 0 offline).
        let laps = r.listed.map_or(0, |(_, l)| l);
        if let Some((n, _)) = r.listed {
            name = text(&format!("CM_{n}"), 0x80);
        }
        id = racetype_id(r.race_type, laps);
        racetype = racetype_key(r.race_type, laps).map_or(Global::Str(String::new()), |k| text(k, 0x40));
    }
    out.push(("Racetype", racetype));
    if let Some(id) = id {
        out.push(("RacetypeID", Global::Str(id.into())));
    }
    out.push(("NameOfRace", name));
    out.push(("NameOfGarage", Global::Str(String::new())));
    let d = CareerTexts { event: 1, events: 1, ..Default::default() };
    let c = career.unwrap_or(&d);
    // A missing string-table key leaves the field empty.
    let look = |k: &str| Global::Str(if k.is_empty() { String::new() } else { field(strings.lookup(k).unwrap_or(""), 0x40) });
    out.push(("RewardType", Global::Str(REWARD_TYPES[c.reward.min(3)].into())));
    out.push(("RewardValue", Global::Str(c.prize.filter(|&p| 1.0 < p).map(|p| money(p as i32)).unwrap_or_default())));
    out.push(("CurrentEvent", Global::Int(c.event)));
    out.push(("NumberOfEvent", Global::Int(c.events)));
    out.push(("HookmanName", look(&c.hookman)));
    out.push(("TournamentName", look(&c.tournament)));
    out.push(("Class", Global::Str(c.class.clone())));
    out.push(("ClassClubName", if c.class_club.is_empty() { Global::Str(String::new()) } else { look(&c.class_club) }));
    out.push(("MyMoney", Global::Str(money(start_money))));
    out
}

/// A new profile's money: the profile constructor FUN_004C5B78 sets money +0xAC0 = 0 and `MoneyAtCareerStart` +0xAC4
/// = 30000, loads `tune/progress/tune.knowledgebase` into it (FUN_0055F498 "tune" → FUN_004C96A8: `MoneyAtCareerStart`
/// s32, 22000 on the disc), then the career reset FUN_004C6538 (also a new career, FUN_004BF768) copies +0xAC4 into
/// +0xAC0.
pub fn career_start_money(tune_dir: &std::path::Path) -> i32 {
    mc3_assets::tune::Tune::load(tune_dir.join("progress").join("tune.knowledgebase")).map_or(30000, |t| t.i32("MoneyAtCareerStart", 30000))
}

/// FUN_003240B0: `$` and the amount with `,` between thousands. The middle group's padding tests the low group
/// (`00` when the low group is under 10, else `0`, for a middle group under 100), as the game does.
pub fn money(n: i32) -> String {
    let (lo, mid) = (n % 1000, (n / 1000) % 1000);
    let mid_text = if mid >= 100 {
        mid.to_string()
    } else if lo < 10 {
        format!("00{mid}")
    } else {
        format!("0{mid}")
    };
    if n < 1000 {
        format!("${n}")
    } else if n < 1_000_000 {
        format!("${mid},{lo:03}")
    } else {
        format!("${},{mid_text},{lo:03}", n / 1_000_000)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Global {
    Str(String),
    Int(i32),
}

/// The arcade pack's number: `rand() % 5 + 1` on the game's shared seed (DAT_006D5558).
pub fn arcade_pack(letter: &str, rand: &mut crate::sound::GameRand) -> String {
    format!("loadscreen_arcade_{letter}{:02}", rand.next() % 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn racetype_tables() {
        assert_eq!(racetype_id(21, 1), Some("autocross"));
        assert_eq!(racetype_id(7, 1), Some("ordered"));
        assert_eq!(racetype_id(8, 3), Some("circuit"));
        assert_eq!(racetype_id(3, 1), None);
        assert_eq!(racetype_key(7, 1), Some("HM_Ordered"));
        assert_eq!(racetype_key(7, 0), Some("HM_Circuit"));
        assert_eq!(racetype_key(2, 1), None);
    }

    #[test]
    fn a_new_profile_starts_with_the_knowledgebase_money() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        if dir.join("progress").join("tune.knowledgebase").exists() {
            assert_eq!(career_start_money(&dir), 22000);
        }
        assert_eq!(career_start_money(std::path::Path::new("no/such/dir")), 30000);
    }

    #[test]
    fn money_groups_thousands() {
        assert_eq!(money(0), "$0");
        assert_eq!(money(45_007), "$45,007");
        assert_eq!(money(1_002_030), "$1,02,030");
        assert_eq!(money(1_002_003), "$1,002,003");
    }

    #[test]
    fn field_cuts_to_size() {
        assert_eq!(field("San Diego", 0x14), "San Diego");
        assert_eq!(field("abcdefghijklmnopqrstuvwxyz", 0x14).len(), 19);
    }

    #[test]
    fn arcade_pick_is_one_to_five() {
        let mut r = crate::sound::GameRand::new(1);
        for _ in 0..50 {
            let n: u32 = arcade_pack("a", &mut r)[19..].parse().unwrap();
            assert!((1..=5).contains(&n));
        }
    }

    #[test]
    fn career_packs() {
        let mut r = crate::sound::GameRand::new(1);
        let (f, g) = career_pack(&CareerRace::Filler, "s", &mut r);
        assert!(f.starts_with("loadscreen_career_filler_s") && f.len() == "loadscreen_career_filler_s01".len() && g == 0, "{f}");
        assert_eq!(career_pack(&CareerRace::Class(4), "a", &mut r), ("loadscreen_career_class_muscle1".into(), 3));
        assert_eq!(career_pack(&CareerRace::Task("Tournament".into(), "sdbalboa".into()), "s", &mut r), ("loadscreen_career_tournament_sdbalboa".into(), 2));
        assert_eq!(career_pack(&CareerRace::Task("TokyoTournament".into(), "tktunerclub".into()), "t", &mut r), ("loadscreen_career_tokyo_tktunerclub".into(), 2));
        assert_eq!(career_pack(&CareerRace::Hookman("Culture_1_part_1".into()), "s", &mut r), ("loadscreen_career_culture_1_part_1".into(), 1));
        assert_eq!(career_pack(&CareerRace::Task("CareerStart".into(), "CareerStart".into()), "s", &mut r).1, 0);
    }

    #[test]
    fn career_texts_go_to_their_globals() {
        let strings = Strings::default();
        let t = CareerTexts { reward: 1, prize: Some(1500.0), event: 2, events: 3, class: "muscle".into(), ..Default::default() };
        let g = globals(&strings, CAREER, 1, "sd", None, Some(&t), 0);
        let get = |k: &str| g.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
        assert_eq!(get("ModeID"), Some(Global::Str("career".into())));
        assert_eq!(get("GameID"), Some(Global::Str("hookman".into())));
        assert_eq!(get("RewardType"), Some(Global::Str("cash".into())));
        assert_eq!(get("RewardValue"), Some(Global::Str("$1,500".into())));
        assert_eq!((get("CurrentEvent"), get("NumberOfEvent")), (Some(Global::Int(2)), Some(Global::Int(3))));
        assert_eq!(get("Class"), Some(Global::Str("muscle".into())));
        let d = globals(&strings, ARCADE, 0, "sd", None, None, 0);
        assert_eq!(d.iter().find(|(n, _)| *n == "RewardValue").map(|(_, v)| v.clone()), Some(Global::Str(String::new())));
    }
}

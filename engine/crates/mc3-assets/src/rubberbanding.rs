//! `tune/progress/definitions.rubberbanding` (progress.md "Block files"; FUN_004D01F8 → FUN_004D02A0): the
//! difficulty presets for the AI racers' rubber band, per flow (`MainFlow`, `SideQuests`, `FillerRaces`,
//! `FollowAndRaceToStart`, the table 0x619E28), each a list of 0x6C-byte records keyed by career order and sorted by
//! it (FUN_005DD7E0 / FUN_005DE088 with the comparator FUN_004D09B0). The lookup FUN_004CFE50 interpolates between
//! the two records around a key (opponent-ai.md "Difficulty presets").

/// The four flows in file order (the table 0x619E28).
pub const FLOWS: [&str; 4] = ["MainFlow", "SideQuests", "FillerRaces", "FollowAndRaceToStart"];

/// One set's values (record +0x04..+0x6C). The defaults are FUN_004D0900's (DAT_00662828..DAT_00662848; the offset
/// tables 0); a key the set leaves out keeps its default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    /// +0x04 `ThrottleLimit` (default 1).
    pub throttle_limit: f32,
    /// +0x08 `MinSpeed`, read in mph and stored × 0.44704 (default 223.69).
    pub min_speed: f32,
    /// +0x0C / +0x10 / +0x14 `MinDist` / `MaxDist` / `MinThrottle` (10000 / 11000 / 0.7).
    pub min_dist: f32,
    pub max_dist: f32,
    pub min_throttle: f32,
    /// +0x18 / +0x1C / +0x20 `BehindMinDist` / `BehindMaxDist` / `BehindMaxThrottle` (10000 / 11000 / 1).
    pub behind_min_dist: f32,
    pub behind_max_dist: f32,
    pub behind_max_throttle: f32,
    /// +0x24 / +0x28 `OutsideTrafficThresholdSpeed` / `OutsideTrafficPenalty` (1 / 1).
    pub outside_traffic_speed: f32,
    pub outside_traffic_penalty: f32,
    /// +0x2C `AheadDistOffsets` (the race's +0x744 table) and +0x4C `BehindDistOffsets` (+0x764), up to 8 each.
    pub ahead: [f32; 8],
    pub behind: [f32; 8],
}

impl Default for Preset {
    fn default() -> Self {
        Preset {
            throttle_limit: 1.0,
            min_speed: 223.69,
            min_dist: 10000.0,
            max_dist: 11000.0,
            min_throttle: 0.7,
            behind_min_dist: 10000.0,
            behind_max_dist: 11000.0,
            behind_max_throttle: 1.0,
            outside_traffic_speed: 1.0,
            outside_traffic_penalty: 1.0,
            ahead: [0.0; 8],
            behind: [0.0; 8],
        }
    }
}

impl Preset {
    /// The ten scalars in record order (+0x04..+0x28).
    fn scalars(&self) -> [f32; 10] {
        [
            self.throttle_limit,
            self.min_speed,
            self.min_dist,
            self.max_dist,
            self.min_throttle,
            self.behind_min_dist,
            self.behind_max_dist,
            self.behind_max_throttle,
            self.outside_traffic_speed,
            self.outside_traffic_penalty,
        ]
    }

    fn from_scalars(s: [f32; 10], ahead: [f32; 8], behind: [f32; 8]) -> Preset {
        Preset {
            throttle_limit: s[0],
            min_speed: s[1],
            min_dist: s[2],
            max_dist: s[3],
            min_throttle: s[4],
            behind_min_dist: s[5],
            behind_max_dist: s[6],
            behind_max_throttle: s[7],
            outside_traffic_speed: s[8],
            outside_traffic_penalty: s[9],
            ahead,
            behind,
        }
    }
}

/// The presets of the four flows, each sorted by career order.
#[derive(Clone, Debug, Default)]
pub struct RubberBanding {
    pub flows: [Vec<(u8, Preset)>; 4],
}

impl RubberBanding {
    /// FUN_004D02A0. Blocks other than the four flows are skipped; inside a flow only `Set` blocks count. The keys of a
    /// `RubberBand` are optional but read in their fixed order (FUN_00434160 tests the next token only).
    pub fn parse(text: &str) -> RubberBanding {
        let tokens: Vec<&str> = text
            .lines()
            .map(|l| l.split(';').next().unwrap_or(""))
            .flat_map(|l| l.split_whitespace())
            .collect();
        let mut out = RubberBanding::default();
        let mut i = 0;
        let num = |t: Option<&&str>| t.and_then(|t| t.parse::<f32>().ok()).unwrap_or(0.0);
        while i < tokens.len() {
            let name = tokens[i];
            i += 1;
            let Some(flow) = FLOWS.iter().position(|f| f.eq_ignore_ascii_case(name)) else { continue };
            // `{`, then the sets until the closing `}`.
            if tokens.get(i) != Some(&"{") {
                continue;
            }
            i += 1;
            while i < tokens.len() && tokens[i] != "}" {
                if !tokens[i].eq_ignore_ascii_case("Set") {
                    i += 1;
                    continue;
                }
                // Set { CareerOrder n RubberBand { … } }
                i += 2;
                if !tokens.get(i).is_some_and(|t| t.eq_ignore_ascii_case("CareerOrder")) {
                    break;
                }
                let key = num(tokens.get(i + 1)) as i32 as u8;
                i += 2;
                // `RubberBand {`
                i += 2;
                let mut p = Preset::default();
                let mut ahead = None;
                let mut behind = None;
                let take = |k: &str, i: &mut usize| -> bool {
                    if tokens.get(*i).is_some_and(|t| t.eq_ignore_ascii_case(k)) {
                        *i += 1;
                        true
                    } else {
                        false
                    }
                };
                macro_rules! field {
                    ($k:literal, $f:expr) => {
                        if take($k, &mut i) {
                            $f = num(tokens.get(i));
                            i += 1;
                        }
                    };
                }
                field!("ThrottleLimit", p.throttle_limit);
                field!("MinDist", p.min_dist);
                field!("MaxDist", p.max_dist);
                field!("MinThrottle", p.min_throttle);
                field!("BehindMaxThrottle", p.behind_max_throttle);
                if take("MinSpeed", &mut i) {
                    p.min_speed = num(tokens.get(i)) * 0.44704;
                    i += 1;
                }
                field!("BehindMinDist", p.behind_min_dist);
                field!("BehindMaxDist", p.behind_max_dist);
                for (k, slot) in [("AheadDistOffsets", &mut ahead), ("BehindDistOffsets", &mut behind)] {
                    if take(k, &mut i) {
                        i += 1;
                        let mut t = [0.0; 8];
                        let mut n = 0;
                        while n < 8 && tokens.get(i).is_some_and(|t| *t != "}") {
                            t[n] = num(tokens.get(i));
                            n += 1;
                            i += 1;
                        }
                        // The closing brace.
                        i += 1;
                        *slot = Some(t);
                    }
                }
                field!("OutsideTrafficThresholdSpeed", p.outside_traffic_speed);
                field!("OutsideTrafficPenalty", p.outside_traffic_penalty);
                p.ahead = ahead.unwrap_or_default();
                p.behind = behind.unwrap_or_default();
                // The `RubberBand` and `Set` closing braces.
                while i < tokens.len() && tokens[i] != "}" {
                    i += 1;
                }
                i += 2;
                out.flows[flow].push((key, p));
            }
            i += 1;
        }
        for f in &mut out.flows {
            f.sort_by_key(|(k, _)| *k);
        }
        out
    }

    /// FUN_004CFE50(flow, key): `None` for an empty flow; the first record at or before the first key, the last past
    /// the last; otherwise the lower bound b (the first record whose key is not below `key`) and its predecessor a,
    /// blended by (key − a) / (b − a) (every scalar and both offset tables).
    pub fn lookup(&self, flow: usize, key: i32) -> Option<Preset> {
        let list = self.flows.get(flow)?;
        if list.is_empty() {
            return None;
        }
        let at = list.partition_point(|(k, _)| (*k as i32) < key);
        if at == list.len() {
            return Some(list[at - 1].1);
        }
        if at == 0 {
            return Some(list[0].1);
        }
        let ((ka, a), (kb, b)) = (&list[at - 1], &list[at]);
        let f = (key - *ka as i32) as f32 / (*kb as i32 - *ka as i32) as f32;
        let mix = |x: f32, y: f32| x + (y - x) * f;
        let (sa, sb) = (a.scalars(), b.scalars());
        let s = std::array::from_fn(|i| mix(sa[i], sb[i]));
        Some(Preset::from_scalars(s, std::array::from_fn(|i| mix(a.ahead[i], b.ahead[i])), std::array::from_fn(|i| mix(a.behind[i], b.behind[i]))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "
; comment { Set }
MainFlow
{
\tSet
\t{
\t\tCareerOrder\t1
\t\tRubberBand
\t\t{
\t\t\tThrottleLimit 0.75
\t\t\tMinDist 20
\t\t\tMinSpeed 60
\t\t\tAheadDistOffsets
\t\t\t{
\t\t\t\t0
\t\t\t\t25
\t\t\t}
\t\t\tOutsideTrafficPenalty 0.5
\t\t}
\t}
\tSet { CareerOrder 30 RubberBand { ThrottleLimit 0.85 MinDist 40 MinSpeed 70 AheadDistOffsets { 0 75 } } }
}
FillerRaces
{
\tSet { CareerOrder 5 RubberBand { ThrottleLimit 0.9 } }
}
";

    #[test]
    fn sets_parse_in_key_order_with_defaults() {
        let r = RubberBanding::parse(SAMPLE);
        assert_eq!(r.flows[0].len(), 2);
        let (k, p) = r.flows[0][0];
        assert_eq!(k, 1);
        assert_eq!(p.throttle_limit, 0.75);
        assert_eq!(p.min_dist, 20.0);
        assert_eq!(p.max_dist, 11000.0);
        assert!((p.min_speed - 60.0 * 0.44704).abs() < 1e-4);
        assert_eq!(p.ahead[..3], [0.0, 25.0, 0.0]);
        assert_eq!(p.outside_traffic_penalty, 0.5);
        assert_eq!(r.flows[2], vec![(5, Preset { throttle_limit: 0.9, ..Preset::default() })]);
        assert!(r.flows[1].is_empty() && r.flows[3].is_empty());
    }

    #[test]
    fn shipped_file_has_sets_in_every_flow() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/progress/definitions.rubberbanding");
        let Ok(text) = crate::fs::read_to_string(&path) else { return };
        let r = RubberBanding::parse(&text);
        assert_eq!(r.flows.iter().map(Vec::len).sum::<usize>(), 10);
        assert!(r.flows.iter().all(|f| !f.is_empty()));
        // FillerRaces: career orders 1 and 200.
        let filler: Vec<u8> = r.flows[2].iter().map(|(k, _)| *k).collect();
        assert_eq!(filler, [1, 200]);
        let p = r.lookup(2, 1).unwrap();
        assert_eq!((p.throttle_limit, p.min_dist, p.max_dist, p.behind_min_dist, p.behind_max_dist), (0.75, 20.0, 65.0, 5.0, 15.0));
        assert_eq!(p.ahead, [0.0, 25.0, 75.0, 150.0, 240.0, 340.0, 440.0, 540.0]);
        assert_eq!(p.behind[2], 40.0);
        assert!((p.min_speed - 60.0 * 0.44704).abs() < 1e-4);
        assert_eq!((p.outside_traffic_speed, p.outside_traffic_penalty), (0.75, 0.75));
    }

    #[test]
    fn lookup_clamps_at_the_ends_and_blends_between() {
        let r = RubberBanding::parse(SAMPLE);
        assert_eq!(r.lookup(0, 0).unwrap().throttle_limit, 0.75);
        assert_eq!(r.lookup(0, 200).unwrap().throttle_limit, 0.85);
        let mid = r.lookup(0, 15).unwrap();
        let f = 14.0 / 29.0;
        assert!((mid.min_dist - (20.0 + 20.0 * f)).abs() < 1e-4);
        assert!((mid.ahead[1] - (25.0 + 50.0 * f)).abs() < 1e-4);
        assert_eq!(r.lookup(0, 30).unwrap().min_dist, 40.0);
        assert!(r.lookup(1, 3).is_none());
    }
}

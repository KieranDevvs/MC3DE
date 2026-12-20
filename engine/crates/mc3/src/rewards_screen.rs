//! MenuRewards (front-end screen 4, constructor FUN_0035E2A0, vtable 0x62A738; frontend.md "Rewards screen"): after
//! a career race, the race's title, place, prize and the money (`reward01_<lang>.swf`), then a page per individual
//! reward found (`reward_<name>.swf` with its message), each left with cross (the movies' Enter key condition sets
//! `_global.ready`).

use crate::flash::{Player, Value};
use crate::strings::{printf, Arg};

/// The screen's layout (FUN_0035F4D8: `tune/menurewards.txt`): `width` +0x128 (300), `posX` / `posY` +0x12C / +0x130
/// (0), `nextPosX` / `nextPosY` +0x134 / +0x138 (0), `height n` +0x140 + 4n for n < 3 (330, 340, 350). `numOptions`
/// and `lineHeight` take one number and are dropped; any other key skips its line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub width: i32,
    pub pos: (i32, i32),
    pub next: (i32, i32),
    pub heights: [i32; 3],
}

impl Default for Look {
    fn default() -> Look {
        Look { width: 300, pos: (0, 0), next: (0, 0), heights: [330, 340, 350] }
    }
}

impl Look {
    pub fn parse(text: &str) -> Look {
        let mut l = Look::default();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            let (Some(key), Some(a)) = (w.next(), w.next().and_then(|v| v.parse::<i32>().ok())) else { continue };
            match key {
                "posX" => l.pos.0 = a,
                "posY" => l.pos.1 = a,
                "nextPosX" => l.next.0 = a,
                "nextPosY" => l.next.1 = a,
                "width" => l.width = a,
                "height" => {
                    if let (Ok(n), Some(v)) = (usize::try_from(a), w.next().and_then(|v| v.parse::<i32>().ok())) {
                        if n < 3 {
                            l.heights[n] = v;
                        }
                    }
                }
                _ => {}
            }
        }
        l
    }
}

/// A reward's page: the movie `reward_<name>` (item +0x10) and its message (+0x26D): the item's string (+0x0C), or
/// when it was paid as money (the paid flags +0x9C) `$%d %s` with its `CashValue` (+0x18) and `instead of vehicle`.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub name: String,
    pub message: String,
}

impl Page {
    /// A found item's page: its movie is named by the `UnlockingId`, as only vehicles carry an `Item` name (+0x08).
    pub fn of(item: &crate::career::RewardItem, paid: bool, text: &dyn Fn(&str) -> String) -> Page {
        Page::new(&item.unlock, &item.string_id, paid.then_some(item.cash), text)
    }

    pub fn new(name: &str, string_id: &str, paid: Option<i32>, text: &dyn Fn(&str) -> String) -> Page {
        let message = match paid {
            Some(cash) => printf("$%d %s", &[Arg::D(cash), Arg::S(&text("instead of vehicle"))]),
            None => text(string_id),
        };
        Page { name: name.to_string(), message: message.chars().take(0x81).collect() }
    }
}

/// What the screen asks of its owner after an update.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Nothing.
    None,
    /// Load `<flash>/<name>.pck` as the screen's movie (+0x120) with `highlightOff` 1 (FUN_00320698, then
    /// FUN_003206C0 / FUN_00320C10 / FUN_003211B8 start and show it).
    Load(String),
    /// The page's globals went in: play `kAudSfx_ScreenAppear` (`common.txt` entry 43, the object +0x124 built from
    /// DAT_006B50C0 +0xAC: `UI_SCREEN_APPEAR` in the HUD bank; vt+0x20 stops it, vt+0x10 plays it).
    Appear,
    /// The last page was left: FUN_0035F478 deactivates the screen and sets race state 10.
    Done,
}

/// The screen's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub look: Look,
    /// The rewards object's race result (DAT_00619E00 +0x14): the title +0xB0, the rank +0x15C, the prize +0xAC; and
    /// the money (+0x0C → +0xAC0).
    pub title: String,
    pub rank: i32,
    pub prize: i32,
    pub money: i32,
    pub pages: Vec<Page>,
    /// +0x13C: pages shown (the page index past the summary).
    pub page: usize,
    /// +0x150: frames left feeding the globals (5 at each page).
    pub countdown: i32,
    /// +0x2EF: `initGlobals` sent.
    pub sent: bool,
    /// +0x26D: the shown page's message.
    pub message: String,
}

impl Screen {
    pub fn new(look: Look, title: String, rank: i32, prize: i32, money: i32, pages: Vec<Page>) -> Screen {
        Screen { look, title, rank, prize, money, pages, page: 0, countdown: 5, sent: false, message: String::new() }
    }

    /// The activation FUN_0035E568's movie (`reward01_%s` with the language, FUN_002BDCB8(DAT_00619AF8)) and its
    /// globals on the front-end movie: `highlightOff` 1, `transition` 1.
    pub fn first_movie(lang: &str) -> String {
        format!("reward01_{lang}")
    }

    /// FUN_0035ED88 (vt+0xE4): on the summary the movie's `screenTitle`, `finalPosition`, `reward` (`rw_prz_mny` with
    /// the prize), `total` (`rw_total_mny` with the money) and the page count (FUN_0035F148, +0x14C; the message
    /// cleared); past it the page's `message`.
    pub fn items(&self, text: &dyn Fn(&str) -> String) -> Vec<(&'static str, Value)> {
        if self.page == 0 {
            vec![
                ("screenTitle", Value::Str(self.title.clone())),
                ("finalPosition", Value::Int(self.rank)),
                ("reward", Value::Str(printf(&text("rw_prz_mny"), &[Arg::D(self.prize)]))),
                ("total", Value::Str(printf(&text("rw_total_mny"), &[Arg::D(self.money)]))),
            ]
        } else {
            vec![("message", Value::Str(self.message.clone()))]
        }
    }

    /// The front-end movie's globals in the countdown (FUN_0035E9F8): `transition` 1; on the summary
    /// `targetMenuHeight` = height 0 and `offSetX` / `offSetY` = `posX` / `posY`, past it the movie's `FlashHeight`
    /// (height 1 when 0) and `nextPosX` / `nextPosY`; `targetMenuWidth` = (width + 30) · 640 / the frame width
    /// (DAT_0070E510, 512), `showMenus` 1, `menuOn` 1. The heading `RewardsScreen` goes in first (FUN_00346FD8).
    pub fn front_globals(&self, flash_height: i32) -> Vec<(&'static str, Value)> {
        let (height, (x, y)) = if self.page == 0 {
            (self.look.heights[0], self.look.pos)
        } else {
            (if flash_height == 0 { self.look.heights[1] } else { flash_height }, self.look.next)
        };
        vec![
            ("transition", Value::Int(1)),
            ("targetMenuHeight", Value::Int(height)),
            ("offSetX", Value::Int(x)),
            ("offSetY", Value::Int(y)),
            ("targetMenuWidth", Value::Int((self.look.width + 30) * 640 / crate::hud::FRAME_W as i32)),
            ("showMenus", Value::Int(1)),
            ("menuOn", Value::Int(1)),
        ]
    }

    /// FUN_0035F188: the next page, or `Done` past the last. A page: `initGlobals` 0 on the old movie, 5 frames of
    /// globals, the message (+0x26D) and the movie `reward_<name>`.
    pub fn next_page(&mut self) -> Ask {
        if self.page == self.pages.len() {
            return Ask::Done;
        }
        self.sent = false;
        self.countdown = 5;
        let p = &self.pages[self.page];
        self.message = p.message.clone();
        let name = format!("reward_{}", p.name);
        self.page += 1;
        Ask::Load(name)
    }

    /// The update FUN_0035E9F8 (front end in state 4) before the movie's own step: `ready` 1 on the movie turns the
    /// page; with the movie loaded, the countdown feeds the items and the front-end movie's globals (`front`, given
    /// the movie's `FlashHeight`), then `initGlobals` 1 goes to the movie once and the appear sound plays.
    pub fn update(&mut self, movie: Option<&mut Player>, front: Option<&mut Player>, text: &dyn Fn(&str) -> String) -> Ask {
        // PC only: a movie that is missing or failed is passed over, as its cross could never come.
        let Some(movie) = movie else { return self.next_page() };
        if movie.get_global("ready").int() == 1 {
            let ask = self.next_page();
            if matches!(ask, Ask::Load(_)) {
                movie.set_global("initGlobals", Value::Int(0));
            }
            return ask;
        }
        if 1 <= self.countdown {
            self.countdown -= 1;
            for (k, v) in self.items(text) {
                movie.set_global(k, v);
            }
            if let Some(f) = front {
                f.set_global("sectionName", Value::Str(text("RewardsScreen")));
                let height = movie.get_global("FlashHeight").int();
                for (k, v) in self.front_globals(height) {
                    f.set_global(k, v);
                }
            }
            Ask::None
        } else if !self.sent {
            movie.set_global("initGlobals", Value::Int(1));
            self.sent = true;
            Ask::Appear
        } else {
            Ask::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_layout_parses() {
        let text = "posX 212\nposY 140\nnextPosX 234\nnextPosY 140\nwidth 512\nnumOptions 3\nheight 0 156\nheight 1 75\nheight 2 75\nht 1 48\nheight 1 75\nlineHeight 2 48\nheight 2 75";
        let l = Look::parse(text);
        assert_eq!(l, Look { width: 512, pos: (212, 140), next: (234, 140), heights: [156, 75, 75] });
        let s = Screen::new(l, String::new(), 1, 500, 1500, Vec::new());
        let g = s.front_globals(0);
        assert!(g.iter().any(|(k, v)| *k == "targetMenuWidth" && v.int() == 677));
        assert!(g.iter().any(|(k, v)| *k == "targetMenuHeight" && v.int() == 156));
    }

    #[test]
    fn pages_follow_the_summary_then_finish() {
        let text = |id: &str| match id {
            "instead of vehicle" => "Instead of vehicle".to_string(),
            "rw_prz_mny" => "Prize Money $%d".to_string(),
            o => o.to_string(),
        };
        let pages = vec![Page::new("rims0", "RW_rims0", None, &text), Page::new("vp_skully_01", "RW_skully", Some(20000), &text)];
        assert_eq!(pages[1].message, "$20000 Instead of vehicle");
        let mut s = Screen::new(Look::default(), "T".into(), 2, 300, 1000, pages);
        assert!(s.items(&text).iter().any(|(k, v)| *k == "reward" && v.text() == "Prize Money $300"));
        assert_eq!(s.next_page(), Ask::Load("reward_rims0".into()));
        assert_eq!((s.page, s.countdown, s.message.as_str()), (1, 5, "RW_rims0"));
        assert_eq!(s.next_page(), Ask::Load("reward_vp_skully_01".into()));
        assert_eq!(s.next_page(), Ask::Done);
    }

    #[test]
    fn a_part_reward_has_its_unlocking_id_movie_and_a_missing_movie_is_passed() {
        let text = |id: &str| id.to_string();
        let item = crate::career::RewardItem { string_id: "Part_Text".into(), unlock: "Part0".into(), subtype: 2, ..Default::default() };
        let mut s = Screen::new(Look::default(), String::new(), 1, 0, 0, vec![Page::of(&item, false, &text)]);
        assert_eq!(s.update(None, None, &text), Ask::Load("reward_Part0".into()));
        assert_eq!(s.message, "Part_Text");
        assert_eq!(s.update(None, None, &text), Ask::Done);
    }
}

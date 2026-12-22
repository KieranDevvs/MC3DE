//! The career's Tournament task (X-13; progress.md "Task scripts" and "Tournament task"): the `Tournament` and
//! `TokyoTournament` task scripts (`tune/progress/taskdata/tournament.*`, `tokyotournament.*`; body reader
//! FUN_004A9A40) and the task's series state (vtable 0x6338E8, constructor FUN_004A7008): the movie / race
//! sequence +0x10, the opponents' standings +0x48, the player's points +0xDC and the result handling of
//! FUN_004A8948 / FUN_004A87E8.

/// The script reader's words: whitespace separated, `;` to the end of the line a comment.
pub(crate) struct Words<'a> {
    words: std::iter::Peekable<std::vec::IntoIter<&'a str>>,
}

impl<'a> Words<'a> {
    pub(crate) fn new(text: &'a str) -> Words<'a> {
        let w: Vec<&str> = text.lines().map(|l| l.split(';').next().unwrap_or("")).flat_map(str::split_whitespace).collect();
        Words { words: w.into_iter().peekable() }
    }

    /// vt+0x0C: the next word ("" at the end).
    pub(crate) fn word(&mut self) -> &'a str {
        self.words.next().unwrap_or("")
    }

    /// FUN_00434160(key, 1): the next word when it is `key` (case ignored, FUN_00432850), consumed; else left.
    pub(crate) fn optional(&mut self, key: &str) -> bool {
        if self.words.peek().is_some_and(|w| w.eq_ignore_ascii_case(key)) {
            self.words.next();
            true
        } else {
            false
        }
    }

    /// FUN_00434160(key, 0): whether the next word is `key`, left unread.
    pub(crate) fn is(&mut self, key: &str) -> bool {
        self.words.peek().is_some_and(|w| w.eq_ignore_ascii_case(key))
    }

    /// vt+0x54(key): the key word, then its integer.
    pub(crate) fn keyed_int(&mut self) -> i32 {
        self.word();
        crate::career::atoi(self.word())
    }
}

/// One step of a `MovieRaceSequence` (FUN_004AC9A0; 8-byte entries: the name, +4 1 for a movie, +6 the race
/// record's handle).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub movie: bool,
    pub name: String,
}

/// FUN_004AC9A0: `NumItems n`, then per entry `Movie <name>` or `Race <name>` (another word hangs the game, so the
/// port stops reading there).
pub(crate) fn sequence(w: &mut Words) -> Vec<Entry> {
    let n = w.keyed_int().max(0);
    let mut out = Vec::new();
    for _ in 0..n {
        let movie = if w.optional("Movie") {
            true
        } else if w.optional("Race") {
            false
        } else {
            break;
        };
        out.push(Entry { movie, name: w.word().to_string() });
    }
    out
}

/// The tutorial movies a tournament's sequence may open with (strings 0x6685D8 / 0x6685C0), shown only once: the
/// knowledge base's flags +0xC90 / +0xC8F.
pub const TOURNAMENT_TUTORIAL: &str = "Tutorial/Ttourna";
pub const AUTOCROSS_TUTORIAL: &str = "Tutorial/Tautocro";

/// A Tournament / TokyoTournament script (FUN_004A9A40).
#[derive(Clone, Debug, PartialEq)]
pub struct TournamentDef {
    /// `NameShort` +0x20, `NameLong` +0x24 (default the short name), `Description` +0x28 (string-table keys).
    pub name_short: String,
    pub name_long: String,
    pub description: String,
    /// `[Image]` +0x30, `[AudioAnnounce]` +0x2C.
    pub image: Option<String>,
    pub audio: Option<String>,
    /// `[Prize]` +0x34 (f32; 0 when absent: no prize).
    pub prize: f32,
    /// `[Reward]` +0x3C, `[Reward2]` +0x40 (string-table keys of the won item).
    pub reward: Option<String>,
    pub reward2: Option<String>,
    /// `[PerformanceGroup]` +0xF8 (FUN_004B2A20; absent or unknown 4 = any) and `[VehicleClass]` +0xFC
    /// (FUN_004B29B0; absent or unknown 11 = any): the player's car must match to start it (FUN_004A7400).
    pub group: i32,
    pub class: i32,
    /// `Opponents`: the opponents' string-table names (count u8 +0x44).
    pub opponents: Vec<String>,
    /// `MovieRaceSequence` (+0x10).
    pub sequence: Vec<Entry>,
    /// `[EndingMovieIfLost]` +0x74, `[EndingMovieIfWon]` +0x70.
    pub if_lost: Option<String>,
    pub if_won: Option<String>,
    /// `Points`: the points for finishing first, second, … (from +0x4C).
    pub points: Vec<i32>,
}

/// Group / class meaning "any" (FUN_004A9A40's defaults for an unknown name).
pub const ANY_GROUP: i32 = 4;
pub const ANY_CLASS: i32 = 11;

impl TournamentDef {
    /// FUN_004D17C0's header `<Type>.<Instance>` and `{`, then FUN_004A9A40. The reader's expected words
    /// (FUN_00434058 / FUN_00434010) are consumed without a check.
    pub fn parse(text: &str) -> TournamentDef {
        let mut w = Words::new(text);
        w.word(); // <Type>.<Instance>
        w.word(); // {
        w.word(); // NameShort
        let name_short = w.word().to_string();
        let name_long = if w.optional("NameLong") { w.word().to_string() } else { name_short.clone() };
        w.word(); // Description
        let description = w.word().to_string();
        let opt = |w: &mut Words, key: &str| if w.optional(key) { Some(w.word().to_string()) } else { None };
        let image = opt(&mut w, "Image");
        let audio = opt(&mut w, "AudioAnnounce");
        let prize = if w.optional("Prize") { w.word().parse::<f32>().unwrap_or(0.0) } else { 0.0 };
        let reward = opt(&mut w, "Reward");
        let reward2 = opt(&mut w, "Reward2");
        let group = opt(&mut w, "PerformanceGroup").map_or(ANY_GROUP, |g| match crate::career::Tables::group(&g) {
            -1 => ANY_GROUP,
            g => g,
        });
        let class = opt(&mut w, "VehicleClass").map_or(ANY_CLASS, |c| match crate::career::Tables::class(&c) {
            -1 => ANY_CLASS,
            c => c,
        });
        // FUN_004A9DB8.
        w.word(); // Opponents
        w.word(); // {
        let n = w.keyed_int().clamp(0, 255);
        let mut opponents = Vec::new();
        for _ in 0..n {
            w.word(); // Opponent
            w.word(); // {
            w.word(); // Name
            opponents.push(w.word().to_string());
            w.word(); // }
        }
        w.word(); // }
        w.word(); // MovieRaceSequence
        w.word(); // {
        let sequence = sequence(&mut w);
        w.word(); // }
        let if_lost = opt(&mut w, "EndingMovieIfLost");
        let if_won = opt(&mut w, "EndingMovieIfWon");
        // FUN_004A9F40: integers until `}` (strcmp).
        w.word(); // Points
        w.word(); // {
        let mut points = Vec::new();
        loop {
            match w.word() {
                "}" | "" => break,
                v => points.push(crate::career::atoi(v)),
            }
        }
        TournamentDef { name_short, name_long, description, image, audio, prize, reward, reward2, group, class, opponents, sequence, if_lost, if_won, points }
    }

    /// FUN_004ACBD8(seq, 0, n): the index of the n-th race entry.
    pub fn race_index(&self, n: usize) -> Option<usize> {
        self.sequence.iter().enumerate().filter(|(_, e)| !e.movie).nth(n).map(|(i, _)| i)
    }

    /// FUN_004ACB48(seq, 0): the number of races.
    pub fn race_count(&self) -> usize {
        self.sequence.iter().filter(|e| !e.movie).count()
    }

    fn points_for(&self, place: i32) -> i32 {
        usize::try_from(place - 1).ok().and_then(|i| self.points.get(i)).copied().unwrap_or(0)
    }
}

/// What the series does next (FUN_004A87E8, vt+0x2C after each step).
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The race to run (FUN_004C03B0 with its record; the knowledge base's racer count DAT_00619B14 +0x40 = the
    /// opponent count).
    Race(String),
    /// The movie to play (FUN_004C0540).
    Movie(String),
    /// The sequence is over and the player won with no `EndingMovieIfWon` (FUN_004A8CC0: the task is retired,
    /// FUN_004D16D0) or lost with no `EndingMovieIfLost` (FUN_004A8DF8: the task is dropped and reset).
    Won,
    Lost,
    /// Not started at the marker (+0xE4 clear): the series is reset (FUN_004A8D30; an active one also leaves,
    /// FUN_004D1708).
    Reset,
}

/// The knowledge base's tutorial flags the sequence skips by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// +0xC90: `Tutorial/Ttourna` seen.
    pub tournament: bool,
    /// +0xC8F: `Tutorial/Tautocro` seen.
    pub autocross: bool,
}

/// A tournament's series state.
#[derive(Clone, Debug)]
pub struct Tournament {
    pub def: TournamentDef,
    /// +0x0C: the active task (the one the player is in).
    pub active: bool,
    /// +0xE4: started at the marker.
    pub started: bool,
    /// +0xE0: the sequence index.
    pub index: usize,
    /// +0xDC / +0xD9: the player's points and whether this race's are counted.
    pub points: i32,
    pub scored: bool,
    /// +0x48 entries (+4 points, +8 counted this race), one per defined opponent; +0x45 how many race.
    pub opponents: Vec<(i32, bool)>,
    pub racing: usize,
    /// +0x38: the prize paid.
    pub paid: bool,
    /// Won and its ending done: the task is retired (FUN_004D16D0 removes it from the open tasks).
    pub retired: bool,
    /// +0xF0: the results menu's step in race state 8 (0 the music, 1 the race's results, 2 the standings, 3 done).
    pub menu_step: u8,
    /// +0xF5: the series' end handled at the standings (once past the last race).
    pub ended: bool,
}

/// A racer of a tournament's race as the task reads it (race vt+0x5C(i)): finished (+0), its place (+0x10), the
/// results time (+0x24 in autocross, else +0x0C) and its name (racer +0x58 vt+0x18).
#[derive(Clone, Debug, PartialEq)]
pub struct Racer {
    pub finished: bool,
    pub place: i32,
    pub time: f32,
    pub name: String,
}

/// A row of `TournamentResultsMenu` (FUN_004AAAF8): rank, name, time (negative: none), points; the player's row is
/// marked (+0x450[row], drawn (1, 0.68, 0, 1) by FUN_004AADB8).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub rank: i32,
    pub name: String,
    pub time: f32,
    pub points: i32,
    pub player: bool,
}

/// FUN_004AAAF8's time column: `%i:%02i:%02i` of the minutes, the whole seconds mod 60 and the hundredths, at most
/// 99:59:99; empty for a negative time.
pub fn time_text(t: f32) -> String {
    if t < 0.0 {
        return String::new();
    }
    let (mut m, mut s, mut c) = ((t / 60.0) as i32, (t as i32) % 60, ((t * 100.0) as i32) % 100);
    if 99 < m {
        (m, s, c) = (99, 59, 99);
    }
    format!("{m}:{s:02}:{c:02}")
}

impl Tournament {
    pub fn new(def: TournamentDef) -> Tournament {
        let n = def.opponents.len();
        let mut t = Tournament { def, active: false, started: false, index: 0, points: 0, scored: false, opponents: vec![(0, false); n], racing: 0, paid: false, retired: false, menu_step: 0, ended: false };
        t.reset_series();
        t.index = 0;
        t
    }

    /// FUN_004A8D70: back to the first race with no points.
    pub fn reset_series(&mut self) {
        self.index = self.def.race_index(0).unwrap_or(usize::MAX);
        self.scored = false;
        self.points = 0;
        self.paid = false;
        self.ended = false;
        self.menu_step = 0;
        self.opponents.iter_mut().for_each(|o| *o = (0, false));
    }

    /// FUN_004A8D30 (after FUN_004A9348 reopens the sequence's races): reset, index 0, the seen tutorials skipped,
    /// not started.
    pub fn restart(&mut self, seen: Seen) {
        self.reset_series();
        self.index = 0;
        self.skip_tutorials(seen);
        self.started = false;
    }

    /// FUN_004A8E60: while the current step is a tutorial movie already seen, step past it.
    pub fn skip_tutorials(&mut self, seen: Seen) {
        while let Some(e) = self.def.sequence.get(self.index).filter(|e| e.movie) {
            let skip = (e.name == TOURNAMENT_TUTORIAL && seen.tournament) || (e.name == AUTOCROSS_TUTORIAL && seen.autocross);
            if !skip {
                return;
            }
            self.index += 1;
        }
    }

    /// FUN_004A8AC0 (vt+0x38, a movie step done): a tutorial movie marks itself seen; the index steps on.
    pub fn movie_done(&mut self, seen: &mut Seen) {
        if self.def.sequence.len() <= self.index {
            return;
        }
        match self.def.sequence[self.index].name.as_str() {
            TOURNAMENT_TUTORIAL => seen.tournament = true,
            AUTOCROSS_TUTORIAL => seen.autocross = true,
            _ => {}
        }
        self.index += 1;
        self.skip_tutorials(*seen);
    }

    /// FUN_004A97B0: past the last race (`strict`) or at / past it.
    pub fn races_done(&self, strict: bool) -> bool {
        let last = self.def.race_count().checked_sub(1).and_then(|n| self.def.race_index(n));
        let last = last.map_or(-1, |i| i as i64);
        if strict { last < self.index as i64 } else { last <= self.index as i64 }
    }

    /// FUN_004A9710: the sequence is past its last race and no opponent has more points (a tie is the player's).
    pub fn won(&self) -> bool {
        self.races_done(true) && self.opponents[..self.racing.min(self.opponents.len())].iter().map(|o| o.0).max().unwrap_or(0) <= self.points
    }

    /// FUN_004A9828: the player's standing, 1 + the opponents with more points.
    pub fn standing(&self) -> i32 {
        1 + self.opponents[..self.racing.min(self.opponents.len())].iter().filter(|o| self.points < o.0).count() as i32
    }

    /// FUN_004A7400 at the start of a race: `racing` opponents take part (the racers past the player's), none has
    /// been counted and the results menu is at its first step. The game keeps the count in a byte (+0x45). The
    /// task has set the race's racer count to the defined opponents, so the limit here never takes effect.
    pub fn race_start(&mut self, racing: usize) {
        self.racing = (racing & 0xFF).min(self.opponents.len());
        self.opponents.iter_mut().for_each(|o| o.1 = false);
        self.scored = false;
        self.menu_step = 0;
    }

    /// FUN_004A9FE8's rows (`TournamentRaceResults`): for each place from 1 to the racing count + 1, the player when
    /// it is the player's place, else the first racing opponent finished at that place (FUN_004AA838; none ends the
    /// list), each with the points for the place (`Points[place − 1]`).
    pub fn race_rows(&self, player: &Racer, opponents: &[Racer]) -> Vec<Row> {
        let mut rows = Vec::new();
        let racing = &opponents[..self.racing.min(opponents.len())];
        for k in 1..=self.racing as i32 + 1 {
            let (r, me) = if k == player.place {
                (player, true)
            } else {
                match racing.iter().find(|o| o.finished && o.place == k) {
                    Some(o) => (o, false),
                    None => break,
                }
            };
            rows.push(Row { rank: k, name: r.name.clone(), time: r.time, points: self.def.points_for(k), player: me });
        }
        rows
    }

    /// FUN_004AA330's heading: `TournamentResults` when the race just run (the entry before the index) is the last,
    /// else `TournamentStandings`.
    pub fn standings_heading(&self) -> &'static str {
        let last = self.def.race_count().checked_sub(1).and_then(|n| self.def.race_index(n)).map_or(-1, |i| i as i64);
        if last == self.index as i64 - 1 { "TournamentResults" } else { "TournamentStandings" }
    }

    /// FUN_004AA330's rows: the player (+0xDC) and every defined opponent (+0x48 entries' +4) sorted by points, most
    /// first, ties kept in that order (a stable sort with FUN_005D1A60, b < a); the rank is the row's position, no
    /// time. `names[i]` is opponent i's racer name (vt+0x5C(i + 1)).
    pub fn standings_rows(&self, player: &str, names: &[String]) -> Vec<Row> {
        let mut e: Vec<(Option<usize>, i32)> = std::iter::once((None, self.points)).chain(self.opponents.iter().enumerate().map(|(i, o)| (Some(i), o.0))).collect();
        e.sort_by(|a, b| b.1.cmp(&a.1));
        e.into_iter()
            .enumerate()
            .map(|(k, (who, points))| Row {
                rank: k as i32 + 1,
                name: who.map_or_else(|| player.to_string(), |i| names.get(i).cloned().unwrap_or_default()),
                time: -1.0,
                points,
                player: who.is_none(),
            })
            .collect()
    }

    /// FUN_004A9420 (each frame of the race): a finished racer scores the points for its place, once. `player` and
    /// `opponents` are the places of the racers that have finished (racer +0 set, place +0x10).
    pub fn score_finishers(&mut self, player: Option<i32>, opponents: &[Option<i32>]) {
        if !self.scored && let Some(p) = player {
            self.points += self.def.points_for(p);
            self.scored = true;
        }
        for i in 0..self.racing {
            if !self.opponents[i].1 && let Some(Some(p)) = opponents.get(i) {
                self.opponents[i].0 += self.def.points_for(*p);
                self.opponents[i].1 = true;
            }
        }
    }

    /// FUN_004A96C0: the next place to give, 1 + the racers already counted.
    fn next_place(&self) -> i32 {
        1 + self.scored as i32 + self.opponents[..self.racing].iter().filter(|o| o.1).count() as i32
    }

    /// FUN_004A9570 (the race over): a player not yet counted takes the next place to give, and each opponent not
    /// yet counted scores by its race position p, one place lower when it was ahead of the player
    /// (`Points[p + (p < player position) - 1]`; with the player counted before, the player position is 1).
    pub fn score_rest(&mut self, player_position: i32, positions: &[i32]) {
        let mut ahead = 1;
        if !self.scored {
            ahead = player_position;
            self.points += self.def.points_for(self.next_place());
            self.scored = true;
        }
        for i in 0..self.racing {
            if !self.opponents[i].1 {
                let p = positions.get(i).copied().unwrap_or(0);
                self.opponents[i].0 += self.def.points_for(p + (p < ahead) as i32);
                self.opponents[i].1 = true;
            }
        }
    }

    /// FUN_004A9908: once the races are done and with a prize, the money for the player's standing among
    /// `racing + 1` (FUN_004CE920), truncated; the caller adds it to the money +0xAC0 and records `k$CE`.
    pub fn prize(&mut self, rewards: &crate::career::Rewards) -> Option<i32> {
        if !(0.0 < self.def.prize) || self.paid || !self.races_done(true) {
            return None;
        }
        self.paid = true;
        Some(rewards.for_rank(self.def.prize, self.standing(), self.racing as i32 + 1) as i32)
    }

    /// FUN_004A87E8 (vt+0x2C): what follows the step at `index`. A race just run (the entry before `index`) is
    /// tallied first by the caller (`score_rest`, FUN_004A9570) and its record reopened (FUN_004A9020).
    pub fn next(&mut self, seen: Seen) -> Step {
        if !self.active || !self.started {
            self.restart(seen);
            return Step::Reset;
        }
        if let Some(e) = self.def.sequence.get(self.index) {
            return if e.movie { Step::Movie(e.name.clone()) } else { Step::Race(e.name.clone()) };
        }
        if self.won() {
            match &self.def.if_won {
                Some(m) => Step::Movie(m.clone()),
                None => Step::Won,
            }
        } else {
            match &self.def.if_lost {
                Some(m) => Step::Movie(m.clone()),
                None => Step::Lost,
            }
        }
    }

    /// FUN_004A8948 (vt+0x30), on the active task: 0 / 1 a step finished (index + 1, seen tutorials skipped; 1
    /// also sets the cruise conditions' trigger, FUN_004C14E8); 3 retry (the series reset to its first race,
    /// FUN_004A8D70, and that step started, FUN_004AD098); 4 quit (FUN_004A8DF8) and 6: the task left (FUN_004D1708)
    /// and restarted; 5 the ending done: the task left, then retired when won (FUN_004D16D0), else restarted. Event 2
    /// and others hang the game. Returns whether the conditions' trigger is set.
    pub fn event(&mut self, e: u32, seen: Seen) -> bool {
        if !self.active {
            return false;
        }
        match e {
            0 | 1 => {
                self.index += 1;
                self.skip_tutorials(seen);
                return e == 1;
            }
            3 => self.reset_series(),
            4 | 6 => {
                self.active = false;
                self.restart(seen);
            }
            5 => {
                self.active = false;
                if self.won() {
                    self.retired = true;
                } else {
                    self.restart(seen);
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "Tournament.Test\n{\n\tNameShort\tA ; c\n\tDescription\tD\n\tPrize\t9000\n\tPerformanceGroup B\n\
        \tOpponents\n\t{\n\t\tNumItems\t2\n\t\tOpponent\n\t\t{\n\t\t\tName\tO1\n\t\t}\n\t\tOpponent\n\t\t{\n\t\t\tName\tO2\n\t\t}\n\t}\n\
        \tMovieRaceSequence\n\t{\n\t\tNumItems\t3\n\t\tMovie\tTutorial/Ttourna\n\t\tRace\tr1\n\t\tRace\tr2\n\t}\n\
        \t;EndingMovieIfLost\tL\n\tEndingMovieIfWon\tReward/W\n\tPoints\n\t{\n\t\t8\n\t\t6\n\t\t4\n\t}\n}\n";

    #[test]
    fn a_series_scores_by_place_and_ties_go_to_the_player() {
        let d = TournamentDef::parse(SCRIPT);
        assert_eq!((d.name_long.as_str(), d.prize, d.group, d.class), ("A", 9000.0, 1, ANY_CLASS));
        assert_eq!((d.opponents.len(), d.sequence.len(), d.points.clone(), d.if_lost.clone()), (2, 3, vec![8, 6, 4], None));
        let mut t = Tournament::new(d);
        t.active = true;
        t.started = true;
        let mut seen = Seen::default();
        assert_eq!(t.next(seen), Step::Movie(TOURNAMENT_TUTORIAL.into()));
        t.movie_done(&mut seen);
        assert!(seen.tournament);
        assert_eq!(t.next(seen), Step::Race("r1".into()));
        // r1: an opponent wins, the player second, the other unfinished (third by position).
        t.race_start(2);
        t.score_finishers(None, &[Some(1), None]);
        t.score_finishers(Some(2), &[Some(1), None]);
        t.score_rest(2, &[1, 3]);
        assert_eq!((t.points, t.opponents[0].0, t.opponents[1].0), (6, 8, 4));
        t.event(0, seen);
        // r2: the player wins, the race ends with the opponents unplaced; one ahead by position scores a place lower.
        t.race_start(2);
        t.score_finishers(Some(1), &[None, None]);
        t.score_rest(1, &[2, 3]);
        assert_eq!((t.points, t.opponents[0].0, t.opponents[1].0), (14, 14, 8));
        t.event(0, seen);
        assert!(t.won(), "a tie goes to the player");
        assert_eq!(t.standing(), 1);
        assert_eq!(t.next(seen), Step::Movie("Reward/W".into()));
        t.event(5, seen);
        assert!(t.retired && !t.active);
    }

    #[test]
    fn a_retry_starts_the_series_again_and_seen_tutorials_are_skipped() {
        let mut t = Tournament::new(TournamentDef::parse(SCRIPT));
        t.active = true;
        t.started = true;
        let seen = Seen { tournament: true, autocross: false };
        t.restart(seen);
        assert_eq!(t.index, 1);
        t.started = true;
        t.race_start(2);
        t.score_rest(3, &[1, 2]);
        t.event(3, seen);
        assert_eq!((t.index, t.points, t.opponents[0].0), (1, 0, 0));
    }

    #[test]
    fn the_results_pages_list_the_race_and_the_standings() {
        let mut t = Tournament::new(TournamentDef::parse(SCRIPT));
        t.active = true;
        t.started = true;
        t.index = 1;
        t.race_start(2);
        let r = |finished: bool, place: i32, time: f32, name: &str| Racer { finished, place, time, name: name.into() };
        let me = r(true, 2, 61.25, "Me");
        let opps = [r(true, 1, 60.5, "O1"), r(false, 3, 0.0, "O2")];
        t.score_finishers(Some(2), &[Some(1), None]);
        // The race's page: place 1 an opponent, place 2 the player, place 3 unfinished ends the list.
        let rows = t.race_rows(&me, &opps);
        assert_eq!(rows.iter().map(|x| (x.rank, x.name.as_str(), x.points, x.player)).collect::<Vec<_>>(), vec![(1, "O1", 8, false), (2, "Me", 6, true)]);
        assert_eq!(time_text(rows[1].time), "1:01:25");
        assert_eq!((time_text(-1.0), time_text(7000.0)), (String::new(), "99:59:99".to_string()));
        // The standings: most points first, ties in the player-first order.
        t.score_rest(2, &[1, 3]);
        t.index = 2;
        assert_eq!(t.standings_heading(), "TournamentStandings");
        let names = ["O1".to_string(), "O2".to_string()];
        let rows = t.standings_rows("Me", &names);
        assert_eq!(rows.iter().map(|x| (x.rank, x.name.as_str(), x.points)).collect::<Vec<_>>(), vec![(1, "O1", 8), (2, "Me", 6), (3, "O2", 4)]);
        t.opponents[0].0 = 6;
        assert_eq!(t.standings_rows("Me", &names)[0].name, "Me", "a tie keeps the player first");
        t.index = 3;
        assert_eq!(t.standings_heading(), "TournamentResults");
        t.ended = true;
        t.menu_step = 2;
        t.reset_series();
        assert!(!t.ended && t.menu_step == 0);
    }

    #[test]
    fn shipped_tournaments_parse() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/progress/taskdata");
        let Ok(files) = mc3_assets::fs::read_dir(&dir) else { return };
        let mut n = 0;
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if !(name.starts_with("tournament.") || name.starts_with("tokyotournament.")) {
                continue;
            }
            let d = TournamentDef::parse(&String::from_utf8_lossy(&mc3_assets::fs::read(f.path()).unwrap()));
            assert!(0.0 < d.prize && d.if_won.is_some() && d.if_lost.is_none(), "{name}");
            assert!(!d.opponents.is_empty() && d.opponents.len() < d.points.len() + 1, "{name}: {} opponents, {} points", d.opponents.len(), d.points.len());
            assert!(d.race_count() >= 3 && d.sequence.iter().all(|e| !e.movie || [TOURNAMENT_TUTORIAL, AUTOCROSS_TUTORIAL].contains(&e.name.as_str())), "{name}: {:?}", d.sequence);
            // Autocross has at most eight slots (FUN_003F2B88), so every opponent gets one.
            assert!(d.opponents.len() <= 8, "{name}");
            n += 1;
        }
        assert_eq!(n, 19);
    }
}

//! The front end's on-screen keyboard (frontend.md "Keyboard"): the `ChatKeyboard` object (FUN_00582468, vtable
//! 0x635660, front end +0x128) shown as screen 0x11 (FUN_00339090), with its heading (`Keyboard_Heading`,
//! FUN_00581348, front end +0x124). Built by FUN_005829C0 from a column count and flag bits, moved by FUN_00583620,
//! pressed by FUN_00584668, drawn by FUN_00585290 / FUN_00584970 from `ui_keyboardparts` and the `chat` font.

/// Key kinds (key +2).
pub const SPACE: u8 = 0;
pub const BACKSPACE: u8 = 1;
pub const ACCEPT: u8 = 2;
pub const CHAR: u8 = 3;
pub const SHIFT: u8 = 4;
pub const PUNCT: u8 = 5;
/// The side column's keys (flag 0x40): `KB_Set` (set mode), `Back` and the hotkey slots (`KB_Empty`).
pub const SIDE_SET: u8 = 10;
pub const SIDE_BACK: u8 = 11;
pub const SIDE_SLOT: u8 = 12;

/// The keyboard's sound names (common.txt entries 53 / 45, 16 and 48, in the current HUD bank).
pub const SOUND_KEY: &str = "UI_SEL_X_BUTTON";
pub const SOUND_ACCEPT: &str = "UI_SEL_X_BUTTON";
pub const SOUND_CANCEL: &str = "ERROR";
pub const SOUND_DUPLICATE: &str = "UI_NAV3_LEFT";

/// A key (FUN_00582920, 0x10 bytes): its two labels (+8 unshifted, +0xC shifted; string ids for the named keys),
/// its width in cells (+0) and kind (+2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub lower: String,
    pub upper: String,
    pub width: u8,
    pub kind: u8,
}

/// FUN_005829C0's flag bits.
pub const DIGITS_PLAIN: u32 = 1;
pub const DIGITS: u32 = 2;
pub const LETTERS: u32 = 4;
pub const PUNCT_A: u32 = 8;
pub const PUNCT_B: u32 = 0x10;
pub const PUNCT_C: u32 = 0x20;
pub const SIDE: u32 = 0x40;
pub const PUNCT_D: u32 = 0x80;

/// The digit keys' shifted characters (0x6755B6..: `0!`, `1?`, `2@`, `3.`, `4_`, `5:`, `6-`, `7(`, `8)`, `9,`).
const DIGIT_PAIRS: [(char, char); 10] = [('0', '!'), ('1', '?'), ('2', '@'), ('3', '.'), ('4', '_'), ('5', ':'), ('6', '-'), ('7', '('), ('8', ')'), ('9', ',')];

#[derive(Clone, Debug)]
pub struct Keyboard {
    pub keys: Vec<Key>,
    /// The cells (+0xAC, rows × columns): the key in each, a wide key in each of its cells.
    pub grid: Vec<Option<usize>>,
    pub cols: usize,
    pub rows: usize,
    /// The cursor row / column (+0x57 / +0x59) and cell (+0x5B).
    pub row: usize,
    pub col: usize,
    pub cell: usize,
    pub text: String,
    /// The length limit (+0x74, at most the buffer's +0x70).
    pub max_len: usize,
    buffer: usize,
    /// +0x4A shift on, +0x52 shift allowed, +0x54 punctuation keys off, +0x50 accept with a blank text, +0x51 the
    /// space key types.
    pub shift: bool,
    pub shift_enabled: bool,
    pub no_punct: bool,
    pub accept_blank: bool,
    pub space_types: bool,
    /// The cells of the bottom row's keys (+0x67 backspace, +0x69 accept, +0x66 space).
    pub backspace: usize,
    pub accept: usize,
    pub space: usize,
    /// +0x4B (accepted, event 0x40022790) and +0x4C (cancelled, event 0x40022791).
    pub accepted: bool,
    pub cancelled: bool,
    /// The cursor's blink counter (DAT_00623144: one step a draw, 0..=60, the `|` shown below 30).
    pub blink: u32,
    /// +0xA4: the duplicate-name warning's countdown in seconds (FUN_00586098 sets 1.5, the update FUN_00583F10
    /// takes the frame time off while it is above 0); the text field shows `KB_Duplicate_Name` meanwhile.
    pub duplicate: f32,
    /// The side column's keys (+0x5C: the cells after the grid): rows − 1 hotkey slots, `Back`, `KB_Set`. Empty
    /// without flag 0x40.
    pub side: Vec<usize>,
    /// +0x53: R2 may open the side column; +0x4D it is open; +0x4E set mode; +0x6C the side cursor (an index into
    /// `side`).
    pub side_enabled: bool,
    pub side_open: bool,
    pub side_set: bool,
    pub side_cursor: usize,
    /// A hotkey stored in set mode (FUN_00584380 → FUN_004BBEF8): the options slot (0..2 · (rows − 1)) and its text,
    /// for the owner to save.
    pub stored: Option<(usize, String)>,
}

impl Keyboard {
    /// FUN_005829C0(columns, buffer, text, flags): the rows of keys in order (digits; letters with `KB_Shift` (4
    /// cells); the punctuation groups), padded to whole rows (by the letters' and groups' cell count), then
    /// `KB_Backspace` (3), `KB_Accept` (4) and `KB_Space` (3). The side column (flag 0x40: `KB_Empty` rows, `Back`,
    /// `KB_Set`) lies outside the grid and is reached only through R2 (FUN_00583A60), which the menus that use this
    /// keyboard turn off (+0x53 = 0); it is not built here.
    pub fn new(cols: usize, buffer: usize, flags: u32) -> Keyboard {
        let mut cells: Vec<Option<usize>> = Vec::new();
        let mut keys: Vec<Key> = Vec::new();
        let mut add = |cells: &mut Vec<Option<usize>>, lower: &str, upper: &str, width: u8, kind: u8| {
            keys.push(Key { lower: lower.into(), upper: upper.into(), width, kind });
            for _ in 0..width.max(1) {
                cells.push(Some(keys.len() - 1));
            }
            cells.len() - width.max(1) as usize
        };
        if flags & DIGITS_PLAIN != 0 {
            for d in 0..10 {
                add(&mut cells, &d.to_string(), &d.to_string(), 1, CHAR);
            }
        } else if flags & DIGITS != 0 {
            for (a, b) in DIGIT_PAIRS {
                add(&mut cells, &a.to_string(), &b.to_string(), 1, CHAR);
            }
        }
        // The digits fill the first row (index 10 − 10 + columns).
        if flags & (DIGITS_PLAIN | DIGITS) != 0 && cells.len() < cols {
            cells.resize(cols, None);
        }
        let mut counted = 0;
        if flags & LETTERS != 0 {
            for c in b'a'..=b'z' {
                add(&mut cells, &(c as char).to_string(), &(c.to_ascii_uppercase() as char).to_string(), 1, CHAR);
            }
            add(&mut cells, "KB_Shift", "KB_Shift", 4, SHIFT);
            counted = 30;
        }
        let group = |cells: &mut Vec<Option<usize>>, add: &mut dyn FnMut(&mut Vec<Option<usize>>, &str, &str, u8, u8) -> usize, pairs: &[(&str, &str)]| {
            for (a, b) in pairs {
                add(cells, a, b, 1, PUNCT);
            }
        };
        if flags & PUNCT_A != 0 {
            group(&mut cells, &mut add, &[("?", "?"), ("!", "!"), (".", "."), (",", ",")]);
            counted += 4;
        }
        if flags & PUNCT_B != 0 {
            group(&mut cells, &mut add, &[(";", ";"), (":", ":"), ("\\", "\\"), (")", ")"), ("(", "("), ("=", "=")]);
            counted += 6;
        }
        if flags & PUNCT_D != 0 {
            group(&mut cells, &mut add, &[("-", "-"), ("*", "*"), ("+", "+"), ("/", "/")]);
            counted += 4;
        }
        if flags & PUNCT_C != 0 {
            group(
                &mut cells,
                &mut add,
                &[("<", ">"), ("~", "^"), ("/", "/"), ("\"", "*"), ("+", "#"), ("'", "%"), ("=", "="), ("$", "$"), ("&", "["), (";", "]")],
            );
            counted += 10;
        }
        let rem = counted % cols;
        if rem != 0 {
            cells.extend(std::iter::repeat_n(None, cols - rem));
        }
        let backspace = add(&mut cells, "KB_Backspace", "KB_Backspace", 3, BACKSPACE);
        let accept = add(&mut cells, "KB_Accept", "KB_Accept", 4, ACCEPT);
        let space = add(&mut cells, "KB_Space", "KB_Space", 3, SPACE);
        let rows = cells.len().div_ceil(cols);
        cells.resize(rows * cols, None);
        // The side column (flag 0x40): rows − 1 `KB_Empty` slots a row wide, then `Back` and `KB_Set` half a row each.
        let mut side = Vec::new();
        if flags & SIDE != 0 {
            let mut push = |lower: &str, width: usize, kind: u8| {
                keys.push(Key { lower: lower.into(), upper: lower.into(), width: width as u8, kind });
                side.push(keys.len() - 1);
            };
            for _ in 0..rows.saturating_sub(1) {
                push("KB_Empty", cols, SIDE_SLOT);
            }
            push("Back", cols / 2, SIDE_BACK);
            push("KB_Set", cols / 2, SIDE_SET);
        }
        Keyboard {
            keys,
            grid: cells,
            cols,
            rows,
            row: 0,
            col: 0,
            cell: 0,
            text: String::new(),
            max_len: buffer.saturating_sub(1),
            buffer,
            shift: false,
            shift_enabled: true,
            no_punct: false,
            accept_blank: false,
            space_types: true,
            backspace,
            accept,
            space,
            accepted: false,
            cancelled: false,
            blink: 0,
            duplicate: 0.0,
            side,
            side_enabled: false,
            side_open: false,
            side_set: false,
            side_cursor: 0,
            stored: None,
        }
    }

    /// FUN_00585DE0 (the keyboard's show, FUN_00585EB0): slot i's labels from the options' hotkey strings (+0x363 +
    /// 0x28 · i unshifted, + 0x28 · (i + rows − 1) shifted).
    pub fn set_hotkeys(&mut self, codes: &[String]) {
        let n = self.rows.saturating_sub(1);
        for i in 0..n.min(self.side.len()) {
            let get = |j: usize| codes.get(j).cloned().unwrap_or_default();
            let k = self.side[i];
            self.keys[k].lower = get(i);
            self.keys[k].upper = get(i + n);
        }
    }

    /// The key under the cursor: the side column's while it is open.
    pub fn cursor_key(&self) -> Option<usize> {
        if self.side_open {
            self.side.get(self.side_cursor).copied()
        } else {
            self.current()
        }
    }

    /// FUN_00583A60 (R2 when +0x53): the side column opens on its first slot, or closes back to the grid's cursor
    /// (set mode off); common entry 45.
    fn toggle_side(&mut self) {
        if self.side.is_empty() {
            return;
        }
        self.side_open = !self.side_open;
        crate::pause::queue_sound(SOUND_ACCEPT);
        if self.side_open {
            self.side_cursor = 0;
        } else {
            self.side_set = false;
        }
    }

    /// FUN_00583938: the side cursor; up / down step through the slots and `Back`, wrapping (up from `KB_Set` goes by
    /// `Back`), left / right swap `Back` and `KB_Set`; common entry 45.
    fn side_move(&mut self, d: i32) {
        crate::pause::queue_sound(SOUND_ACCEPT);
        let rows = self.side.len() - 1; // +0x58: the slots, then `Back` at rows − 1 and `KB_Set` at rows
        if d == 3 || d == 5 {
            if self.side_cursor == rows - 1 {
                self.side_cursor = rows;
            } else if self.side_cursor == rows {
                self.side_cursor = rows - 1;
            }
            return;
        }
        if d == -1 && self.side_cursor == rows {
            self.side_cursor -= 1;
        }
        let c = self.side_cursor as i32 + d;
        self.side_cursor = if c < 0 {
            rows - 1
        } else if c as usize > rows - 1 {
            0
        } else {
            c as usize
        };
    }

    /// FUN_00584508, a side key pressed (common entry 53): a slot types its code (shifted with shift) and puts the
    /// cursor on `KB_Accept`, closing the column, or in set mode stores the text there when there is one (options
    /// slot i, or i + rows − 1 with shift) and leaves set mode; `Back` closes the column (set mode off); `KB_Set`
    /// toggles set mode.
    fn press_side(&mut self, k: usize) {
        crate::pause::queue_sound(SOUND_KEY);
        match self.keys[k].kind {
            SIDE_SLOT => {
                let slot = self.side_cursor;
                if !self.side_set {
                    self.col = 4;
                    self.row = self.rows.saturating_sub(1);
                    self.cell = self.accept;
                    self.side_open = false;
                    let s = &self.keys[self.side[slot.min(self.side.len() - 1)]];
                    let code = if self.shift { s.upper.clone() } else { s.lower.clone() };
                    self.set_text(&code);
                } else {
                    if !self.text.is_empty() {
                        let key = self.side[slot.min(self.side.len() - 1)];
                        let n = self.rows - 1;
                        let index = if self.shift { slot + n } else { slot };
                        if self.shift {
                            self.keys[key].upper = self.text.clone();
                        } else {
                            self.keys[key].lower = self.text.clone();
                        }
                        self.stored = Some((index, self.text.clone()));
                    }
                    self.side_set = false;
                }
            }
            SIDE_BACK => {
                self.side_open = false;
                self.side_set = false;
            }
            _ => self.side_set = !self.side_set,
        }
    }

    /// FUN_005861F8: the length limit, at most the buffer's.
    pub fn set_max_len(&mut self, n: usize) {
        self.max_len = n.min(self.buffer.saturating_sub(1));
    }

    /// FUN_00584438: the text, cut to the limit.
    /// FUN_00586098: the duplicate-name warning for 1.5 s (with +0x56 set and the common sound entry 48,
    /// `kAudSfx_SelectLeft` UI_NAV3_LEFT).
    pub fn warn_duplicate(&mut self) {
        crate::pause::queue_sound(SOUND_DUPLICATE);
        self.duplicate = 1.5;
    }

    /// The frame's part of FUN_00583F10 for the warning: its countdown.
    pub fn step_warning(&mut self, dt: f32) {
        if self.duplicate > 0.0 {
            self.duplicate -= dt;
        }
    }

    /// The draw's blink step (FUN_00585290 on DAT_00623144): one up a draw, back to 0 past 60, and held at 0 while
    /// the text is at its limit with no warning showing (so the cursor stays lit).
    pub fn step_blink(&mut self) {
        self.blink += 1;
        if self.blink > 60 {
            self.blink = 0;
        }
        if self.duplicate <= 0.0 && self.text.chars().count() == self.max_len {
            self.blink = 0;
        }
    }

    /// Whether the text field draws red (225, 20, 20) rather than the key colour: during the warning when the blink is
    /// in 0..=9, 21..=29 or 41..=49 (a flash), otherwise when the text is at its limit.
    pub fn field_red(&self) -> bool {
        if self.duplicate > 0.0 {
            matches!(self.blink, 0..=9 | 21..=29 | 41..=49)
        } else {
            self.text.chars().count() == self.max_len
        }
    }

    pub fn set_text(&mut self, t: &str) {
        self.text = t.chars().take(self.max_len).collect();
    }

    /// FUN_005835E8: the cursor to row 0 column 1 and one step left (so onto the first allowed key), the space key on.
    pub fn reset(&mut self) {
        self.col = 1;
        self.space_types = true;
        self.cell = 1;
        self.row = 0;
        self.step(false, false);
    }

    pub fn key_at(&self, row: usize, col: usize) -> Option<usize> {
        self.grid.get(row * self.cols + col).copied().flatten()
    }

    pub fn current(&self) -> Option<usize> {
        self.grid.get(self.cell).copied().flatten()
    }

    /// FUN_005848F8: the text is empty or spaces only.
    pub fn blank(&self) -> bool {
        self.text.chars().all(|c| c == ' ')
    }

    /// Whether the cursor may stop on a key (FUN_00583620's tests, outside the side column).
    fn allowed(&self, k: usize) -> bool {
        let kind = self.keys[k].kind;
        !(self.blank() && !self.accept_blank && kind == ACCEPT) && !(!self.shift_enabled && kind == SHIFT) && !(self.no_punct && kind == PUNCT)
    }

    /// FUN_00583620(vertical, forward): step the row (FUN_00583560) or column (FUN_005835A0) by ±1, wrapping, until
    /// the cell holds an allowed key other than the current one.
    pub fn step(&mut self, vertical: bool, forward: bool) {
        let d: isize = if forward { 1 } else { -1 };
        let cur = self.current();
        for _ in 0..self.grid.len() * 2 {
            if vertical {
                self.row = (self.row as isize + d).rem_euclid(self.rows as isize) as usize;
            } else {
                self.col = (self.col as isize + d).rem_euclid(self.cols as isize) as usize;
            }
            if let Some(k) = self.key_at(self.row, self.col) {
                if Some(k) != cur && self.allowed(k) {
                    break;
                }
            }
        }
        self.cell = self.row * self.cols + self.col;
    }

    /// FUN_00584668 on key `k`.
    pub fn press(&mut self, k: usize) {
        if self.keys[k].kind >= SIDE_SET {
            self.press_side(k);
            return;
        }
        let key = self.keys[k].clone();
        self.press_kind(key.kind, if self.shift { &key.upper } else { &key.lower });
    }

    /// The keys' sounds (the voice +0x8D0, re-pointed with vt+0x28 before each play): a typed key, backspace, an
    /// allowed space and shift play common.txt entry 53 `kAudSfx_SelectXButton`; an accepted text entry 45
    /// `kAudSfx_SelectAccept` (both UI_SEL_X_BUTTON); a key typed at the limit plays nothing.
    fn press_kind(&mut self, kind: u8, label: &str) {
        if self.text.chars().count() >= self.max_len && matches!(kind, PUNCT | CHAR | SPACE) {
            return;
        }
        match kind {
            SPACE if self.space_types => {
                crate::pause::queue_sound(SOUND_KEY);
                self.text.push(' ');
            }
            BACKSPACE => {
                crate::pause::queue_sound(SOUND_KEY);
                self.text.pop();
            }
            ACCEPT if !self.blank() || self.accept_blank => {
                crate::pause::queue_sound(SOUND_ACCEPT);
                self.accepted = true;
            }
            CHAR | PUNCT => {
                crate::pause::queue_sound(SOUND_KEY);
                self.text.push_str(label);
            }
            SHIFT => {
                crate::pause::queue_sound(SOUND_KEY);
                if self.shift_enabled {
                    self.shift = !self.shift;
                }
            }
            _ => {}
        }
    }

    /// The pad (FUN_00583B10 through hudKeyboardInput's slots, frontend.md "Keyboard"): cross presses the key under
    /// the cursor, triangle cancels, start moves to `KB_Accept` (with a text or +0x50), up / down / left / right
    /// move, R1 types a space, L1 deletes, L2 toggles shift (when allowed). Bits as `Input::pad_buttons`.
    pub fn pad(&mut self, pressed: u32) {
        if pressed & 0x40 != 0 {
            if let Some(k) = self.cursor_key() {
                self.press(k);
            }
        }
        if pressed & 0x10 != 0 {
            // Entry 16 `kAudSfx_MsgError` ERROR (FUN_00583B10; Escape's cancel, FUN_00583F10's character 27, is silent);
            // with the side column open triangle closes it instead.
            crate::pause::queue_sound(SOUND_CANCEL);
            if self.side_open {
                self.side_open = false;
            } else {
                self.cancelled = true;
            }
        }
        if self.side_open {
            for (bit, d) in [(0x1000, -1), (0x4000, 1), (0x8000, 3), (0x2000, 5)] {
                if pressed & bit != 0 {
                    self.side_move(d);
                }
            }
        } else {
            if pressed & 0x1000 != 0 {
                self.step(true, false);
            }
            if pressed & 0x4000 != 0 {
                self.step(true, true);
            }
            if pressed & 0x8000 != 0 {
                self.step(false, false);
            }
            if pressed & 0x2000 != 0 {
                self.step(false, true);
            }
        }
        if pressed & 0x800 != 0 && (!self.blank() || self.accept_blank) {
            self.col = 4;
            self.row = self.rows - 1;
            self.cell = self.accept;
            self.side_open = false;
        }
        // R1 / L1 type a space / delete only with the side column closed.
        if pressed & 0x8 != 0 && !self.side_open {
            self.press(self.grid[self.space].unwrap_or(0));
        }
        if pressed & 0x4 != 0 && !self.side_open {
            self.press(self.grid[self.backspace].unwrap_or(0));
        }
        // L2 (slot 10) plays entry 53 and toggles shift when allowed; R2 (slot 11) plays it and toggles the side column
        // when +0x53 allows it (FUN_00583A60).
        if pressed & 0x1 != 0 {
            crate::pause::queue_sound(SOUND_KEY);
            if self.shift_enabled {
                self.shift = !self.shift;
            }
        }
        if pressed & 0x2 != 0 {
            crate::pause::queue_sound(SOUND_KEY);
            if self.side_enabled {
                self.toggle_side();
            }
        }
        // A blank text leaves no accept key to stand on (FUN_00583B10's tail).
        if self.cursor_key().is_some_and(|k| self.keys[k].kind == ACCEPT) && self.blank() && !self.accept_blank {
            self.cell = 0;
            self.row = 0;
            self.col = 0;
        }
    }

    /// A typed character (FUN_00583F10 over FUN_00234348's buffer): 8 / 14 delete, 10 accepts, 27 cancels, 32 types
    /// a space; another character presses the first key whose unshifted label it is (shift off for it), else, with
    /// shift allowed, the first whose shifted label it is; punctuation keys only while allowed.
    pub fn typed(&mut self, c: char) {
        match c as u32 {
            8 | 14 => self.press_kind(BACKSPACE, ""),
            10 => self.press_kind(ACCEPT, ""),
            27 => self.cancelled = true,
            32 => self.press_kind(SPACE, ""),
            0..=31 => {}
            _ => {
                let s = c.to_string();
                let ok = |k: &Key| !(self.no_punct && k.kind == PUNCT) && k.kind >= CHAR && k.kind != SHIFT;
                if let Some(k) = self.keys.iter().position(|k| k.lower == s && ok(k)) {
                    let keep = self.shift;
                    self.shift = false;
                    self.press(k);
                    self.shift = keep;
                } else if self.shift_enabled {
                    if let Some(k) = self.keys.iter().position(|k| k.upper == s && ok(k)) {
                        let keep = self.shift;
                        self.shift = true;
                        self.press(k);
                        self.shift = keep;
                    }
                }
            }
        }
    }
}

/// The keyboard's look (`chatkeyboard.ui` through FUN_00586218 `ChatKeyboard.*`, then the menu's own values:
/// MenuSaveGameSelect's activation FUN_0037E808 sets textLeft −11, textTop −22, keySpace 30, textScale 1.1, the
/// key colour's alpha 0.8 and the key colour 0.6 grey; the position is the menu's `KeyboardPosX` / `Y`, FUN_00380D18).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub left: f32,
    pub top: f32,
    pub text_left: f32,
    pub text_top: f32,
    pub key_space: f32,
    pub text_scale: f32,
    pub key_color: [f32; 4],
    pub char_color: [f32; 4],
    pub select_color: [f32; 4],
}

impl Look {
    pub fn from_tune(t: &mc3_assets::tune::Tune) -> Look {
        let c4 = |k: &str, d: [f32; 4]| {
            let v: Vec<f32> = t.get(k).map(|x| x.iter().filter_map(|y| y.parse().ok()).collect()).unwrap_or_default();
            if v.len() >= 4 {
                [v[0], v[1], v[2], v[3]]
            } else {
                d
            }
        };
        Look {
            left: t.f32("ChatKeyboard.left", 0.0),
            top: t.f32("ChatKeyboard.top", 0.0),
            text_left: t.f32("ChatKeyboard.textLeft", 0.0),
            text_top: t.f32("ChatKeyboard.textTop", 0.0),
            key_space: t.f32("ChatKeyboard.keySpace", 23.0),
            text_scale: t.f32("ChatKeyboard.textScale", 1.0),
            key_color: c4("ChatKeyboard.keyColor", [0.0; 4]),
            char_color: c4("ChatKeyboard.charColor", [0.0; 4]),
            select_color: c4("ChatKeyboard.selectColor", [0.0; 4]),
        }
    }

    /// FUN_0037E808's values for the save game select (front-end pause state 7) and FUN_00380D18's position.
    pub fn save_select(mut self, pos: (f32, f32)) -> Look {
        self.text_left = -11.0;
        self.text_top = -22.0;
        self.key_space = 30.0;
        self.text_scale = 1.1;
        self.char_color[3] = 0.8;
        self.key_color[0] = 0.6;
        self.key_color[1] = 0.6;
        self.key_color[2] = 0.6;
        (self.left, self.top) = pos;
        self
    }
}

/// A key's atlas cell in `ui_keyboardparts` (FUN_005850C8 by width: 1 → (1, 127, 15 wide), 2 / 3 → (1, 87, 47),
/// 4 → (58, 127, 63), others (1, 48, 159)); the selected key's is 20 texels up (25 for the widest), each 17 high (21
/// for the widest), v given bottom first as FUN_0052AFB0 takes it.
pub fn key_uv(width: u8, selected: bool) -> [f32; 4] {
    let (u, v, w) = match width {
        1 => (1.0, 127.0, 15.0),
        2 | 3 => (1.0, 87.0, 47.0),
        4 => (58.0, 127.0, 63.0),
        _ => (1.0, 48.0, 159.0),
    };
    let v = if selected { v - if w < 101.0 { 20.0 } else { 25.0 } } else { v };
    let h = if w > 100.0 { 21.0 } else { 17.0 };
    [u, v, u + w, v - h]
}

/// One key's colour (FUN_00584970): the selected key 0xC8C8C8 (0xFF1616 for `KB_Shift` with shift on), the others
/// the char colour, a key the cursor skips (`KB_Accept` with a blank text, `KB_Shift` not allowed, punctuation off)
/// 0x808080; alpha the char colour's (the fade +0x94 at its end, 255).
pub fn key_color(kb: &Keyboard, k: usize, look: &Look) -> [f32; 4] {
    let key = &kb.keys[k];
    // FUN_00584970: `KB_Shift` with shift on, and `KB_Set` in set mode while the column is open, are lit.
    let lit = (key.kind == SHIFT && kb.shift) || (key.kind == SIDE_SET && kb.side_set && kb.side_open);
    if kb.cursor_key() == Some(k) {
        return if lit { [1.0, 22.0 / 255.0, 22.0 / 255.0, 1.0] } else { [200.0 / 255.0, 200.0 / 255.0, 200.0 / 255.0, 1.0] };
    }
    let grey = !lit && ((kb.blank() && !kb.accept_blank && key.kind == ACCEPT) || (!kb.shift_enabled && key.kind == SHIFT) || (kb.no_punct && key.kind == PUNCT));
    if grey {
        [0.5, 0.5, 0.5, 1.0]
    } else {
        [look.char_color[0], look.char_color[1], look.char_color[2], look.char_color[3]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The front end's keyboard (FUN_00341DA8: 10 columns, buffer 0x78, flags 0x66) as the save game select uses it.
    fn save_kb() -> Keyboard {
        let mut k = Keyboard::new(10, 0x78, DIGITS | LETTERS | PUNCT_C | SIDE);
        k.no_punct = true;
        k.shift_enabled = false;
        k.set_max_len(8);
        k.reset();
        k
    }

    #[test]
    fn layout() {
        let k = save_kb();
        assert_eq!((k.rows, k.cols), (6, 10));
        assert_eq!(k.keys[k.key_at(0, 9).unwrap()].lower, "9");
        assert_eq!(k.keys[k.key_at(1, 0).unwrap()].lower, "a");
        assert_eq!(k.keys[k.key_at(3, 5).unwrap()].lower, "z");
        assert_eq!(k.keys[k.key_at(3, 6).unwrap()].lower, "KB_Shift");
        assert_eq!(k.key_at(3, 9), k.key_at(3, 6));
        assert_eq!(k.keys[k.key_at(4, 0).unwrap()].lower, "<");
        assert_eq!(k.keys[k.key_at(5, 0).unwrap()].lower, "KB_Backspace");
        assert_eq!(k.keys[k.key_at(5, 3).unwrap()].lower, "KB_Accept");
        assert_eq!(k.keys[k.key_at(5, 9).unwrap()].lower, "KB_Space");
        assert_eq!((k.backspace, k.accept, k.space), (50, 53, 57));
        assert_eq!((k.row, k.col), (0, 0));
    }

    /// The cheat keyboard's R2 column: five slots a bank, `Back` and `KB_Set`; set mode stores the text in a slot
    /// (the shifted bank with shift), a slot types its code onto `KB_Accept`.
    #[test]
    fn hotkey_column() {
        let mut k = Keyboard::new(10, 0x78, DIGITS | LETTERS | PUNCT_C | SIDE);
        k.set_max_len(24);
        k.reset();
        let names: Vec<&str> = k.side.iter().map(|&i| k.keys[i].lower.as_str()).collect();
        assert_eq!(names, ["KB_Empty"; 5].into_iter().chain(["Back", "KB_Set"]).collect::<Vec<_>>());
        k.set_hotkeys(&(0..10).map(|i| if i == 6 { "roadtrip".to_string() } else { String::new() }).collect::<Vec<_>>());
        assert_eq!((k.keys[k.side[1]].lower.as_str(), k.keys[k.side[1]].upper.as_str()), ("", "roadtrip"));
        k.pad(0x2); // R2: nothing without +0x53
        assert!(!k.side_open);
        k.side_enabled = true;
        k.pad(0x2);
        assert!(k.side_open && k.side_cursor == 0);
        // Up from the first slot goes to Back; right to KB_Set; up from KB_Set by Back to the last slot.
        k.pad(0x1000);
        assert_eq!(k.side_cursor, 5);
        k.pad(0x2000);
        assert_eq!(k.side_cursor, 6);
        k.pad(0x1000);
        assert_eq!(k.side_cursor, 4);
        k.pad(0x4000);
        k.pad(0x4000);
        assert_eq!(k.side_cursor, 0);
        // Set mode: KB_Set, then a slot stores the text.
        k.set_text("abc");
        k.side_cursor = 6;
        k.pad(0x40);
        assert!(k.side_set);
        k.side_cursor = 2;
        k.pad(0x40);
        assert_eq!(k.stored.take(), Some((2, "abc".to_string())));
        assert!(!k.side_set && k.side_open && k.keys[k.side[2]].lower == "abc");
        // A slot types its code (shift: the second bank) onto KB_Accept and closes the column.
        k.shift = true;
        k.side_cursor = 1;
        k.pad(0x40);
        assert_eq!((k.text.as_str(), k.side_open, k.cell), ("roadtrip", false, k.accept));
        // Back closes the column; triangle with it open does not cancel.
        k.pad(0x2);
        k.pad(0x10);
        assert!(!k.side_open && !k.cancelled);
    }

    #[test]
    fn duplicate_warning() {
        let mut k = Keyboard::new(10, 0x78, LETTERS);
        k.set_max_len(8);
        k.set_text("AB");
        k.warn_duplicate();
        k.blink = 15;
        assert!(!k.field_red());
        k.blink = 25;
        assert!(k.field_red());
        k.step_warning(1.0);
        assert!(k.duplicate > 0.0);
        k.step_warning(0.6);
        assert!(k.duplicate <= 0.0 && !k.field_red());
        k.set_text("ABCDEFGH");
        k.blink = 40;
        k.step_blink();
        assert_eq!(k.blink, 0);
        assert!(k.field_red());
    }

    #[test]
    fn moves_and_typing() {
        let mut k = save_kb();
        // Down from "0" skips the punctuation row (off) to the bottom row's backspace, then wraps.
        for _ in 0..3 {
            k.pad(0x4000);
        }
        assert_eq!(k.row, 3);
        k.pad(0x4000);
        assert_eq!(k.row, 5);
        k.pad(0x4000);
        assert_eq!(k.row, 0);
        // Shift is not allowed: right along row 3 from "z" wraps to "u".
        k.row = 3;
        k.col = 5;
        k.cell = 35;
        k.pad(0x2000);
        assert_eq!((k.row, k.col), (3, 0));
        // Accept is skipped while the text is blank.
        k.row = 5;
        k.col = 2;
        k.cell = 52;
        k.pad(0x2000);
        assert_eq!(k.col, 7);
        k.pad(0x40);
        k.pad(0x40);
        assert_eq!(k.text, "  ");
        k.typed('K');
        k.typed('k');
        k.typed('!');
        k.typed('<');
        k.typed('7');
        assert_eq!(k.text, "  k7");
        for c in "abcdefg".chars() {
            k.typed(c);
        }
        assert_eq!(k.text, "  k7abcd");
        k.typed('\u{8}');
        assert_eq!(k.text, "  k7abc");
        k.pad(0x800);
        assert_eq!(k.cell, k.accept);
        k.pad(0x40);
        assert!(k.accepted);
    }

    #[test]
    fn atlas() {
        assert_eq!(key_uv(1, false), [1.0, 127.0, 16.0, 110.0]);
        assert_eq!(key_uv(4, true), [58.0, 107.0, 121.0, 90.0]);
        assert_eq!(key_uv(10, true), [1.0, 23.0, 160.0, 2.0]);
    }
}

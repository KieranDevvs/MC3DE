//! Career vehicle and version actions. The movie owns list order and prices.
//! Keep the selected slot separate from the active one until confirmation.
use super::*;
use crate::{
    frontend,
    pause::{Action, Item},
    save::Save,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Op {
    List,
    Load,
    Rename,
    Duplicate,
    Delete,
    Sell,
    Showroom,
    TestDrive,
    Buy,
}
use Op::*;

const ACTIONS: [(Op, &str); 5] = [
    (Load, "CF_Load_Prof"),
    (Rename, "CH_Rename_Prof"),
    (Duplicate, "CH_Dupe_Prof"),
    (Delete, "CH_Delete_Prof"),
    (Sell, "CH_Sell_Prof"),
];

pub(super) struct Request {
    op: Op,
    index: usize,
    model: String,
    name: String,
    amount: i32,
}

// FUN_003496C8 selects showroom record zero for the first garage visit.
// Use the same table as the carousel, without creating an owned garage slot.
fn first_showroom_model(file: &std::path::Path) -> Option<String> {
    let mut p = load_flash(file)?;
    p.step().ok()?;
    let model = cell(&p, "ShowRoomNames", 0);
    (model.starts_with("vp_") && model.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then_some(model)
}

/// The race editor's car: `args` with the showroom's first car, stock.
pub(crate) fn editor_car(args: &crate::Args) -> Option<crate::Args> {
    args.car.as_ref()?;
    let dir = std::path::Path::new(&args.scene).parent()?.to_path_buf();
    let tune = args.tune.as_deref().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("../assets/tune"));
    let model = first_showroom_model(&tune.parent()?.join("flash/toplevel.pck"))?;
    let path = dir.join(format!("{model}.glb"));
    path.is_file().then(|| crate::Args { car: Some(path.to_string_lossy().into_owned()), carcfg: None, body: Default::default(), chase: None, ..args.clone() })
}

fn cell(p: &flash::Player, key: &str, index: usize) -> String {
    match p.get_global(key) {
        Value::Object(o) => p.get(o, &index.to_string()).text(),
        _ => String::new(),
    }
}

/// FUN_00337230: the one-based `ShowRoomNames` row of a vehicle, 1 when it has none.
pub(super) fn showroom_row(p: &flash::Player, model: &str) -> i32 {
    row_of((0..).map(|i| cell(p, "ShowRoomNames", i)).take_while(|n| n.starts_with("vp_")), model)
}

fn row_of(names: impl Iterator<Item = String>, model: &str) -> i32 {
    names.zip(1..).find(|(n, _)| n.eq_ignore_ascii_case(model)).map_or(1, |(_, row)| row)
}

fn price(p: &flash::Player, index: usize) -> Option<i32> {
    let raw = cell(p, "ShowRoomPrice", index);
    let value = dollars(&raw);
    (value > 0 && raw == format!("${value}.00")).then_some(value)
}

fn version_count(g: &Garage, model: &str) -> usize {
    g.slots
        .iter()
        .filter(|s| s.car.eq_ignore_ascii_case(model))
        .count()
}

// Plan changes on copies. A stale selection, invalid name or rejected charge cannot
// leave the career balance out of sync with the save's car record.
fn plan(save: &Save, money: i32, req: &Request) -> Option<(Garage, CarRecord, i32)> {
    let mut g = save.garage();
    let mut rec = save.car_record(&req.model);
    let mut balance = money;
    let copies = version_count(&g, &req.model);
    let name = profile_name(req.name.trim());
    if matches!(req.op, Duplicate | Rename | Buy)
        && (name.is_empty()
            || g.slots.iter().enumerate().any(|(i, s)| {
                (req.op != Rename || i != req.index) && s.name.eq_ignore_ascii_case(&name)
            }))
    {
        return None;
    }
    if matches!(req.op, Duplicate | Buy) && g.slots.len() >= GARAGE_SLOTS {
        return None;
    }
    if req.op == Buy {
        if copies != 0 || req.amount <= 0 || money < req.amount {
            return None;
        }
        balance -= req.amount;
        if !g.add(&req.model, Some(&name), req.amount, &mut rec, &mut balance) {
            return None;
        }
        g.current = (g.slots.len() - 1) as u8;
    } else {
        let slot = g.slots.get(req.index)?.clone();
        if slot.car != req.model {
            return None;
        }
        match req.op {
            Load => g.current = req.index as u8,
            Rename => g.rename(req.index, &name),
            Duplicate => {
                g.current = req.index as u8;
                g.duplicate(&slot, &name);
            }
            Delete if copies > 1 => g.remove(req.index),
            Sell if copies < g.slots.len()
                && req.amount == (rec.spent as f32 * 0.8) as i32
                && req.amount >= 0 =>
            {
                money.checked_add(req.amount)?;
                g.sell(&slot.car, &mut rec, &mut balance);
            }
            _ => return None,
        }
    }
    Some((g, rec, balance))
}

impl Screen {
    pub(crate) fn naming(&self) -> bool {
        self.dialog
            .as_ref()
            .and_then(|d| d.request.as_ref())
            .is_some_and(|r| matches!(r.op, Rename | Duplicate))
    }

    pub(super) fn vehicle_heading(&self) -> Option<String> {
        let d = self.dialog.as_ref()?;
        let r = d.request.as_ref()?;
        Some(format!("garage:{:?}:{}", r.op, d.panel.menu.selected))
    }
}

impl App {
    pub(crate) fn first_showroom_car(&self) -> Option<String> {
        let tune = std::path::Path::new(self.game.tune_dir.as_deref()?);
        let model = first_showroom_model(&tune.parent()?.join("flash/toplevel.pck"))?;
        let path = self.game.scene_dir.join(format!("{model}.glb"));
        path.is_file().then(|| path.to_string_lossy().into_owned())
    }

    // Use a temporary load request. The active slot, args and wallet remain authoritative.
    pub(super) fn preview_vehicle(&mut self, s: &mut Screen, dt: f32) {
        let choice = s.player.get_global("choice1").int();
        let row = s.player.get_global("selected2").int() - 1;
        let target = match choice {
            1 if row >= 0 && Some(row as usize) != self.args.garage_slot => Some((choice, row)),
            3 if row >= 0 => Some((choice, row)),
            _ => None,
        };
        if s.pending_preview != target {
            s.pending_preview = target;
            s.preview_time = 0.;
        }
        if self.loading.is_some() || self.background_load.is_some() {
            return;
        }
        // The shown car leaves first (FUN_00332090); the selection at its end is the one loaded (state 5).
        if let Some(d) = self.game.drive_out {
            if d == crate::garage::DriveOut::Done {
                let (target, args) = match self.preview_args(s, target) {
                    Some(args) => (target, args),
                    None => (None, self.args.clone()),
                };
                self.load_preview(s, target, args);
            }
            return;
        }
        if s.preview == target {
            return;
        }
        // The showroom car the garage already shows (its first one, or the one kept below) is its row's preview:
        // no second transition, which would drop Accept.
        if let Some((3, row)) = target
            && s.preview.is_none() && self.args.garage_slot.is_none() && self.args.carcfg.is_none()
            && self.args.body.paint == s.swatches.for_row(row)
            && self.args.car.as_deref().is_some_and(|path|
                sound::vp_name(path).eq_ignore_ascii_case(&cell(&s.player, "ShowRoomNames", row as usize)))
        {
            s.preview = target;
            return;
        }
        // Leaving the showroom (FUN_00335140 at the top level, DAT_006179B4 set): the current slot's car comes back;
        // with no slots the shown car stays, and the garage's exit takes it along.
        if target.is_none() && self.args.garage_slot.is_none() && matches!(s.preview, Some((3, _))) {
            if self.game.save.as_ref().is_none_or(|save| save.garage.is_empty()) {
                if let Some(args) = self.preview_args(s, s.preview) {
                    self.args = args;
                }
                s.preview = None;
                return;
            }
            let scene = self.args.scene.clone();
            self.career_car(&scene);
        }
        s.preview_time += dt;
        // FUN_00333A48: a row held for more than 0.5 s (+0x7CC). Restore the active car immediately on Back.
        if target.is_some() && s.preview_time <= 0.5 {
            return;
        }
        let Some(args) = self.preview_args(s, target) else { return };
        let clock = self.game.clock;
        match &mut self.game.garage_cam {
            Some(g) if self.game.car.is_some() => {
                g.cam.move_to(&g.shared, &g.views, g.city, crate::garage::OVERVIEW, crate::garage::DriveOut::MOVE, clock, true);
                self.game.drive_out = Some(crate::garage::DriveOut::start(clock));
                log::info!("garage drive-out for {target:?}");
                // The stream is the leaving car's class (its name +0x7D0).
                let model = self.preview_args(s, s.preview).and_then(|a| a.car);
                let class = model.zip(self.career.as_ref()).and_then(|(m, c)| {
                    let rec = c.t.vehicle_recs.get(usize::try_from(c.t.vehicle(&sound::vp_name(&m))).ok()?)?;
                    crate::hud::VEHICLE_CLASSES.get(usize::try_from(rec.class).ok()?)
                });
                if let (Some(sound), Some(class)) = (&mut self.sound, class) {
                    sound.garage_drive_out(class);
                }
            }
            _ => self.load_preview(s, target, args),
        }
    }

    /// The load request for a preview row, or for the active car without one; None when the row has no car file.
    fn preview_args(&self, s: &Screen, target: Option<(i32, i32)>) -> Option<crate::Args> {
        let mut args = self.args.clone();
        if let Some((kind, i)) = target {
            let i = i as usize;
            let model = if kind == 1 {
                let Some(slot) = self.game.save.as_ref().and_then(|save| save.garage.get(i)) else {
                    return None;
                };
                args.garage_slot = Some(i);
                args.carcfg = slot.config.clone();
                args.performance = slot.performance;
                args.body = slot.body;
                slot.car.clone()
            } else {
                args.garage_slot = None;
                args.carcfg = None;
                args.performance = None;
                args.body = Body::default();
                args.body.paint = s.swatches.for_row(i as i32);
                cell(&s.player, "ShowRoomNames", i)
            };
            if !model.starts_with("vp_")
                || !model
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return None;
            }
            let file = self.game.scene_dir.join(format!("{model}.glb"));
            if !file.is_file() {
                return None;
            }
            args.car = Some(file.to_string_lossy().into_owned());
        }
        Some(args)
    }

    fn load_preview(&mut self, s: &mut Screen, target: Option<(i32, i32)>, args: crate::Args) {
        log::info!("garage preview {target:?} {:?}", args.car);
        s.preview = target;
        s.camera_choice = Default::default();
        s.preview_loading = true;
        s.wait_release = true;
        self.begin_background_load(args);
    }

    fn showroom_error(&self, model: &str, cost: i32) -> Option<&'static str> {
        let locked = Some("ID_Error_VehicleLocked");
        let Some(c) = &self.career else {
            return locked;
        };
        let v = c.t.vehicle(model);
        if v < 0
            || c.t.vehicle_recs.get(v as usize).is_none_or(|r| r.cop())
            || !c
                .u
                .is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::VP), v, false)
            || !self.game.scene_dir.join(format!("{model}.glb")).is_file()
            || cost <= 0
        {
            return locked;
        }
        if self.game.save.as_ref().is_some_and(|save| save
            .garage
            .iter()
            .any(|s| s.car.eq_ignore_ascii_case(model)))
        {
            return Some("ST_Purchased");
        }
        None
    }

    fn purchase_error(&self, model: &str, cost: i32) -> Option<&'static str> {
        if let Some(reason) = self.showroom_error(model, cost) {
            return Some(reason);
        }
        let c = self.career.as_ref()?;
        let Some(save) = &self.game.save else {
            return Some("CF_Unavailable");
        };
        if save.garage.len() >= GARAGE_SLOTS {
            return Some("ID_Error_TooManyCars");
        }
        if cost > c.kb.money {
            return Some("ID_Error_No_Money");
        }
        None
    }

    pub(super) fn vehicle_label(&self, p: &flash::Player) -> Option<String> {
        let index = usize::try_from(p.get_global("selected2").int() - 1).ok()?;
        match p.get_global("choice1").int() {
            1 => {
                let s = self.game.save.as_ref()?.garage.get(index)?;
                Some(format!("{} / {}", self.game.strings.get(&s.car), s.name))
            }
            3 => Some(
                self.game
                    .strings
                    .get(&cell(p, "ShowRoomNames", index))
                    .to_owned(),
            ),
            _ => None,
        }
    }

    pub(super) fn vehicle_prompt(&mut self, p: &flash::Player, pad: u32) -> Option<Dialog> {
        let index = usize::try_from(p.get_global("selected2").int() - 1).ok()?;
        let strings = &self.game.strings;
        let save = self.game.save.as_ref()?;
        let mut panel = self.upgrade_dialog(self.vehicle_label(p)?, None, pad)?;
        let request = if p.get_global("choice1").int() == 3 {
            let model = cell(p, "ShowRoomNames", index);
            let amount = price(p, index).unwrap_or(0);
            if let Some(reason) = self.showroom_error(&model, amount) {
                panel.panel.question = strings.get(reason).into();
                return Some(panel);
            }
            let base = profile_name(strings.get(&model));
            let name = (1..=GARAGE_SLOTS)
                .map(|n| {
                    if n == 1 {
                        base.clone()
                    } else {
                        let suffix = format!(" {n}");
                        format!(
                            "{}{}",
                            base.chars().take(12 - suffix.len()).collect::<String>(),
                            suffix
                        )
                    }
                })
                .find(|name| {
                    !save
                        .garage
                        .iter()
                        .any(|slot| slot.name.eq_ignore_ascii_case(name))
                })?;
            // toplevel sprite 327: actionshowroom defaults to 1 (purchase),
            // Down selects 0 (test drive). Neither action spends on selection.
            let items = [("CF_Purchase_Showroom", 1), ("CF_TestDrive", 0)]
                .into_iter()
                .map(|(label, id)| Item {
                    label: label.into(),
                    value: false,
                    action: Action::Answer(id),
                })
                .collect();
            panel.panel.menu = crate::pause::PauseMenu::new(panel.panel.look.list, items);
            Request {
                op: Showroom,
                index,
                model,
                name,
                amount,
            }
        } else {
            let slot = save.garage.get(index)?;
            let g = save.garage();
            let count = version_count(&g, &slot.car);
            let items = ACTIONS
                .iter()
                .enumerate()
                .filter(|(_, (op, _))| match op {
                    Delete => count > 1,
                    Sell => count < g.slots.len(),
                    Duplicate => g.slots.len() < GARAGE_SLOTS,
                    _ => true,
                })
                .map(|(n, (_, key))| Item {
                    label: (*key).into(),
                    value: false,
                    action: Action::Answer(n as u8),
                })
                .collect();
            panel.panel.menu = crate::pause::PauseMenu::new(panel.panel.look.list, items);
            Request {
                op: List,
                index,
                model: slot.car.clone(),
                name: slot.name.clone(),
                amount: 0,
            }
        };
        panel.request = Some(request);
        Some(panel)
    }

    fn commit_vehicle(
        &mut self,
        p: &flash::Player,
        req: &Request,
        paint: Option<[u8; 2]>,
    ) -> Option<()> {
        if req.op == Buy
            && (self.purchase_error(&req.model, req.amount).is_some()
                || price(p, req.index) != Some(req.amount)
                || cell(p, "ShowRoomNames", req.index) != req.model)
        {
            return None;
        }
        let c = self.career.as_mut()?;
        let save = self.game.save.as_mut()?;
        let (mut garage, record, money) = plan(save, c.kb.money, req)?;
        let active = garage.slots.get_mut(garage.current as usize)?;
        if !self
            .game
            .scene_dir
            .join(format!("{}.glb", active.car))
            .is_file()
        {
            return None;
        }
        if req.op == Buy {
            let path = audio_root(&self.args)
                .join("vehicles")
                .join(format!("{}.physics.json", active.car));
            let data: serde_json::Value =
                serde_json::from_slice(&mc3_assets::overlay::read(path).ok()?).ok()?;
            let mods = serde_json::from_value(data["Mods"].clone()).ok()?;
            active.body.paint = paint;
            active.performance = Some(Performance {
                parts: [0; 15],
                changed_bits: 0,
                rating: rating(&mods, &[0; 15]),
            });
        }
        save.set_garage(&garage);
        save.set_car_record(&req.model, &record);
        save.money = money;
        c.kb.money = money;
        self.game.save_changed = true;
        log::info!(
            "garage {:?} {}, slot {}, balance {money}",
            req.op,
            req.model,
            garage.current
        );
        if req.op != Rename {
            self.reload_garage();
        }
        Some(())
    }

    pub(super) fn vehicle_input(&mut self, mut s: Screen, pad: u32, dt: f32) {
        let mut d = s.dialog.take().unwrap();
        let mut r = d.request.take().unwrap();
        let mut edge = pad & !d.previous;
        d.previous = pad;
        let menu = &mut d.panel.menu;
        menu.step(dt);
        let strings = &self.game.strings;
        let naming = matches!(r.op, Rename | Duplicate);
        if naming {
            for ch in std::mem::take(&mut self.typed) {
                match ch {
                    '\u{8}' => {
                        r.name.pop();
                    }
                    '\n' => edge |= 0x40,
                    '\u{1b}' => edge |= 0x10,
                    c if (c.is_ascii_alphanumeric() || c == ' ') && r.name.len() < 12 => {
                        r.name.push(c)
                    }
                    _ => {}
                }
            }
            const LETTERS: &[u8] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZ 0123456789abcdefghijklmnopqrstuvwxyz";
            if edge & 0x8000 != 0 {
                r.name.pop();
            }
            if edge & 0x2000 != 0 && r.name.len() < 12 {
                r.name.push('A');
            }
            if edge & 0x5000 != 0 {
                let pos = r
                    .name
                    .pop()
                    .and_then(|ch| LETTERS.iter().position(|x| char::from(*x) == ch))
                    .unwrap_or(0);
                r.name.push(
                    LETTERS[(pos
                        + if edge & 0x1000 != 0 {
                            1
                        } else {
                            LETTERS.len() - 1
                        })
                        % LETTERS.len()] as char,
                );
            }
            d.panel.question = format!("{}  {}_", strings.get("CF_Name_Profile"), r.name);
        } else {
            if edge & 0x1000 != 0 {
                menu.up()
            }
            if edge & 0x4000 != 0 {
                menu.down()
            }
        }
        if edge & 0x50 != 0 {
            s.wait_release = true;
            if edge & 0x10 != 0 {
                self.garage_movie = Some(s);
                return;
            }
            if r.op == Showroom {
                let reason = match menu.action() {
                    Some(Action::Answer(1)) => {
                        r.op = Buy;
                        self.purchase_error(&r.model, r.amount)
                    }
                    Some(Action::Answer(0)) => {
                        r.op = TestDrive;
                        self.showroom_error(&r.model, r.amount)
                    }
                    _ => Some("CF_Unavailable"),
                };
                if let Some(key) = reason {
                    s.dialog = self.upgrade_dialog(strings.get(key).into(), None, pad);
                    self.garage_movie = Some(s);
                    return;
                }
                d.panel.question = if r.op == Buy {
                    format!(
                        "{} {} ${}.00",
                        strings.get("CF_Purchase_Showroom"),
                        strings.get(&r.model),
                        r.amount
                    )
                } else {
                    format!("{} {}", strings.get("CF_TestDrive"), strings.get(&r.model))
                };
                let (items, n) = frontend::confirm_items();
                d.panel.menu = crate::pause::PauseMenu::new(d.panel.look.list, items);
                d.panel.menu.selected = n;
            } else if r.op == TestDrive {
                if matches!(menu.action(), Some(Action::Answer(4)))
                    && self.showroom_error(&r.model, r.amount).is_none()
                    && cell(&s.player, "ShowRoomNames", r.index) == r.model
                {
                    self.start_test_drive(
                        &r.model,
                        r.index as i32 + 1,
                        s.swatches.for_row(r.index as i32),
                    );
                }
                if self.loading.is_none() {
                    self.garage_movie = Some(s);
                }
                return;
            } else if r.op == List {
                let Some(Action::Answer(i)) = menu.action() else {
                    self.garage_movie = Some(s);
                    return;
                };
                r.op = ACTIONS[i as usize].0;
                if matches!(r.op, Rename | Duplicate) {
                    self.typed.clear();
                    if r.op == Duplicate {
                        r.name.clear();
                    }
                    d.panel.question = format!("{}  {}_", strings.get("CF_Name_Profile"), r.name);
                    let (items, _) = frontend::confirm_items_mask(1, 1);
                    d.panel.menu = crate::pause::PauseMenu::new(d.panel.look.list, items);
                } else {
                    d.panel.question = match r.op {
                        Sell => {
                            let rec = self.game.save.as_ref().unwrap().car_record(&r.model);
                            r.amount = (rec.spent as f32 * 0.8) as i32;
                            format!(
                                "{} {} ${}.00",
                                strings.get("GE_Sale_String"),
                                strings.get(&r.model),
                                r.amount
                            )
                        }
                        Delete => format!("{} {}", strings.get("CF_Delete_Prof"), r.name),
                        _ => format!("{} {}", strings.get("CF_Load_Prof"), r.name),
                    };
                    let (items, n) = frontend::confirm_items();
                    d.panel.menu = crate::pause::PauseMenu::new(d.panel.look.list, items);
                    d.panel.menu.selected = n;
                }
            } else {
                if naming || matches!(menu.action(), Some(Action::Answer(4))) {
                    if self
                        .commit_vehicle(&s.player, &r, s.swatches.for_row(r.index as i32))
                        .is_none()
                    {
                        s.dialog = self.upgrade_dialog(
                            self.game
                                .strings
                                .get(if naming {
                                    "ID_Error_Duplicate"
                                } else {
                                    "CF_Unavailable"
                                })
                                .into(),
                            None,
                            pad,
                        );
                    }
                }
                self.garage_movie = Some(s);
                return;
            }
        }
        d.request = Some(r);
        s.dialog = Some(d);
        self.garage_movie = Some(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn showroom_opens_on_the_race_car() {
        let names = || ["vp_one", "vp_two", "vp_three"].map(String::from).into_iter();
        assert_eq!(row_of(names(), "vp_three"), 3);
        // FUN_00337230 returns 1 for a vehicle the showroom does not have.
        assert_eq!(row_of(names(), "vp_other"), 1);
        assert_eq!(row_of(std::iter::empty(), "vp_one"), 1);
    }

    #[test]
    fn showroom_and_versions() {
        let mut save = Save::new("Test");
        let mut req = Request {
            op: Buy,
            index: 0,
            model: "first".into(),
            name: "one".into(),
            amount: 1000,
        };
        for op in [Showroom, TestDrive] {
            req.op = op;
            assert!(plan(&save, 3000, &req).is_none());
        }
        req.op = Buy;
        assert!(plan(&save, 999, &req).is_none());
        let (mut g, rec, money) = plan(&save, 3000, &req).unwrap();
        assert_eq!((money, rec.spent), (2000, 1000));
        let installed = Performance {
            parts: [1; 15],
            rating: 10,
            changed_bits: 5,
        };
        g.slots[0].performance = Some(installed);
        save.set_garage(&g);
        save.set_car_record("first", &rec);
        assert!(plan(&save, money, &req).is_none());
        req.op = Duplicate;
        assert!(plan(&save, money, &req).is_none());
        req.name = "two".into();
        let (g, _, _) = plan(&save, money, &req).unwrap();
        assert_eq!(g.current, 1);
        assert_eq!(g.slots[1].performance, Some(installed));
        save.set_garage(&g);
        req.op = Rename;
        req.name = "renamed".into();
        let (g, _, _) = plan(&save, money, &req).unwrap();
        assert_eq!(g.slots[0].name, "renamed");
        assert_eq!(g.slots[1].name, "two");
        req.op = Delete;
        let (g, rec, _) = plan(&save, money, &req).unwrap();
        assert_eq!((g.slots.len(), rec.spent), (1, 1000));
        req.op = Buy;
        req.model = "second".into();
        req.name = "other".into();
        let (g, _, money) = plan(&save, money, &req).unwrap();
        save.set_garage(&g);
        req.op = Load;
        req.model = "first".into();
        assert_eq!(plan(&save, money, &req).unwrap().0.current, 0);
        req.op = Sell;
        req.amount = 800;
        let (g, rec, money) = plan(&save, money, &req).unwrap();
        assert_eq!(
            (g.slots.len(), g.current, money, rec),
            (1, 0, 1800, CarRecord::default())
        );
        assert_eq!(g.slots[0].car, "second");
        assert_eq!(save.garage.len(), 3);
    }

    #[test]
    fn shipped_showroom_and_profile_ids() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/flash/toplevel.pck");
        if !file.exists() {
            return;
        }
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        assert_eq!(first_showroom_model(&file).as_deref(), Some("vp_d_scion_tc_05"));
        assert_eq!(cell(&p, "ShowRoomNames", 0), "vp_d_scion_tc_05");
        assert_eq!(price(&p, 0), Some(16000));
        assert_eq!(price(&p, 1), Some(21200));
        assert_eq!(price(&p, 10000), None);
    }
}

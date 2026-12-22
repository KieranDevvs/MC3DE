//! The top-level movie's host (FUN_00335370): Manage Vehicles, the showroom and the car swap. The movie owns every
//! box, its choices and the version name editor; the engine answers its flags. customisation.md "Manage Vehicles,
//! showroom and body parts".
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::*;
use crate::save::Save;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Rename,
    Duplicate,
    Delete,
    Sell,
    Buy,
}
use Op::*;

struct Request {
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
    path.file_on_disk().then(|| crate::Args { car: Some(path.to_string_lossy().into_owned()), carcfg: None, body: Default::default(), chase: None, ..args.clone() })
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

/// FUN_00333B40's `oktosell`: another model stays, or the sale leaves the money for the cheapest showroom car.
fn may_sell(g: &Garage, model: &str, spent: i32, money: i32) -> bool {
    version_count(g, model) < g.slots.len() || trade_in(spent).saturating_add(money) > 16000
}

/// `readytosell`'s share of the money spent.
fn trade_in(spent: i32) -> i32 {
    (spent as f32 * 0.8) as i32
}

/// FUN_003240B0: an amount with thousands separators. The middle group of a million is padded by the last one's size.
fn amount_text(n: i32) -> String {
    let (low, mid) = (n % 1000, n / 1000 % 1000);
    match n {
        1_000_000.. if mid < 100 && low < 10 => format!("${},00{mid},{low:03}", n / 1_000_000),
        1_000_000.. if mid < 100 => format!("${},0{mid},{low:03}", n / 1_000_000),
        1_000_000.. => format!("${},{mid},{low:03}", n / 1_000_000),
        1000.. => format!("${mid},{low:03}"),
        _ => format!("${n}"),
    }
}

/// The letters of the movie's `SaveProfileLettersNames`, which `PfSlot1` to `PfSlot12` index from 1.
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ 0123456789";

/// FUN_00334A50: a name in the movie's editor. Letters it does not have are blank (FUN_003349F8).
fn write_name(p: &mut flash::Player, name: &str) {
    let mut chars = name.chars();
    for i in 1..=12 {
        let c = chars.next().map_or(' ', |c| c.to_ascii_uppercase());
        let index = LETTERS.find(c).unwrap_or(26);
        p.set_global(&format!("PfSlot{i}"), Value::Int(index as i32 + 1));
    }
}

/// FUN_00334D00: the name in the movie's editor. The game keeps its trailing blanks.
fn read_name(p: &flash::Player) -> String {
    let letter = |i| LETTERS.chars().nth((p.get_global(&format!("PfSlot{i}")).int() - 1).max(0) as usize);
    (1..=12).filter_map(letter).collect::<String>().trim_end().to_owned()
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

/// FUN_00334980: a slot has the name already.
fn taken(g: &Garage, name: &str) -> bool {
    g.slots.iter().any(|s| s.name.trim_end().eq_ignore_ascii_case(name.trim_end()))
}

// Plan changes on copies. A stale selection, invalid name or rejected charge cannot
// leave the career balance out of sync with the save's car record.
fn plan(save: &Save, money: i32, req: &Request) -> Option<(Garage, CarRecord, i32)> {
    let mut g = save.garage();
    let mut rec = save.car_record(&req.model);
    let mut balance = money;
    let copies = version_count(&g, &req.model);
    let name = profile_name(req.name.trim_end());
    if matches!(req.op, Duplicate | Rename) && taken(&g, &name) {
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
            Rename => g.rename(req.index, &name),
            Duplicate => {
                g.current = req.index as u8;
                g.duplicate(&slot, &name);
            }
            Delete if copies > 1 => g.remove(req.index),
            Sell if may_sell(&g, &slot.car, rec.spent, money) => {
                money.checked_add(trade_in(rec.spent))?;
                g.sell(&slot.car, &mut rec, &mut balance);
            }
            _ => return None,
        }
    }
    Some((g, rec, balance))
}

/// The movie's name editor is up: `framaebuttonprof` 6 in Manage Vehicles, `frameShr` 6 in the showroom.
fn editing(p: &flash::Player) -> bool {
    let root = |k: &str| p.get(flash::Obj::Clip(0), k).int();
    match p.get_global("choice1").int() {
        1 => root("framaebuttonprof") == 6,
        3 => root("frameShr") == 6,
        _ => false,
    }
}

/// What the top-level movie showed on the last frame, and the car swap's bookkeeping.
#[derive(Default)]
pub(super) struct Host {
    /// `selected1` and `choice1`; none before the first frame.
    last: Option<[i32; 2]>,
    /// A car was asked for and has not been reported to the movie yet.
    swapped: bool,
    /// The shown car no longer is the current slot's: its slot was sold or deleted.
    stale: bool,
    /// The figures belong to another car (DAT_006179BD).
    refresh: bool,
    shown: Option<(String, Figures)>,
}

impl Screen {
    pub(crate) fn naming(&self) -> bool {
        !self.shop && editing(&self.player)
    }

    /// PC only: the keyboard writes into the movie's name editor. Gives the pad buttons Enter and Escape stand for.
    pub(super) fn type_name(&mut self, typed: &mut Vec<char>) -> u32 {
        let p = &mut self.player;
        let mut pad = 0;
        for c in std::mem::take(typed) {
            let at = p.get_global("selected4").int().clamp(1, 12);
            match c.to_ascii_uppercase() {
                '\n' => pad |= 0x40,
                '\u{1b}' => pad |= 0x10,
                '\u{8}' => {
                    let at = (at - 1).max(1);
                    p.set_global(&format!("PfSlot{at}"), Value::Int(27));
                    p.set_global("selected4", Value::Int(at));
                }
                // The arrow keys: left, right, up and down as the movie's own buttons work.
                '\u{11}' => p.set_global("selected4", Value::Int(if at == 1 { 12 } else { at - 1 })),
                '\u{12}' => p.set_global("selected4", Value::Int(at % 12 + 1)),
                c @ ('\u{13}' | '\u{14}') => {
                    let key = format!("PfSlot{at}");
                    let step = if c == '\u{13}' { 0 } else { 35 };
                    p.set_global(&key, Value::Int((p.get_global(&key).int() + step).rem_euclid(37) + 1));
                }
                c => {
                    let Some(i) = LETTERS.find(c) else { continue };
                    p.set_global(&format!("PfSlot{at}"), Value::Int(i as i32 + 1));
                    p.set_global("selected4", Value::Int((at + 1).min(12)));
                }
            }
        }
        pad
    }
}

impl App {
    pub(crate) fn first_showroom_car(&self) -> Option<String> {
        let tune = std::path::Path::new(self.game.tune_dir.as_deref()?);
        let model = first_showroom_model(&tune.parent()?.join("flash/toplevel.pck"))?;
        let path = self.game.scene_dir.join(format!("{model}.glb"));
        path.file_on_disk().then(|| path.to_string_lossy().into_owned())
    }

    /// The car swap runs (+0x734 not 0).
    pub(super) fn swapping(&self) -> bool {
        self.game.drive_out.is_some() || self.background_load.is_some() || self.loading.is_some()
    }

    /// The shown car's model (+0x7D0) and whether it is a showroom one (DAT_006179B4).
    pub(super) fn shown_car(&self, s: &Screen) -> (String, bool) {
        let own = || (sound::vp_name(self.args.car.as_deref().unwrap_or_default()), self.args.garage_slot.is_none());
        match s.preview {
            Some((3, row)) => (cell(&s.player, "ShowRoomNames", row as usize), true),
            Some((_, row)) => self.game.save.as_ref().and_then(|save| save.garage.get(row as usize)).map_or_else(own, |g| (g.car.clone(), false)),
            None => own(),
        }
    }

    /// The shown car's `vehicle.lst` class, and whether it is a motorcycle.
    pub(super) fn shown_class(&self, s: &Screen) -> (i32, bool) {
        let (model, _) = self.shown_car(s);
        let rec = self.career.as_ref().and_then(|c| c.t.vehicle_recs.get(usize::try_from(c.t.vehicle(&model)).ok()?));
        rec.map_or((-1, false), |r| (r.class, r.bike()))
    }

    /// FUN_00328CC8's test: the career has not opened the car, or this copy of the game lacks it.
    fn showroom_locked(&self, model: &str) -> bool {
        let Some(c) = &self.career else { return true };
        let v = c.t.vehicle(model);
        v < 0
            || !c.u.is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::VP), v, false)
            || !self.game.scene_dir.join(format!("{model}.glb")).file_on_disk()
    }

    /// FUN_00334F88: the versions' list.
    pub(super) fn list_versions(&self, p: &mut flash::Player) {
        let slots = self.game.save.as_ref().map_or(&[][..], |s| &s.garage);
        p.set_global("numberofprofiles", Value::Int(slots.len() as i32));
        p.set_global("FreeSlot", Value::Int((slots.len() < GARAGE_SLOTS) as i32));
        for (i, slot) in slots.iter().take(GARAGE_SLOTS).enumerate() {
            p.set_global_elem("Profilename", i, Value::Str(slot.car.clone()));
        }
    }

    /// FUN_00335068: Manage Vehicles needs a car, and no row opens during a swap.
    fn top_status(&self, p: &mut flash::Player) {
        let busy = self.swapping();
        let cars = self.game.save.as_ref().is_some_and(|s| !s.garage.is_empty());
        // The career's data holds the cars and the money: without it only the shops open.
        let career = self.career.is_some();
        for (i, open) in [cars && career, true, career].into_iter().enumerate() {
            p.set_global_elem("TopLevelStatus", i, Value::Int(if open && !busy { 1 } else { 5 }));
        }
    }

    /// FUN_00334A50: the shown car's name in the editor: the showroom car's short one, or the version's own.
    fn offer_name(&self, s: &mut Screen) {
        let (model, showroom) = self.shown_car(s);
        let name = if showroom {
            self.game.strings.lookup(&format!("{model}_short")).unwrap_or_default().to_owned()
        } else {
            let slot = self.args.garage_slot.and_then(|i| self.game.save.as_ref()?.garage.get(i));
            slot.map(|g| g.name.clone()).unwrap_or_default()
        };
        write_name(&mut s.player, &name);
    }

    /// FUN_00335370, once a frame after the movie's own step.
    pub(super) fn vehicle_host(&mut self, s: &mut Screen, dt: f32) {
        // FUN_003375C0's state 5, or 0x3337F0 for a version: the car has come in.
        if s.host.swapped && !s.preview_loading && !self.swapping() {
            s.host.swapped = false;
            s.host.refresh = true;
            if let Some((1, row)) = s.preview {
                // A version shown in Manage Vehicles becomes the current one.
                if let Some(save) = self.game.save.as_mut() {
                    save.current = row as u8;
                    self.game.save_changed = true;
                }
                s.preview = None;
                let scene = self.args.scene.clone();
                self.career_car(&scene);
            }
            self.offer_name(s);
        }
        let n = |s: &Screen, k: &str| s.player.get_global(k).int();
        // FUN_00333108. Its own name counts as taken as well.
        if n(s, "CheckThisName") == 1 {
            let name = read_name(&s.player);
            let taken = self.game.save.as_ref().is_some_and(|save| taken(&save.garage(), &name));
            s.player.set_global("NameChecked", Value::Int(1 + taken as i32));
            s.player.set_global("CheckThisName", Value::Int(0));
        }
        let now = [n(s, "selected1"), n(s, "choice1")];
        let last = s.host.last.replace(now).unwrap_or([now[0], 0]);
        let (moved, entered) = (now[0] != last[0], now[1] != last[1]);
        match now[1] {
            0 => self.top_level(s, now[0], moved, entered),
            1 => self.manage(s, entered),
            2 if entered => self.shop_status(&mut s.player),
            3 => self.showroom(s, entered),
            _ => {}
        }
        self.preview_vehicle(s, dt);
    }

    /// FUN_00335140 with FUN_00333D28's requests.
    fn top_level(&mut self, s: &mut Screen, row: i32, moved: bool, entered: bool) {
        let n = |s: &Screen, k: &str| s.player.get_global(k).int();
        if n(s, "DisplayPerformance") > 0 {
            s.player.set_global("DisplayPerformance", Value::Int(0));
            s.player.set_global("updateperformance", Value::Int(1));
        }
        self.top_status(&mut s.player);
        if moved || entered {
            s.player.set_global("updateperformance", Value::Int(1));
            s.player.set_global("DisplayUpgrade", Value::Int(0));
            self.list_versions(&mut s.player);
            if let Some(h) = &mut s.hud {
                h.player.set_global("InShowroom", Value::Int(0));
            }
        }
        if n(s, "PurchaseVehicle") == 1 {
            s.player.set_global("PurchaseVehicle", Value::Int(0));
            self.vehicle_request(s, Buy);
        }
        match cell(&s.player, "TopLevelNames", (row - 1).max(0) as usize).as_str() {
            "Garage" => {
                let flags = [("readytoduplicate", Duplicate), ("readytorename", Rename), ("DeleteProfile", Delete), ("readytosell", Sell)];
                if let Some((flag, op)) = flags.into_iter().find(|(flag, _)| n(s, flag) == 1) {
                    s.player.set_global(flag, Value::Int(0));
                    self.vehicle_request(s, op);
                }
                let current = self.game.save.as_ref().map_or(0, |save| save.garage().current);
                s.player.set_global("selected2", Value::Int(current as i32 + 1));
            }
            // Customize opens on the Performance Shop, the showroom on the shown car (FUN_00334690).
            "Shops" if moved => s.player.set_global("selected2", Value::Int(3)),
            "Showroom" if moved => {
                let row = showroom_row(&s.player, &self.shown_car(s).0);
                s.player.set_global("selected2", Value::Int(row));
            }
            _ => {}
        }
    }

    /// FUN_00333D28 in the list, with FUN_00333B40.
    fn manage(&mut self, s: &mut Screen, entered: bool) {
        if entered {
            self.offer_name(s);
        }
        self.show_figures(s);
        let busy = self.swapping();
        let (Some(save), Some(c)) = (&self.game.save, &self.career) else { return };
        let g = save.garage();
        let row = s.player.get_global("selected2").int() - 1;
        let current = row == g.current as i32;
        let model = self.shown_car(s).0;
        let spent = save.car_record(&model).spent;
        let p = &mut s.player;
        let sell = current && !busy && may_sell(&g, &model, spent, c.kb.money);
        p.set_global("oktodelete", Value::Int((current && !busy && version_count(&g, &model) > 1) as i32));
        p.set_global("oktosell", Value::Int(sell as i32));
        p.set_global("currentprofile", Value::Int(current as i32));
        let worth = amount_text(spent.wrapping_mul(4) / 5);
        for (key, id) in [("sellcarstring", "GE_Sale_String"), ("TradeInValue", "TradeInvalue")] {
            p.set_global(key, Value::Str(format!("{} {worth}", self.game.strings.get(id))));
        }
        p.set_global("DisplayPerformance", Value::Int(2));
        p.set_global("updateperformance", Value::Int(1));
    }

    /// 0x335660: the shops' rows for the shown car.
    fn shop_status(&self, p: &mut flash::Player) {
        let cars = self.game.save.as_ref().is_some_and(|s| !s.garage.is_empty());
        let rec = self.career.as_ref().zip(self.game.vehicle_id).and_then(|(c, v)| Some((c, c.t.vehicle_recs.get(v as usize)?)));
        let mut status = [if cars || self.career.is_none() { "1" } else { "5" }; 4];
        if let Some((c, rec)) = rec.filter(|_| cars) {
            if rec.cop() {
                status = ["6"; 4];
            } else if !c.u.is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::PERF), (rec.group << 16) + 1, true) {
                status[2] = "5";
            }
        }
        for (i, v) in status.into_iter().enumerate() {
            p.set_global_elem("ShopStatus", i, Value::Str(v.into()));
        }
    }

    /// FUN_00334690 with FUN_00333198's answer to Accept.
    fn showroom(&mut self, s: &mut Screen, entered: bool) {
        if entered {
            if let Some(h) = &mut s.hud {
                h.player.set_global("InShowroom", Value::Int(1));
            }
            let models: Vec<_> = (0..).map(|i| cell(&s.player, "ShowRoomNames", i)).take_while(|m| m.starts_with("vp_")).collect();
            for (i, model) in models.iter().enumerate() {
                let owned = self.game.save.as_ref().is_some_and(|save| save.garage.iter().any(|g| g.car.eq_ignore_ascii_case(model)));
                let status = if owned { "3" } else if self.showroom_locked(model) { "5" } else { "2" };
                s.player.set_global_elem("ShowRoomStatus", i, Value::Str(status.into()));
            }
            s.host.refresh = true;
            if self.shown_car(s).1 {
                self.offer_name(s);
            }
        }
        if s.host.refresh {
            s.player.set_global("DisplayPerformance", Value::Int(1));
            s.player.set_global("updateperformance", Value::Int(1));
        }
        self.show_figures(s);
        let row = (s.player.get_global("selected2").int() - 1).max(0);
        let ready = !self.swapping() && self.showroom_ready(s, row);
        let owned = cell(&s.player, "ShowRoomStatus", row as usize) == "3";
        let count = self.game.save.as_ref().map_or(0, |save| save.garage.len());
        let answer = match ready {
            false => 0,
            true if owned || count >= GARAGE_SLOTS => {
                let id = if owned { "ID_Error_Owned" } else { "ID_Error_Too_Many_Owned" };
                s.player.set_global("txtError_limitslots", Value::Str(self.game.strings.get(id).into()));
                2
            }
            true => {
                s.player.set_global("txtConfirmation_PurchaseShowroom", Value::Str(self.game.strings.get("CF_Purchase_Showroom").into()));
                1
            }
        };
        s.player.set_global("oktobuy", Value::Int(answer));
        let button = s.player.get_global("ShoulderInput").int();
        if answer == 1 && matches!(button, 1 | 2) {
            let model = self.shown_car(s).0;
            if s.player.get_global("NoPaint").int() == 0 {
                s.swatches.cycle(self, row, &model, button);
            }
            s.player.set_global("ShoulderInput", Value::Int(0));
        }
    }

    /// The highlighted showroom row's car is the one shown.
    fn showroom_ready(&self, s: &Screen, row: i32) -> bool {
        self.shown_car(s).0.eq_ignore_ascii_case(&cell(&s.player, "ShowRoomNames", row as usize))
    }

    /// The movie's `testdrive`: the shown car leaves for the city.
    pub(super) fn test_drive_shown(&mut self, s: &Screen) {
        let row = s.player.get_global("selected2").int();
        self.start_test_drive(&self.shown_car(s).0, row, s.swatches.for_row(row - 1));
    }

    /// FUN_0032F0A0 for the shown car after a swap.
    fn show_figures(&mut self, s: &mut Screen) {
        let model = self.shown_car(s).0;
        if !std::mem::take(&mut s.host.refresh) && s.host.shown.as_ref().is_some_and(|(m, _)| *m == model) {
            return;
        }
        let Some(args) = self.preview_args(s, s.preview) else { return };
        if s.host.shown.as_ref().is_none_or(|(m, _)| *m != model) {
            s.host.shown = Figures::load(self, &model).map(|f| (model, f));
        }
        let levels = crate::installed_parts(args.performance, crate::player_carcfg(&args).as_ref());
        if let Some((_, figures)) = &s.host.shown {
            figures.write_bars(&mut s.player, &levels);
        }
    }

    // Use a temporary load request. The active slot, args and wallet remain authoritative.
    fn preview_vehicle(&mut self, s: &mut Screen, dt: f32) {
        if self.career.is_none() {
            return;
        }
        let choice = s.player.get_global("choice1").int();
        let row = s.player.get_global("selected2").int() - 1;
        let current = self.game.save.as_ref().map_or(0, |save| save.garage().current as i32);
        let empty = self.game.save.as_ref().is_none_or(|save| save.garage.is_empty());
        let target = match choice {
            1 if row >= 0 && row != current => Some((choice, row)),
            3 if row >= 0 && !self.showroom_ready(s, row) => Some((choice, row)),
            // The shown model stays, whoever owns it. With no slots the last showroom car stays too.
            3 => s.preview,
            _ if empty => s.preview,
            _ => None,
        };
        if s.pending_preview != target {
            s.pending_preview = target;
            s.preview_time = 0.;
        }
        s.preview_time += dt;
        if self.loading.is_some() || self.background_load.is_some() {
            return;
        }
        if choice == 0 && self.game.drive_out.is_none() {
            if empty {
                // The garage's exit takes the shown showroom car along.
                if s.preview.is_some() && let Some(args) = self.preview_args(s, s.preview) {
                    self.args = args;
                    s.preview = None;
                }
            } else if self.args.garage_slot.is_none() {
                // DAT_006179B4 at the top level (FUN_00335140): a race's showroom car makes way for the current slot's.
                let scene = self.args.scene.clone();
                self.career_car(&scene);
                s.host.stale = true;
            }
        }
        let target = target.filter(|_| s.preview.is_some() || choice != 0);
        // The shown car leaves first (FUN_00332090); the selection at its end is the one loaded (state 4).
        if let Some(d) = self.game.drive_out {
            // A locked row's car never comes in: +0x7C8 stays 0 (0x3332A4).
            let locked = matches!(target, Some((3, row)) if cell(&s.player, "ShowRoomStatus", row as usize) == "5");
            // +0x7C8 > 0.3: the row has stood still.
            if d == crate::garage::DriveOut::Done && !locked && (target.is_none() || s.preview_time > 0.3) {
                let (target, args) = match self.preview_args(s, target) {
                    Some(args) => (target, args),
                    None => (None, self.args.clone()),
                };
                self.load_preview(s, target, args);
            }
            return;
        }
        if s.preview == target && !s.host.stale {
            return;
        }
        // FUN_00333A48: a row held for more than 0.5 s (+0x7CC). The current car comes back at once.
        if target.is_some() && s.preview_time <= 0.5 {
            return;
        }
        let args = self.preview_args(s, target);
        let clock = self.game.clock;
        match &mut self.game.garage_cam {
            Some(g) if self.game.car.is_some() => {
                g.cam.move_to(&g.shared, &g.views, g.city, crate::garage::OVERVIEW, crate::garage::DriveOut::MOVE, clock, true);
                self.game.drive_out = Some(crate::garage::DriveOut::start(clock));
                log::info!("garage drive-out for {target:?}");
                s.player.set_global("oktobuy", Value::Int(0));
                // The stream is the leaving car's class (its name +0x7D0).
                let model = self.shown_car(s).0;
                let class = self.career.as_ref().and_then(|c| {
                    let rec = c.t.vehicle_recs.get(usize::try_from(c.t.vehicle(&model)).ok()?)?;
                    crate::hud::VEHICLE_CLASSES.get(usize::try_from(rec.class).ok()?)
                });
                if let (Some(sound), Some(class)) = (&mut self.sound, class) {
                    sound.garage_drive_out(class);
                }
            }
            _ => {
                if let Some(args) = args {
                    self.load_preview(s, target, args);
                }
            }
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
            if !file.file_on_disk() {
                return None;
            }
            args.car = Some(file.to_string_lossy().into_owned());
        }
        Some(args)
    }

    fn load_preview(&mut self, s: &mut Screen, target: Option<(i32, i32)>, args: crate::Args) {
        log::info!("garage preview {target:?} {:?}", args.car);
        s.preview = target;
        s.host.swapped = true;
        s.host.stale = false;
        s.camera_choice = Default::default();
        s.preview_loading = true;
        self.begin_background_load(args);
    }

    /// One of the movie's requests. The change is planned on copies: a refused one leaves the profile alone and puts
    /// the career's money back into the movie.
    fn vehicle_request(&mut self, s: &mut Screen, op: Op) {
        let row = s.player.get_global("selected2").int() - 1;
        let (model, _) = self.shown_car(s);
        let shown_row = showroom_row(&s.player, &model) - 1;
        let paint = s.swatches.for_row(shown_row);
        let money = self.career.as_ref().map_or(0, |c| c.kb.money);
        let amount = if op == Buy { money - dollars(&s.player.get_global("Fortune").text()) } else { 0 };
        let model = match self.game.save.as_ref().and_then(|save| save.garage.get(row.max(0) as usize)) {
            Some(slot) if op != Buy => slot.car.clone(),
            _ => model,
        };
        let req = Request { op, index: row.max(0) as usize, model, name: read_name(&s.player), amount };
        let sound = op != Buy || price(&s.player, shown_row as usize) == Some(amount);
        let done = sound && self.commit_vehicle(&req, paint).is_some();
        if !done {
            log::warn!("garage {op:?} of {} refused", req.model);
        }
        let cash = Value::Str(format!("${}.00", self.career.as_ref().map_or(0, |c| c.kb.money)));
        s.player.set_global("updateMoney", Value::Int(0));
        s.player.set_global("Fortune", cash.clone());
        if let Some(h) = s.hud.as_mut().filter(|_| matches!(op, Buy | Sell)) {
            h.player.set_global("Fortune", cash);
            h.player.set_global("updateMoney", Value::Int(1));
        }
        if done {
            let scene = self.args.scene.clone();
            self.career_car(&scene);
            if matches!(op, Delete | Sell) {
                s.player.set_global("oktosell", Value::Int(0));
                s.player.set_global("oktodelete", Value::Int(0));
                // 0x333480: with every car sold the first showroom car comes in.
                if self.args.garage_slot.is_none() && let Some(car) = self.first_showroom_car() {
                    self.args.car = Some(car);
                }
                s.host.stale = true;
            }
            s.preview = None;
        }
        self.list_versions(&mut s.player);
    }

    fn commit_vehicle(&mut self, req: &Request, paint: Option<[u8; 2]>) -> Option<()> {
        let c = self.career.as_mut()?;
        let save = self.game.save.as_mut()?;
        let (mut garage, record, money) = plan(save, c.kb.money, req)?;
        if req.op == Buy {
            let active = garage.slots.get_mut(garage.current as usize)?;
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
        Some(())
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
        req.model = "first".into();
        req.op = Sell;
        let (g, rec, money) = plan(&save, money, &req).unwrap();
        assert_eq!(
            (g.slots.len(), g.current, money, rec),
            (1, 0, 1800, CarRecord::default())
        );
        assert_eq!(g.slots[0].car, "second");
        assert_eq!(save.garage.len(), 3);
    }

    #[test]
    fn the_last_model_sells_above_the_cheapest_price() {
        let slot = |car: &str| Slot { car: car.into(), name: car.into(), config: None, body: Body::default(), performance: None };
        let mut g = Garage { slots: vec![slot("one"), slot("one")], current: 0 };
        assert_eq!([may_sell(&g, "one", 16000, 3200), may_sell(&g, "one", 16000, 3201)], [false, true]);
        g.slots.push(slot("two"));
        assert!(may_sell(&g, "one", 0, 0));
    }

    #[test]
    fn amounts() {
        assert_eq!([0, 999, 1005, 16000].map(amount_text), ["$0", "$999", "$1,005", "$16,000"]);
        assert_eq!([1_234_567, 1_050_020, 1_050_003].map(amount_text), ["$1,234,567", "$1,050,020", "$1,0050,003"]);
    }

    /// Buy Vehicles on the shipped movie.
    #[test]
    fn the_movie_buys() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/flash/toplevel.pck");
        let Some(mut p) = file.on_disk().then(|| load_flash(&file).unwrap()) else { return };
        p.step().unwrap();
        for (key, v) in [("system", "ps2"), ("Fortune", "$22000.00")] {
            p.set_global(key, Value::Str(v.into()));
        }
        p.set_global("selected1", Value::Int(3));
        p.set_global("fromtestdrive", Value::Int(1));
        let step = |p: &mut flash::Player, pad: u32| {
            for i in 0..50 {
                p.set_pad(if i == 0 { pad } else { 0 });
                p.update(0.033).unwrap();
            }
        };
        step(&mut p, 0);
        assert_eq!(p.get_global("choice1").int(), 3);
        p.set_global_elem("ShowRoomStatus", 0, Value::Str("2".into()));
        p.set_global("oktobuy", Value::Int(1));
        write_name(&mut p, "Scion tC");
        assert_eq!(read_name(&p), "SCION TC");
        step(&mut p, 0);
        // Accept, then Purchase. The version keeps the name offered.
        step(&mut p, 0x40);
        assert_eq!((p.get_global("boxisonscreen").int(), p.get_global("PurchaseVehicle").int()), (1, 0));
        step(&mut p, 0x40);
        assert_eq!((p.get_global("PurchaseVehicle").int(), p.get_global("choice1").int()), (1, 0));
        assert_eq!((p.get_global("Fortune").text(), p.get_global("updateMoney").int()), ("$6000.00".into(), 1));
    }

    #[test]
    fn shipped_showroom_and_profile_ids() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/flash/toplevel.pck");
        if !file.on_disk() {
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

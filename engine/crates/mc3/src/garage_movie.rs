//! MenuGarage (FUN_00335140). Let the original timelines own selection and confirmation.
use mc3_assets::fs::OnDisk as _;
mod body;
mod dealer;
mod detail;
mod help;
mod lettering;
mod logos;
pub(super) mod drive;
mod paint;
mod stats;
mod suspension;
mod unlocks;
mod vehicles;
pub(crate) use vehicles::editor_car;
mod views;
pub(super) use views::side_exhaust;
use stats::{Figures, Panel};
use super::{
    App, audio_root, career, current_slot_mut,
    flash::{self, Value},
    garage::*,
    load_flash, sound,
};

fn apply_finish(
    app: &mut App,
    p: &flash::Player,
    price: i32,
    set: impl FnOnce(&mut Body, &mut CarRecord),
) -> Option<i32> {
    let vp = sound::vp_name(app.args.car.as_deref()?);
    let save = app.game.save.as_mut()?;
    let career = app.career.as_mut()?;
    let balance = career.kb.money.checked_sub(price)?;
    if balance < 0 || price < 0 || p.get_global("Fortune").text() != format!("${balance}.00") {
        return None;
    }
    let mut rec = save.car_record(&vp);
    rec.spent = rec.spent.checked_add(price)?;
    let body = &mut current_slot_mut(save, &app.args)?.body;
    set(body, &mut rec);
    app.args.body = *body;
    save.set_car_record(&vp, &rec);
    save.money = balance;
    career.kb.money = balance;
    app.game.save_changed = true;
    log::info!(
        "garage finish {:?} cost {price} balance {balance}",
        app.args.body
    );
    Some(balance)
}
pub(super) struct Hud {
    pub player: flash::Player,
    pub textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
}

fn sync_parts(p: &mut flash::Player, cfg: &Upgrades, prices: &Prices, rec: &CarRecord, cap: u8) {
    suspension::sync(p, cfg, rec);
    for (cat, names) in PRICE_LISTS.iter().enumerate() {
        for (item, name) in names.iter().enumerate() {
            let current = cfg.level(cat, item);
            let key = name.trim_end_matches("UpgradePrice");
            let key = match key {
                "Headers" => "Header",
                "Computer" => "CPU",
                _ => key,
            };
            p.set_global(&format!("CurrentLevel{key}"), Value::Int(current.into()));
            for l in 0..prices.len(cat, item).min(4) {
                // FUN_00328E58: the fitted level, the stock part (no label), a bought level, an open one, a shut one.
                let v = if l == current as i32 {
                    4
                } else if l == 0 {
                    1
                } else if rec.owns(cat, item, l as u8) {
                    3
                } else if l <= cap as i32 {
                    2
                } else {
                    5
                };
                p.set_global_elem(&status(name), l as usize, Value::Int(v));
            }
        }
    }
}

fn restore_shop(p: &mut flash::Player) {
    for (key, n) in [("selected1", 2), ("selected2", 3), ("fromshop", 1)] {
        p.set_global(key, Value::Int(n));
    }
}

impl Screen {
    /// FUN_00335BC8: a song's title slides in on the garage's overlay movie.
    pub(super) fn show_song(&mut self, title: &str) {
        if let Some(h) = &mut self.hud {
            h.player.set_global("musicTrack", Value::Str(title.chars().take(149).collect()));
            h.player.set_global("musicChanged", Value::Int(1));
        }
    }

    /// The colour of the HUD preview while the Paint Shop's Hud menu is entered.
    pub(super) fn hud_preview_color(&self, installed: [f32; 4]) -> Option<[f32; 4]> {
        self.paint.as_ref()?.hud_color(&self.player, installed)
    }

    pub(super) fn heading(&self) -> String {
        if self.hidden {
            return "garage:hidden".into();
        }
        let id = if let Some(c) = &self.paint {
            c.resolve(&self.player).0
        } else if self.detail.is_some() {
            detail::label(&self.player)
        } else if let Some(v) = &self.visual {
            v.selection(&self.player).0
        } else {
            selection(&self.player, self.shop).0
        };
        let help = self
            .hud
            .as_ref()
            .is_some_and(|h| h.player.get_global("ShowHelp").int() == 1);
        format!(
            "garage:{}{}{}",
            id,
            if help { ":help" } else { "" },
            if self.blocking() { ":dialog" } else { "" }
        )
    }

    fn installed(&mut self, cfg: Upgrades, rec: &CarRecord, balance: i32) {
        self.cfg = cfg;
        sync_parts(&mut self.player, &self.cfg, &self.prices, rec, self.cap);
        self.player.set_global("gotoinstallation", Value::Int(0));
        self.player.set_global("updateMoney", Value::Int(0));
        let cash = Value::Str(format!("${balance}.00"));
        self.player.set_global("Fortune", cash.clone());
        if let Some(h) = &mut self.hud {
            h.player.set_global("Fortune", cash);
            h.player.set_global("updateMoney", Value::Int(1));
        }
        self.panel.refresh();
        self.sold = true;
        self.player.set_global("boxisonscreen", Value::Int(0));
        self.player.set_global("hidehelp", Value::Int(0));
        self.wait_release = true;
    }

    // The 350Z movie reasserts the dismissed brand box every frame until the next
    // submenu. Only suppress it on the part list returned by the sale.
    fn settle_sale(p: &mut flash::Player, sold: &mut bool) {
        if !*sold {
            return;
        }
        if (1..=3).contains(&p.get_global("choice1").int()) && p.get_global("choice2").int() == 0 {
            p.set_global("boxisonscreen", Value::Int(0));
            p.set_global("hidehelp", Value::Int(0));
        } else {
            *sold = false;
        }
    }

    pub(super) fn blocking(&self) -> bool {
        self.player.get_global("boxisonscreen").int() != 0
    }

    fn update_hud(&mut self, strings: &super::strings::Strings, pad: u32, dt: f32) {
        let shop = match (self.shop, &self.detail, &self.paint, &self.visual) {
            (false, ..) => help::Shop::Top,
            (_, Some(_), ..) => help::Shop::Detail,
            (_, _, Some(_), _) => help::Shop::Paint,
            (.., Some(_)) => help::Shop::Body,
            _ => help::Shop::Performance,
        };
        let p = &self.player;
        let Some(h) = self.hud.as_mut() else { return };
        // FUN_00323A08 cuts the text to the garage's 250-byte buffer.
        let text: String = strings.lookup(help::key(p, shop)).unwrap_or_default().chars().take(249).collect();
        h.player.set_global("txtHelp", Value::Str(text));
        h.player.set_global("HideHelp", p.get_global("HideHelp"));
        h.player
            .set_pad(if p.get_global("boxisonscreen").int() == 0 {
                pad & 0x100
            } else {
                0
            });
        if let Err(e) = h.player.update(dt) {
            log::warn!("garage HUD: {e:#}");
            self.hud = None;
            return;
        }
        h.player.sounds.clear();
    }
}

pub struct Screen {
    pub(super) hud: Option<Hud>,
    pub(super) hidden: bool,
    r3: bool,
    sold: bool,
    pub player: flash::Player,
    pub textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
    preview: Option<(i32, i32)>,
    pending_preview: Option<(i32, i32)>,
    preview_time: f32,
    pub(super) preview_loading: bool,
    swatches: dealer::Swatches,
    host: vehicles::Host,
    panel: Panel,
    camera_choice: views::Choice,
    suspension: suspension::Demo,
    /// The turbo level the shown car's scoop is sized for, while the Turbo menu is open.
    scoop: Option<u8>,
    /// The level highlighted in the open Brakes menu, and the brake model the shown car was last given.
    brake_level: Option<u8>,
    brakes: Option<u8>,
    detail: Option<detail::Catalog>,
    paint: Option<paint::Catalog>,
    visual: Option<body::Catalog>,
    shop: bool,
    wait_release: bool,
    pub(super) hud_preview: Option<super::hud::ColorPreview>,
    prices: Prices,
    cfg: Upgrades,
    cap: u8,
}

fn status(name: &str) -> String {
    name.replace("Price", "Status")
}

// The arc's two edit fields read the scalar Names, never the id arrays directly.
// PowerUpgradeNames puts Turbo first, unlike the config's FIRST table.
fn selection(p: &flash::Player, shop: bool) -> (String, bool) {
    row(p, shop, true)
}

/// The highlighted row's name. With `brands`, the manufacturer in the mechanic's box replaces the level under it.
fn row(p: &flash::Player, shop: bool, brands: bool) -> (String, bool) {
    let n = |k| p.get_global(k).int();
    let entry = |array: &str, index: i32| match p.get_global(array) {
        Value::Object(o) if index > 0 => p.get(o, &(index - 1).to_string()).text(),
        _ => String::new(),
    };
    let choice = n("choice1");
    let first = n("selected1");
    let second = n("selected2");
    if !shop {
        return if choice == 1 {
            (entry("Profilename", second), true)
        } else if choice == 3 {
            (entry("ShowRoomNames", second), true)
        } else if choice == 2 {
            (entry("ShopNames", second), (1..=4).contains(&second))
        } else {
            (
                entry("TopLevelNames", first),
                true,
            )
        };
    }
    if choice == 0 {
        return (entry("UpgradeTypesNames", first), true);
    }
    let (group, part) = match choice {
        1 => ("PowerUpgradeNames", ""),
        2 => ("TransmissionUpgradeNames", ""),
        3 => ("ChassisUpgradeNames", ""),
        4 => ("", "Tires"),
        5 => ("", "Brakes"),
        _ => return (String::new(), false),
    };
    let (key, level) = if group.is_empty() {
        (part, second)
    } else {
        let item = n("choice2");
        let id = entry(group, if item == 0 { second } else { item });
        let part = match id.as_str() {
            "Airbags" | "Hydraulics" => return suspension::label(p, id, item),
            "Turbo" => "Turbo",
            "Intake" => "Intake",
            "Headers" => "Headers",
            "Exhaust_Level" => "Exhaust",
            "Computer" => "Computer",
            "Engine_Upgrade" => "Engine",
            "Nitrous_Level" => "Nitrous",
            "Clutch" => "Clutch",
            "Gear_Kits" => "GearKits",
            "Suspension_Level" => "Suspension",
            "Sway_Bars" => "SwayBars",
            _ => return (id, false),
        };
        if item == 0 {
            return (id, true);
        }
        (part, n("selected3"))
    };
    let label = entry(&format!("{key}UpgradeNames"), level);
    let brand_index = if group.is_empty() {
        n("selected3")
    } else {
        n("selected4")
    };
    if brands && n("boxisonscreen") == 1 && brand_index > 0 {
        let brand = entry(&format!("{key}UpgradeBrand"), brand_index);
        if !brand.is_empty() {
            return (brand, true);
        }
    }
    (label, true)
}

impl Screen {
    // Read the installed indicators instead of assuming the carousel follows the config byte order.
    fn change(&self) -> Option<(usize, usize, u8)> {
        let mut changed = None;
        for (cat, names) in PRICE_LISTS.iter().enumerate() {
            for (item, name) in names.iter().enumerate() {
                let Value::Object(o) = self.player.get_global(&status(name)) else {
                    continue;
                };
                for level in 0..self.prices.len(cat, item) {
                    if self.player.get(o, &level.to_string()).int() == 4
                        && level != self.cfg.level(cat, item) as i32
                    {
                        if changed.is_some() || level > 3 {
                            return None;
                        }
                        changed = Some((cat, item, level as u8));
                    }
                }
            }
        }
        changed
    }

    fn transaction(&self, mut rec: CarRecord, money: i32) -> Option<(Upgrades, CarRecord, i32)> {
        let Some((cat, item, level)) = self.change() else {
            return suspension::sale(self, rec, money);
        };
        let owned = level == 0 || rec.owns(cat, item, level);
        let cost = if owned {
            0
        } else {
            let price = self.prices.price(cat, item, level as usize);
            if level > self.cap || price <= 0 {
                return None;
            }
            price
        };
        if cost > money
            || self.player.get_global("Fortune").text() != format!("${}.00", money - cost)
        {
            return None;
        }
        let mut cfg = self.cfg.clone();
        cfg.set_level(cat, item, level);
        rec.spent = rec.spent.checked_add(cost)?;
        let mut balance = money - cost;
        Shop {
            cfg: &mut cfg,
            rec: &mut rec,
            prices: &self.prices,
            money: &mut balance,
            perf_menu: true,
            airbag_pattern: None,
            dirty: false,
        }
        .installed(cat, item);
        Some((cfg, rec, balance))
    }
}

impl App {
    pub(super) fn garage_screen(&self, shop: bool) -> Option<Screen> {
        self.load_garage_screen(if shop { 3 } else { 0 })
    }

    fn load_garage_screen(&self, index: i32) -> Option<Screen> {
        let shop = index != 0;
        let body_shop = index == 1;
        let dir = std::path::Path::new(self.game.tune_dir.as_deref()?)
            .parent()?
            .join("flash");
        let vp = sound::vp_name(self.args.car.as_deref()?);
        let file = if index == 4 {
            format!("ds_{vp}.pck")
        } else if index == 2 {
            format!("ps_{vp}.pck")
        } else if body_shop {
            format!("vs_{vp}.pck")
        } else if shop {
            format!("ms_{vp}.pck")
        } else {
            "toplevel.pck".to_owned()
        };
        let mut p = load_flash(&dir.join(&file))?;
        p.step().ok()?;
        p.set_global("system", Value::Str("ps2".into()));
        let save = self.game.save.as_ref();
        let money = self
            .career
            .as_ref()
            .map_or_else(|| save.map_or(0, |s| s.money), |c| c.kb.money);
        p.set_global("Fortune", Value::Str(format!("${money}.00")));
        p.set_global(
            "numberofprofiles",
            Value::Int(save.map_or(0, |s| s.garage.len() as i32)),
        );
        let mut hud = load_flash(&dir.join("garage.pck")).and_then(|mut player| {
            player.step().ok()?;
            player.set_global("system", Value::Str("ps2".into()));
            player.set_global("lang", Value::Str(self.args.settings.lang().into()));
            player.set_global("Fortune", p.get_global("Fortune"));
            Some(Hud {
                player,
                textures: Default::default(),
            })
        });
        // FUN_00335CA0 (strings 0x650E7F..0x651700).
        for (key, id) in [
            ("mainMenu", "G_MainMenu"),
            ("txtPrompt_L3", "PR_HideMenus"),
            ("txtPrompt_Freecamera", "PR_HideMenus"),
            ("txtPrompt_toggleCamera", "PR_ToggleCamera"),
            ("txtPrompt_HideMenus", "PR_ToggleCamera"),
            ("txtYes", "Yes"),
            ("txtNo", "No"),
            ("txtOK", "IO_OK"),
            ("txtMemCard_choice_Retry", "IO_Retry"),
            ("txtMemCard_choice_Cancel", "IO_ContinueNoSave"),
            ("txtMemCard_choice_Exit", "IO_Exit"),
            ("txtPrompt_accept", "PR_Accept"),
            ("txtPrompt_back", "PR_Back"),
            ("txtPrompt_help", "Show_Help"),
            ("txtPrompt_hidehelp", "Show_Help"),
            ("txtPrompt_Zoom", "PR_Zoom"),
            ("txtPrompt_Music", "PR_ChangeMusic"),
            ("txtPrompt_R2L2_colors", "CP_ChangeCarColor"),
            ("txtPrompt_R2L2_opacity", "CP_ChangeColorAlpha"),
            ("txtPrompt_R2L2", "CP_ChangeColorBrightness"),
            ("txtPrompt_circlesquare", "CF_Add_Color"),
            ("txtLegendInstalled", "PR_WhiteBox"),
            ("txtLegendUpgrade", "PR_RedBox"),
            ("PickaBrand", "PickABrand"),
            ("txtConfirmation_part", "CF_Install_Part"),
            ("txtConfirmation_color", "CF_Install_Color"),
            ("txtConfirmation_nameprofile", "CF_Name_Profile"),
            ("txtConfirmation_loadprofile", "CF_Load_Prof"),
            ("txtConfirmation_deleteprofile", "CF_Delete_Prof"),
            ("txtConfirmation_saveprofile", "CF_Save_Prof"),
            ("txtConfirmation_exitToplevel", "CF_ExitTopLevel"),
            ("txtConfirmation_testdrive", "CF_TestDrive"),
            ("txtChoice_loadprofile", "CF_Load_Prof"),
            ("txtChoice_deleteprofile", "CH_Delete_Prof"),
            ("txtChoice_renameprofile", "CH_Rename_Prof"),
            ("txtChoice_duplicateprofile", "CH_Dupe_Prof"),
            ("txtChoice_sellprofile", "CH_Sell_Prof"),
            ("txtMsg_freeslot", "Msg_Freeslot"),
            ("txtMsg_checking", "Msg_Checking"),
            ("txtError_duplicate", "ID_Error_Duplicate"),
            ("txtError_freeslot", "ID_Error_Freeslot"),
            ("txtError_installed", "ID_Error_Installed"),
            ("txtError_vehiclelocked", "ID_Error_VehicleLocked"),
            ("txtError_genericlocked", "ID_Error_GenericLocked"),
            ("txtError_locked", "ID_Error_GenericLocked"),
            ("txtError_nomoney", "ID_Error_No_Money"),
            ("txtError_loading", "CF_WaitWhileLoading"),
            ("txtError_unavailable", "CF_Unavailable"),
            ("txtStatus_unavailable", "CF_Unavailable"),
            ("txtStatus_purchased", "ST_Purchased"),
            ("txtStatus_installed", "ST_Installed"),
            ("txtStatus_locked", "ST_Locked"),
            ("txtStatus_prize", "m_StatusPrize"),
        ] {
            if let Some(t) = self.game.strings.lookup(id) {
                p.set_global(key, Value::Str(t.into()));
                if let Some(h) = &mut hud {
                    h.player.set_global(key, Value::Str(t.into()));
                }
            }
        }
        let mut cfg = Upgrades::default();
        let mut cap = 0;
        let prices = Prices::from_player(&p);
        let visual = if body_shop {
            p.set_global(
                "ShopName",
                Value::Str(self.game.strings.get("Visual_Shop").into()),
            );
            Some(body::Catalog::new(self, &mut p)?)
        } else {
            None
        };
        let detail = if index == 4 {
            p.set_global(
                "ShopName",
                Value::Str(self.game.strings.get("Detail_Shop").into()),
            );
            Some(detail::Catalog::new(self, &mut p)?)
        } else {
            None
        };
        let paint = if index == 2 {
            p.set_global(
                "ShopName",
                Value::Str(self.game.strings.get("Paint_Shop").into()),
            );
            Some(paint::Catalog::new(self, &mut p)?)
        } else {
            None
        };
        if index == 3 {
            p.set_global(
                "ShopName",
                Value::Str(self.game.strings.get("Mechanichal_Shop").into()),
            );
            let perf = self.args.performance.or_else(|| {
                super::player_carcfg(&self.args)
                    .as_ref()
                    .map(super::preset_performance)
            });
            if let Some(perf) = perf {
                cfg.state = perf.parts;
                cfg.changed = perf.changed_bits;
            }
            if let Some(c) = &self.career {
                let group = self
                    .game
                    .vehicle_id
                    .and_then(|v| c.t.vehicle_recs.get(v as usize))
                    .map_or(-1, |r| r.group);
                cap = max_level(
                    |g, l| {
                        c.u.is_unlocked(
                            &c.kb.p,
                            career::Kind::Builtin(career::reward::PERF),
                            (g << 16) + l,
                            true,
                        )
                    },
                    group,
                    false,
                );
            }
            let rec = save.map(|s| s.car_record(&vp)).unwrap_or_default();
            sync_parts(&mut p, &cfg, &prices, &rec, cap);
        } else if !shop {
            self.list_versions(&mut p);
        }
        log::info!("garage movie {file}, cap {cap}, money {money}");
        Some(Screen {
            hud,
            hidden: false,
            r3: false,
            preview: None,
            pending_preview: None,
            preview_time: 0.,
            preview_loading: false,
            swatches: Default::default(),
            host: Default::default(),
            panel: Panel::new((index == 3).then(|| Figures::load(self, &vp)).flatten()),
            camera_choice: Default::default(),
            suspension: Default::default(),
            scoop: None,
            brake_level: None,
            brakes: None,
            sold: false,
            player: p,
            textures: Default::default(),
            visual,
            paint,
            detail,
            shop,
            wait_release: true,
            hud_preview: None,
            prices,
            cfg,
            cap,
        })
    }

    fn apply_garage_sale(&mut self, s: &mut Screen, quote: Option<AutoUpgrade>) -> Option<()> {
        let c = self.career.as_mut()?;
        let save = self.game.save.as_mut()?;
        let vp = sound::vp_name(self.args.car.as_deref()?);
        let (cfg, rec, balance) = if let Some(expected) = quote {
            let (q, cfg, rec, money) = s.auto(save.car_record(&vp), c.kb.money);
            if q != expected || q.count == 0 {
                return None;
            }
            (cfg, rec, money)
        } else {
            s.transaction(save.car_record(&vp), c.kb.money)?
        };
        let path = audio_root(&self.args)
            .join("vehicles")
            .join(format!("{vp}.physics.json"));
        let json: serde_json::Value =
            serde_json::from_slice(&mc3_assets::overlay::read(path).ok()?).ok()?;
        let mods = serde_json::from_value(json["Mods"].clone()).ok()?;
        let resize = quote.is_some() || cfg.state[3] != s.cfg.state[3];
        let perf = Performance {
            parts: cfg.state,
            changed_bits: cfg.changed,
            rating: rating(&mods, &cfg.state),
        };
        current_slot_mut(save, &self.args)?.performance = Some(perf);
        self.args.performance = Some(perf);
        save.set_car_record(&vp, &rec);
        save.money = balance;
        c.kb.money = balance;
        self.game.save_changed = true;
        if resize {
            self.keep_scoop();
        }
        // FUN_0032E710's end: Auto Upgrade leaves the discs of the brake level, as does buying brakes, whose menu the
        // movie leaves before the sale. A level no row has makes the next frame see the Brakes menu left.
        if quote.is_some() || cfg.state[11] != s.cfg.state[11] {
            s.brake_level = Some(u8::MAX);
        }
        s.installed(cfg, &rec, balance);
        log::info!("garage installed {vp} {:?}, money {balance}", perf.parts);
        Some(())
    }

    pub fn update_garage_movie(&mut self, dt: f32) {
        let Some(mut s) = self.garage_movie.take() else {
            return;
        };
        let mut pad = self.input.pad_buttons() | self.input.menu_keys(&self.keys);
        if s.naming() {
            pad |= s.type_name(&mut self.typed);
        } else {
            self.typed.clear();
        }
        let r3 = pad & 0x400 != 0;
        if r3 && !s.r3 && !s.blocking() {
            s.hidden = !s.hidden;
            s.wait_release = true;
        }
        s.r3 = r3;
        if s.hidden {
            self.garage_movie = Some(s);
            return;
        }
        let (id, enabled) = if let Some(c) = &mut s.detail {
            c.select(self, &mut s.player)
        } else if let Some(c) = &mut s.paint {
            c.select(self, &mut s.player)
        } else if let Some(v) = &mut s.visual {
            let before = v.wheel_preview();
            v.open_on_fitted(&mut s.player);
            v.sync_dimensions(self, &mut s.player);
            // FUN_003302D0: `CurrentTaillight`, the fitted taillights' name, when a menu of the shop is entered.
            if let Some(name) = v.taillights().filter(|_| s.player.get_global("choice1").int() > 0) {
                s.player.set_global("CurrentTaillight", Value::Str(name.into()));
            }
            v.preview(self, &s.player);
            let after = v.wheel_preview();
            if before != after && s.player.get_global("gotoinstallation").int() == 0 {
                let mut args = self.args.clone();
                args.wheel_preview = after;
                s.preview_loading = true;
                s.wait_release = true;
                self.begin_loading(args, false);
                self.garage_movie = Some(s);
                return;
            }
            v.selection(&s.player)
        } else {
            selection(&s.player, s.shop)
        };
        let shown = self.shown_car(&s).0;
        if let Some(hud) = &mut s.hud {
            // garage.pck looks up CurrentVehicle by name in VehicleNames, not by ordinal.
            hud.player.set_global("CurrentVehicle", Value::Str(shown));
        }
        // FUN_00335CA0: the Rider menu (0x78) asks for a rider.
        if let (Some(v), Some(h)) = (&s.visual, &mut s.hud) {
            let id = if v.in_riders(&s.player) { "CF_Use_Rider" } else { "CF_Install_Part" };
            h.player.set_global("txtConfirmation_part", Value::Str(self.game.strings.get(id).into()));
        }
        // FUN_0032FF68: the mechanic's movie picks the city shop's brand from `CityUnlocked`.
        if s.shop && s.visual.is_none() && s.paint.is_none() && s.detail.is_none() && s.player.get_global("choice1").int() > 0 {
            s.player.set_global("CityUnlocked", Value::Int(self.session_city.unwrap_or(self.game.city_id as i32)));
        }
        s.update_hud(&self.game.strings, pad, dt);
        let named = if s.shop { self.part_name(&s, &id) } else { id.clone() };
        s.trail(&self.game.strings, &named);
        let chassis = s.shop && s.visual.is_none() && s.paint.is_none() && s.detail.is_none();
        let described = if chassis { self.part_name(&s, &row(&s.player, true, false).0) } else { String::new() };
        let p = &mut s.player;
        // FUN_0032B5F8: the vinyls have no names (0x64CF74, a space).
        let vinyls = s.detail.is_some() && detail::group(p, "choice1") == 4 && p.get_global("choice3").int() > 0;
        let version = (!s.shop && p.get_global("choice1").int() == 1)
            .then(|| self.game.save.as_ref()?.garage.get(p.get_global("selected2").int() as usize - 1))
            .flatten();
        let label = if vinyls { " " } else { version.map_or_else(|| self.game.strings.get(&named), |g| &g.name) };
        p.set_global("Names", Value::Str(label.into()));
        if s.shop && id != "autoupgrade" {
            let text = if vinyls {
                detail::vinyl_text(p, &id).to_owned()
            } else if chassis {
                // FUN_0032B5F8 (0x64E42D, `%s_desc`): the level's row (`Level1_Brakes_desc`), also with a manufacturer
                // in the box over it (seen on PCSX2).
                format!("{described}_desc")
            } else {
                format!("{named}_desc")
            };
            p.set_global("Description", Value::Str(self.game.strings.get(&text).into()));
        }

        // A held confirmation belongs to the outgoing movie. A fresh Player has no key history.
        if s.wait_release {
            s.wait_release = pad & (0x40 | 0x10) != 0;
            pad &= !(0x40 | 0x10);
        }
        if !enabled && p.get_global("boxisonscreen").int() == 0 {
            pad &= !0x40;
        }
        let was_root = !s.shop && p.get_global("choice1").int() == 0;
        if !s.shop && p.get_global("choice1").int() == 3 {
            // Button 333 (0x6804) uses Flash key 52. The common pad map has no R2.
            p.set_key(52, p.get_global("oktobuy").int() == 1 && pad & 2 != 0);
        } else if s.paint.is_some() || s.detail.is_some() {
            // The wheel reads Flash 50/52 continuously for L2/R2.
            // PAD_KEYS supplies 50. R2 is local to these movies.
            p.set_key(52, p.get_global("noscroll").int() == 1 && pad & 2 != 0);
        } else if !s.shop {
            p.set_key(52, false);
        }
        p.set_pad(pad);
        if let Err(e) = p.update(dt) {
            log::warn!("garage movie {e:#}");
            return;
        }
        // FUN_00330E90 / FUN_00330F98: the mechanic's chassis previews on the shown car.
        let view = if chassis { s.suspension.view(p, &s.cfg, dt) } else { Default::default() };
        if let Some(pattern) = view.air {
            self.args.settings.airbag_pattern = pattern;
        }
        if let Some(car) = &mut self.game.car {
            car.preview_suspension(&view);
        }
        let scoop = if chassis { body::turbo_row(p) } else { None };
        if scoop != std::mem::replace(&mut s.scoop, scoop) {
            match scoop {
                Some(level) => self.preview_scoop(level),
                None => self.keep_scoop(),
            }
        }
        for name in p.sounds.drain(..).flatten() {
            if let Some(sound) = &mut self.sound {
                sound.play_menu("Hud_MC3_FE", &name);
            }
        }
        let brakes = if chassis { body::brake_row(p) } else { None };
        if brakes != std::mem::replace(&mut s.brake_level, brakes)
            && match brakes {
                Some(level) => self.preview_brakes(&mut s, level),
                None => self.keep_brakes(&mut s),
            }
        {
            self.garage_movie = Some(s);
            return;
        }
        let p = &mut s.player;
        if let Some(detail) = &s.detail {
            detail.sync_plate(p);
        }
        if was_root && p.get_global("choice1").int() != 0 {
            s.wait_release = true;
        }
        if !s.shop {
            self.vehicle_host(&mut s, dt);
        } else if chassis {
            s.panel.sync(&mut s.player, &self.game.strings, &s.cfg);
            self.auto_summary(&mut s);
            if s.player.get_global("autoupgrade").int() == 1 {
                self.auto_buy(&mut s);
            }
        }
        let busy = !s.shop && self.swapping();
        let camera = self.game.garage_cam.as_ref().is_some_and(|g| g.cam.moving());
        let p = &mut s.player;
        Screen::settle_sale(p, &mut s.sold);
        let flag = |name: &str| p.get_global(name).int() == 1;
        if busy {
            // +0x734: the movie's requests wait for the car swap.
            self.garage_movie = Some(s);
        } else if !s.shop && flag("testdrive") {
            p.set_global("testdrive", Value::Int(0));
            self.test_drive_shown(&s);
            if self.loading.is_none() {
                self.garage_movie = Some(s);
            }
        } else if !s.shop && flag("exittofe") {
            self.garage_save_point();
        } else if s.shop && flag("exitmenus") {
            self.garage_movie = self.garage_screen(false);
            if let Some(root) = &mut self.garage_movie {
                restore_shop(&mut root.player);
                if s.detail.is_some() {
                    root.player.set_global("selected2", Value::Int(4));
                } else if s.paint.is_some() {
                    root.player.set_global("selected2", Value::Int(2));
                } else if s.visual.is_some() {
                    root.player.set_global("selected2", Value::Int(1));
                }
            }
        } else if (flag("ColorPickerPurchased") && s.paint.is_some())
            || s.detail.as_ref().is_some_and(|c| c.buying_color(p))
        {
            let balance = if let Some(c) = &mut s.detail {
                c.purchase(self, p)
            } else {
                s.paint.as_mut().and_then(|c| c.purchase(self, p))
            };
            if let Some(balance) = balance {
                if let Some(h) = &mut s.hud {
                    h.player.set_global("Fortune", Value::Str(format!("${balance}.00")));
                    h.player.set_global("updateMoney", Value::Int(1));
                }
            } else {
                self.garage_movie = self.load_garage_screen(if s.detail.is_some() { 4 } else { 2 })
                    .or_else(|| self.garage_screen(false));
                return;
            }
            s.wait_release = true;
            self.garage_movie = Some(s);
        } else if !s.shop && camera && flag("gotoinstallation") {
            // +0x708 (0x3357A0): nor does a shop open while the camera moves.
            self.garage_movie = Some(s);
        } else if flag("gotoinstallation") {
            let wheel_install = s.visual.is_some() && body::in_wheels(p);
            if s.detail.is_some() || s.paint.is_some() || wheel_install {
                let balance = if wheel_install {
                    s.visual.as_mut().and_then(|c| c.wheel_install(self, p))
                } else if let Some(c) = &mut s.detail {
                    c.install(self, p)
                } else {
                    s.paint.as_mut().and_then(|c| c.install(self, p))
                };
                if let Some(balance) = balance {
                    if let Some(h) = &mut s.hud {
                        h.player
                            .set_global("Fortune", Value::Str(format!("${balance}.00")));
                        h.player.set_global("updateMoney", Value::Int(1));
                    }
                    s.preview_loading = true;
                    self.career_garage();
                } else if let Some(c) = &self.career {
                    // A rejected hand-back must never leave demo cash in the timeline.
                    p.set_global("Fortune", Value::Str(format!("${}.00", c.kb.money)));
                }
                s.wait_release = true;
                self.garage_movie = Some(s);
            } else if s.visual.is_some() {
                if self.buy_body(&mut s).is_some() {
                    self.garage_movie = Some(s);
                } else {
                    self.show_body(self.args.body);
                    self.garage_movie = self
                        .load_garage_screen(1)
                        .or_else(|| self.garage_screen(false));
                }
            } else if s.shop {
                if self.apply_garage_sale(&mut s, None).is_some() {
                    self.garage_movie = Some(s);
                } else {
                    log::warn!("garage sale rejected");
                    self.garage_movie = self.garage_screen(true);
                }
            } else if p.get_global("choice1").int() == 2
                && matches!(p.get_global("choice2").int(), 1 | 2 | 4)
            {
                self.garage_movie = self
                    .load_garage_screen(p.get_global("choice2").int())
                    .or_else(|| self.garage_screen(false));
            } else if p.get_global("choice1").int() == 2 && p.get_global("choice2").int() == 3 {
                self.garage_movie = self
                    .garage_screen(true)
                    .or_else(|| self.garage_screen(false));
            } else {
                self.garage_movie = self.garage_screen(false);
            }
        } else {
            self.garage_movie = Some(s);
        }
    }

    /// FUN_0032B5F8: the text id of a shop's row, with the names some vehicle classes use.
    fn part_name(&self, s: &Screen, id: &str) -> String {
        let p = &s.player;
        let n = |k: &str| p.get_global(k).int();
        let (class, bike) = self.shown_class(s);
        if s.visual.is_none() && s.paint.is_none() && s.detail.is_none() {
            return match id.split_once('_') {
                Some((_, "Turbo")) if class > 0 => format!("SuperCharger{}", n("selected3")),
                Some((_, "Computer")) if bike => format!("JetKit{}", n("selected3")),
                _ => stats::class_name(id, class, bike).to_owned(),
            };
        }
        // 0x32B700, 0x32B7C8: only in the list of parts.
        if n("choice1") > 0 && n("choice2") == 0 {
            if s.visual.is_some() && class == 4 && id.starts_with("Hoods") {
                return "MuscleHood".into();
            }
            if matches!(class, 1 | 4) && id.starts_with("Spoiler") {
                return "SUVSpoilerPart".into();
            }
        }
        id.to_owned()
    }
}

impl Screen {
    fn auto(&self, mut rec: CarRecord, mut money: i32) -> (AutoUpgrade, Upgrades, CarRecord, i32) {
        // Run the real purchase on copies so even ownership changes stay private until Yes.
        let mut cfg = self.cfg.clone();
        let result = if self.cap == 0 {
            AutoUpgrade::default()
        } else {
            Shop {
                cfg: &mut cfg,
                rec: &mut rec,
                money: &mut money,
                prices: &self.prices,
                perf_menu: true,
                airbag_pattern: None,
                dirty: false,
            }
            .auto_upgrade(self.cap, false)
        };
        (result, cfg, rec, money)
    }

    // The arc snapshots the outgoing label on Cross, before choice1/2 changes.
    fn trail(&mut self, strings: &super::strings::Strings, id: &str) {
        let p = &mut self.player;
        // fromtestdrive enters the submenu without first highlighting Showroom.
        // Rebuild the parent label from the committed top-level choice.
        if !self.shop {
            let row = p.get_global("choice1").int();
            if row > 0 {
                let parent = paint::entry(p, "TopLevelNames", row);
                p.set_global("NamesLevel1", Value::Str(strings.get(&parent).into()));
            }
        }
        // FUN_0032B5F8: namesLevel1..5 name the entered menus. The highlighted row goes one level on, ready to be entered.
        let depth = (1..=5).take_while(|i| p.get_global(&format!("choice{i}")).int() > 0).count();
        if depth < 5 {
            p.set_global(&format!("NamesLevel{}", depth + 1), Value::Str(strings.get(id).to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garage_overlay_and_return() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash");
        if !dir.join("garage.pck").on_disk() || !dir.join("toplevel.pck").on_disk() {
            return;
        }
        let mut root = load_flash(&dir.join("toplevel.pck")).unwrap();
        let mut hud = load_flash(&dir.join("garage.pck")).unwrap();
        for p in [&mut root, &mut hud] {
            p.step().unwrap();
            p.set_global("system", Value::Str("ps2".into()));
        }
        restore_shop(&mut root);
        let step = |p: &mut flash::Player, pad: u32| {
            for i in 0..50 {
                p.set_pad(if i == 0 { pad } else { 0 });
                p.update(0.033).unwrap();
            }
        };
        step(&mut root, 0);
        assert_eq!(selection(&root, false), ("Mechanichal_Shop".into(), true));
        step(&mut root, 64);
        assert_eq!(root.get_global("gotoinstallation").int(), 1);
        step(&mut hud, 0);
        for expected in [1, 0] {
            step(&mut hud, 256);
            assert_eq!(hud.get_global("showhelp").int(), expected);
        }
    }

    #[test]
    fn turbo_confirmation() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/flash/ms_vp_350z_04.pck");
        if !path.on_disk() {
            return;
        }
        let mut p = load_flash(&path).unwrap();
        p.step().unwrap();
        p.set_global("system", Value::Str("ps2".into()));
        p.set_global("Fortune", Value::Str("$22000.00".into()));
        let prices = Prices::from_player(&p);
        // Power, turbo, first upgrade, brand, confirm Yes.
        for (k, pad) in [0, 64, 64, 8192, 64, 64, 4096, 64].into_iter().enumerate() {
            for i in 0..if pad == 0 { 50 } else { 20 } {
                p.set_pad(if i == 0 { pad } else { 0 });
                p.update(0.033).unwrap();
            }
            if k == 4 {
                // The manufacturer is named, the level under it described.
                assert_eq!(row(&p, true, false).0, "Level1_Turbo");
                assert_ne!(selection(&p, true).0, "Level1_Turbo");
            }
        }
        assert_eq!(p.get_global("gotoinstallation").int(), 1);
        let mut s = Screen {
            hud: None,
            hidden: false,
            r3: false,
            preview: None,
            pending_preview: None,
            preview_time: 0.,
            brake_level: None,
            brakes: None,
            preview_loading: false,
            swatches: Default::default(),
            host: Default::default(),
            panel: Default::default(),
            camera_choice: Default::default(),
            suspension: Default::default(),
            scoop: None,
            sold: false,
            player: p,
            textures: Default::default(),
            visual: None,
            paint: None,
            detail: None,
            shop: true,
            wait_release: true,
            hud_preview: None,
            prices,
            cfg: Default::default(),
            cap: 0,
        };
        assert_eq!(s.change(), Some((0, 3, 1)));
        assert!(s.transaction(CarRecord::default(), 22000).is_none());
        assert_eq!(s.auto(CarRecord::default(), 22000).0.count, 0);
        s.cap = 1;
        assert_eq!(s.auto(CarRecord::default(), 0).0.count, 0);
        let (q, parts, record, balance) = s.auto(CarRecord::default(), 22000);
        assert!(q.count > 1 && q.cost > 0);
        assert_eq!(balance + q.cost, 22000);
        assert_eq!(record.spent, q.cost);
        assert_eq!(parts.level(0, 6), 1);
        assert_eq!(s.cfg.level(0, 6), 0);
        assert_eq!(s.auto(CarRecord::default(), 22000).0, q);
        assert!(s.transaction(CarRecord::default(), 21999).is_none());
        let (cfg, rec, balance) = s.transaction(CarRecord::default(), 22000).unwrap();
        assert_eq!((balance, rec.spent, cfg.level(0, 3)), (21100, 900, 1));
        assert!(rec.owns(0, 3, 1));
        assert!(s.transaction(rec.clone(), 22000).is_none());
        s.installed(cfg, &rec, balance);
        for _ in 0..30 {
            s.player.set_pad(0);
            s.player.update(0.033).unwrap();
            Screen::settle_sale(&mut s.player, &mut s.sold);
            assert!(!s.blocking());
        }
        assert_eq!(s.player.get_global("hidehelp").int(), 0);
        assert_eq!(s.player.get_global("gotoinstallation").int(), 0);
        assert_eq!(selection(&s.player, true).0, "Turbo");
        assert_eq!(s.change(), None);
    }
}

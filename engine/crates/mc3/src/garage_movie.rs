//! MenuGarage (FUN_00335140). Let the original timelines own selection and confirmation.
use super::{
    App, audio_root, career, current_slot_mut,
    flash::{self, Value},
    garage::*,
    load_flash, sound,
};

pub struct Screen {
    pub player: flash::Player,
    pub textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
    shop: bool,
    wait_release: bool,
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
    let n = |k| p.get_global(k).int();
    let entry = |array: &str, index: i32| match p.get_global(array) {
        Value::Object(o) if index > 0 => p.get(o, &(index - 1).to_string()).text(),
        _ => String::new(),
    };
    let choice = n("choice1");
    let first = n("selected1");
    let second = n("selected2");
    if !shop {
        return if choice == 2 {
            (entry("ShopNames", second), second == 3)
        } else {
            (
                entry("TopLevelNames", first),
                first == 2 || n("boxisonscreen") == 1,
            )
        };
    }
    if choice == 0 {
        return (entry("UpgradeTypesNames", first), first != 6);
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
    if n("boxisonscreen") == 1 && brand_index > 0 {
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
        let (cat, item, level) = self.change()?;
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
        let dir = std::path::Path::new(self.game.tune_dir.as_deref()?)
            .parent()?
            .join("flash");
        let vp = sound::vp_name(self.args.car.as_deref()?);
        let file = if shop {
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
        // SLES 0x650E00 onwards, MenuGarage text bindings.
        for (key, id) in [
            ("txtYes", "Yes"),
            ("txtNo", "No"),
            ("txtOK", "IO_OK"),
            ("txtConfirmation_part", "CF_Install_Part"),
            ("txtConfirmation_exitToplevel", "CF_ExitTopLevel"),
            ("txtLegendInstalled", "PR_WhiteBox"),
            ("txtLegendUpgrade", "PR_RedBox"),
            ("txtPrompt_toggleCamera", "PR_ToggleCamera"),
            ("txtPrompt_Zoom", "PR_Zoom"),
            ("txtPrompt_L3", "PR_HideMenus"),
        ] {
            if let Some(t) = self.game.strings.lookup(id) {
                p.set_global(key, Value::Str(t.into()));
            }
        }
        let mut cfg = Upgrades::default();
        let mut cap = 0;
        let prices = Prices::from_player(&p);
        if shop {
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
                        let v = if l == current as i32 {
                            4
                        } else if l == 0 || rec.owns(cat, item, l as u8) {
                            3
                        } else if l <= cap as i32 {
                            2
                        } else {
                            0
                        };
                        p.set_global_elem(&status(name), l as usize, Value::Int(v));
                    }
                }
            }
        } else {
            for i in 0..4 {
                p.set_global_elem("TopLevelStatus", i, Value::Int((i == 1) as i32));
                p.set_global_elem("ShopStatus", i, Value::Int((i == 2) as i32));
            }
        }
        log::info!("garage movie {file}, cap {cap}, money {money}");
        Some(Screen {
            player: p,
            textures: Default::default(),
            shop,
            wait_release: true,
            prices,
            cfg,
            cap,
        })
    }

    fn apply_garage_sale(&mut self, s: &Screen) -> Option<()> {
        if !self.career_session {
            return None;
        }
        let c = self.career.as_mut()?;
        let save = self.game.save.as_mut()?;
        let vp = sound::vp_name(self.args.car.as_deref()?);
        let (cfg, rec, balance) = s.transaction(save.car_record(&vp), c.kb.money)?;
        let path = audio_root(&self.args)
            .join("vehicles")
            .join(format!("{vp}.physics.json"));
        let json: serde_json::Value =
            serde_json::from_slice(&mc3_assets::overlay::read(path).ok()?).ok()?;
        let mods = serde_json::from_value(json["Mods"].clone()).ok()?;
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
        log::info!("garage installed {vp} {:?}, money {balance}", perf.parts);
        Some(())
    }

    pub fn update_garage_movie(&mut self, dt: f32) {
        let Some(mut s) = self.garage_movie.take() else {
            return;
        };
        let p = &mut s.player;
        let (id, enabled) = selection(p, s.shop);
        p.set_global("Names", Value::Str(self.game.strings.get(&id).into()));
        let mut pad = self.input.pad_buttons() | self.input.menu_keys(&self.keys);
        // GU-167: keep unconnected movie actions from opening their sample profiles or charging cash.
        if !enabled && p.get_global("boxisonscreen").int() == 0 {
            pad &= !0x40;
        }
        // A held confirmation belongs to the outgoing movie. A fresh Player has no key history.
        if s.wait_release {
            s.wait_release = pad & (0x40 | 0x10) != 0;
            pad &= !(0x40 | 0x10);
        }
        p.set_pad(pad);
        if let Err(e) = p.update(dt) {
            log::warn!("garage movie {e:#}");
            return;
        }
        for name in p.sounds.drain(..).flatten() {
            if let Some(sound) = &mut self.sound {
                sound.play_menu("Hud_MC3_FE", &name);
            }
        }
        let flag = |name: &str| p.get_global(name).int() == 1;
        if !s.shop && flag("exittofe") {
            self.garage_save_point();
        } else if s.shop && flag("exitmenus") {
            self.garage_movie = self.garage_screen(false);
        } else if flag("gotoinstallation") {
            if s.shop {
                if self.apply_garage_sale(&s).is_none() {
                    log::warn!("garage sale rejected");
                }
                self.garage_movie = self.garage_screen(true);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turbo_confirmation() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/flash/ms_vp_350z_04.pck");
        if !path.exists() {
            return;
        }
        let mut p = load_flash(&path).unwrap();
        p.step().unwrap();
        p.set_global("system", Value::Str("ps2".into()));
        p.set_global("Fortune", Value::Str("$22000.00".into()));
        let prices = Prices::from_player(&p);
        // Power, turbo, first upgrade, brand, confirm Yes.
        for pad in [0, 64, 64, 8192, 64, 64, 4096, 64] {
            for i in 0..if pad == 0 { 50 } else { 20 } {
                p.set_pad(if i == 0 { pad } else { 0 });
                p.update(0.033).unwrap();
            }
        }
        assert_eq!(p.get_global("gotoinstallation").int(), 1);
        let mut s = Screen {
            player: p,
            textures: Default::default(),
            shop: true,
            wait_release: true,
            prices,
            cfg: Default::default(),
            cap: 0,
        };
        assert_eq!(s.change(), Some((0, 3, 1)));
        assert!(s.transaction(CarRecord::default(), 22000).is_none());
        s.cap = 1;
        assert!(s.transaction(CarRecord::default(), 21999).is_none());
        let (cfg, rec, balance) = s.transaction(CarRecord::default(), 22000).unwrap();
        assert_eq!((balance, rec.spent, cfg.level(0, 3)), (21100, 900, 1));
        assert!(rec.owns(0, 3, 1));
        assert!(s.transaction(rec, 22000).is_none());
        s.cfg = cfg;
        assert_eq!(s.change(), None);
    }
}

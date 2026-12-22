//! The garage's Select help (`txtHelp`): each shop picks its text from the names of the entered menus and the
//! highlighted row (garage +0x1C8 + 40 · level) and the highlighted row's status (docs/formats/customisation.md
//! "Select help").
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::{paint::entry, views::rows, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shop {
    /// FUN_003308B8.
    Top,
    /// FUN_0032FF68.
    Performance,
    /// FUN_003302D0.
    Body,
    /// FUN_003304F0.
    Paint,
    /// FUN_00330730.
    Detail,
}

/// The list an entered menu opens.
fn list(menu: &str) -> Option<&'static str> {
    Some(match menu {
        "Pearlescent" => "ColorPrlNames",
        "ColorShift" => "ColorCSNames",
        "Vinyl_Color" => "ColorVynilsNames",
        "Front Window" | "Rear Window" => "DecalCategoryNames",
        "custom_decal" => "DecalCustomChoiceNames",
        _ => return rows(menu),
    })
}

/// The entered menus' names, then the highlighted row's (empty past a list this module does not need), and that row's
/// status.
fn path(p: &flash::Player, top: &'static str) -> (Vec<String>, String) {
    let n = |k: &str, i: usize| p.get_global(&format!("{k}{i}")).int();
    let (mut names, mut key) = (Vec::new(), Some(top));
    for level in 1..=5 {
        let entered = n("choice", level);
        let row = if entered > 0 { entered } else { n("selected", level) };
        let name = key.filter(|_| row > 0).map(|k| entry(p, k, row)).unwrap_or_default();
        if entered <= 0 {
            let status = key.filter(|_| row > 0).map(|k| entry(p, &k.replace("Names", "Status"), row)).unwrap_or_default();
            names.push(name);
            return (names, status);
        }
        key = list(&name);
        names.push(name);
    }
    (names, String::new())
}

/// The string table's name for the help shown at the movie's place in `shop`.
pub(super) fn key(p: &flash::Player, shop: Shop) -> &'static str {
    if shop == Shop::Top {
        let choice = p.get_global("choice1").int();
        let row = if choice > 0 { choice } else { p.get_global("selected1").int() };
        return match (entry(p, "TopLevelNames", row).as_str(), choice > 0, p.get_global("selected2").int()) {
            ("Showroom", ..) => "Help_Showroom",
            ("Garage", ..) => "Help_VehicleSelect",
            ("Shops", false, _) => "Help_Shops",
            ("Shops", true, 1) => "Help_Body",
            ("Shops", true, 2) => "Help_Paint",
            ("Shops", true, 3) => "Help_Mechanical",
            ("Shops", ..) => "Help_Detail",
            _ => "Help_Exit",
        };
    }
    let (names, status) = path(p, "UpgradeTypesNames");
    let name = |i: usize| names.get(i).map_or("", String::as_str);
    // FUN_003374B0: the highlighted row is greyed.
    let greyed = status == "6";
    match shop {
        Shop::Top | Shop::Performance => match name(1) {
            "Turbo" => "Help_Turbo",
            "Intake" => "Help_Intake",
            "Headers" => "Help_Headers",
            "Exhaust_Level" => "Help_ExhaustLevel",
            "Computer" => "Help_Computer",
            "Engine_Upgrade" => "Help_EngineUpgrade",
            "Nitrous_Level" => "Help_NitrousLevel",
            "Clutch" => "Help_Clutch",
            "Gear_Kits" => "Help_GearKits",
            "Suspension_Level" => "Help_SuspensionLevel",
            "Sway_Bars" => "Help_SwayBars",
            "Hydraulics" => "Help_Hydraulics",
            "Airbags" => "Help_Airbags",
            _ => match name(0) {
                "autoupgrade" => "Help_AutoUpgrade",
                "Chassis" => "Help_Chasis",
                "Brake" => "Help_PerformanceBrakes",
                "Tires_Type" => "Help_PerformanceTires",
                "Transmission" => "Help_Transmission",
                _ => "Help_Mechanical",
            },
        },
        Shop::Body => match (name(0), name(1), name(2)) {
            ("Wheels", "Front-Rear Dimensions" | "Rear Dimensions", "Rim Size") => "WRN_RIMSIZE",
            ("Wheels", "Front-Rear Dimensions" | "Rear Dimensions", "Tire Profile") => "WRN_TIREPROFILE",
            ("Wheels", "Front-Rear Dimensions" | "Rear Dimensions", "Ride Height") => "WRN_RIDEHEIGHT",
            ("Wheels", ..) => "Help_Body",
            (_, "Tail Lights", _) if names.len() == 3 => "Help_NoMaterialOnDefault",
            _ => "Help_Body",
        },
        Shop::Paint => match (name(0), name(1), name(2)) {
            ("Paint", "Pearlescent", "custom") => "Help_PearlescentColorPicker",
            ("Paint", "Pearlescent", _) => "Help_Pearlescent",
            ("Paint", "ColorShift", "custom") => "Help_ColorShiftColorPicker",
            ("Paint", "ColorShift", _) => "Help_ColorShift",
            ("Rims Color", "Rim color", _) => "Help_RimColor",
            ("Rims Color", "Insert Color", _) => "Help_RimInsertColor",
            ("Neon", ..) if greyed => "Help_NeonFlashUnavailable",
            _ => "Help_Paint",
        },
        Shop::Detail => match (name(0), name(1), name(2)) {
            (_, "Vinyl_Color", _) if greyed => "Help_VinylColorUnavailable",
            (_, "Vinyl_Color", "custom") => "Help_VinylColorPicker",
            (_, "Vinyl_Color", _) => "Help_VinylColor",
            ("Decals", ..) if greyed && name(3) == "custom_decal" => "Help_DecalFontUnavailable",
            ("Decals", ..) if greyed => "Help_DecalColorUnavailable",
            _ => "Help_Detail",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: &mut flash::Player, choice: &[i32], row: i32) {
        for i in 1..=5 {
            let c = choice.get(i - 1).copied().unwrap_or(0);
            p.set_global(&format!("choice{i}"), Value::Int(c));
            p.set_global(&format!("selected{i}"), Value::Int(if i == choice.len() + 1 { row } else { c.max(1) }));
        }
    }

    fn row(p: &flash::Player, key: &str, name: &str) -> i32 {
        (1..30).find(|&r| entry(p, key, r) == name).unwrap_or_else(|| panic!("{key}: {name}"))
    }

    /// The overlay movie takes a song's title (`Screen::show_song`) and answers by clearing `musicChanged`.
    #[test]
    fn the_overlay_takes_a_song_title() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/garage.pck");
        if !file.on_disk() {
            return;
        }
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        p.set_global("musicTrack", Value::Str("Artist".into()));
        p.set_global("musicChanged", Value::Int(1));
        for _ in 0..30 {
            p.step().unwrap();
        }
        assert_eq!(p.get_global("musicChanged").int(), 0);
    }

    /// The names and texts read live in the garage (customisation.md "Select help"); the rest from the five functions.
    #[test]
    fn every_place_has_its_text() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let movie = |name: &str| {
            let file = root.join("flash").join(name);
            file.on_disk().then(|| {
                let mut p = load_flash(&file).unwrap();
                p.step().unwrap();
                p
            })
        };
        let Some(mut p) = movie("toplevel.pck") else { return };
        for (choice, row, want) in [
            (&[][..], 1, "Help_VehicleSelect"),
            (&[1], 1, "Help_VehicleSelect"),
            (&[], 2, "Help_Shops"),
            (&[2], 1, "Help_Body"),
            (&[2], 2, "Help_Paint"),
            (&[2], 3, "Help_Mechanical"),
            (&[2], 4, "Help_Detail"),
            (&[], 3, "Help_Showroom"),
            (&[3], 7, "Help_Showroom"),
            (&[], 4, "Help_Exit"),
        ] {
            at(&mut p, choice, row);
            assert_eq!(key(&p, Shop::Top), want, "{choice:?} {row}");
        }
        let shops: [(&str, Shop, &[(&[(&str, &str)], &str)]); 4] = [
            ("ms_vp_350z_04.pck", Shop::Performance, &[
                (&[("UpgradeTypesNames", "Power_Engine")], "Help_Mechanical"),
                (&[("UpgradeTypesNames", "Power_Engine"), ("PowerUpgradeNames", "Turbo")], "Help_Turbo"),
                (&[("UpgradeTypesNames", "Chassis")], "Help_Chasis"),
                (&[("UpgradeTypesNames", "autoupgrade")], "Help_AutoUpgrade"),
            ]),
            ("vs_vp_350z_04.pck", Shop::Body, &[
                (&[("UpgradeTypesNames", "Body Upgrades"), ("BodyUpgradeNames", "Front Bumper")], "Help_Body"),
                (&[("UpgradeTypesNames", "Wheels"), ("WheelUpgradesNames", "Rear Dimensions"), ("WheelDimensionNames", "Rim Size")], "WRN_RIMSIZE"),
                (&[("UpgradeTypesNames", "Wheels"), ("WheelUpgradesNames", "Rims")], "Help_Body"),
            ]),
            ("ps_vp_350z_04.pck", Shop::Paint, &[
                (&[("UpgradeTypesNames", "Paint"), ("PaintTypeNames", "Metallic")], "Help_Paint"),
                (&[("UpgradeTypesNames", "Paint"), ("PaintTypeNames", "Pearlescent"), ("ColorPrlNames", "custom")], "Help_PearlescentColorPicker"),
                (&[("UpgradeTypesNames", "Rims Color"), ("ColorRimsTypeNames", "Rim color")], "Help_RimColor"),
            ]),
            ("ds_vp_350z_04.pck", Shop::Detail, &[
                (&[("UpgradeTypesNames", "Vinyls"), ("VinylChoiceNames", "Vinyl_Style")], "Help_Detail"),
                (&[("UpgradeTypesNames", "Vinyls"), ("VinylChoiceNames", "Vinyl_Color"), ("ColorVynilsNames", "custom")], "Help_VinylColorPicker"),
            ]),
        ];
        for (file, shop, places) in shops {
            let Some(mut p) = movie(file) else { continue };
            for (names, want) in places {
                let rows: Vec<i32> = names.iter().map(|(k, n)| row(&p, k, n)).collect();
                at(&mut p, &rows[..rows.len() - 1], rows[rows.len() - 1]);
                assert_eq!(key(&p, shop), *want, "{names:?}");
            }
            for (names, want) in [
                (&[("UpgradeTypesNames", "Neon"), ("ColorNeonTypeNames", "Flashing")][..], "Help_NeonFlashUnavailable"),
                (&[("UpgradeTypesNames", "Vinyls"), ("VinylChoiceNames", "Vinyl_Color")], "Help_VinylColorUnavailable"),
                (&[("UpgradeTypesNames", "Decals"), ("DecalChoiceNames", "Decals_Chrome_color")], "Help_DecalColorUnavailable"),
                (&[("UpgradeTypesNames", "Decals"), ("DecalChoiceNames", "Decals_Windows"), ("DecalPositionsWindowNames", "Rear Window"),
                    ("DecalCategoryNames", "custom_decal"), ("DecalCustomChoiceNames", "CustomDecalsFonts")], "Help_DecalFontUnavailable"),
            ] {
                let theirs = if names[0].1 == "Neon" { Shop::Paint } else { Shop::Detail };
                if shop != theirs { continue }
                let rows: Vec<i32> = names.iter().map(|(k, n)| row(&p, k, n)).collect();
                let last = rows.len() - 1;
                p.set_global_elem(&names[last].0.replace("Names", "Status"), rows[last] as usize - 1, Value::Int(6));
                at(&mut p, &rows[..last], rows[last]);
                assert_eq!(key(&p, shop), want, "{names:?}");
            }
        }
    }
}

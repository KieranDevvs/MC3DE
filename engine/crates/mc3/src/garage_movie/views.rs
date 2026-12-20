//! FUN_0032D4B8 (jump table 0x64F8E0): the garage view of each menu, by the menu's name.
use super::{OVERVIEW, Screen, flash, paint::entry};
use crate::GarageLive;

/// The movies' `choice1`..`choice5` (a row of 0 is not chosen).
type Stack = [i32; 5];

#[derive(Default)]
pub(super) struct Choice {
    stack: Option<Stack>,
    /// `selected3` (+0x494), which re-evaluates the Exhaust menu's view.
    selected3: i32,
    l3: bool,
}

/// The views of the exhaust menus: the rear outlets, or the side pipes when the shown one is (FUN_0032D478).
const EXHAUST: usize = 15;
const SIDE_EXHAUST: usize = 19;

/// FUN_0032D4B8's switch over the menu ids, whose names FUN_00324010 lists. None keeps the current view.
fn view(menu: &str, side_exhaust: bool, current: usize) -> Option<usize> {
    Some(match menu {
        "Upgrade Type" | "Vinyls" | "Paint" | "Windows tinting" | "Chop Top" | "Airbags" | "Hydraulics" | "Gloss" | "Metallic"
        | "ColorShift" | "Pearlescent" | "Matte" | "Trim" | "Hud" | "OneShotKit" => OVERVIEW,
        "Licence Plate" | "States" | "Letters" => 11,
        "Front Bumper" | "BrushGuard" | "FrontGrill" => 0,
        "Rear Bumpers" => 2,
        "Side Parts" | "MudFlaps" => 1,
        "Spoiler" | "Rider" => 3,
        "Hoods" | "AirScoops" | "Hood_Material" | "Hood_Style" => 4,
        "Tail Lights" | "Taillight_Material" | "Taillight_Style" => 18,
        "Exhaust" | "Exhaust Color" | "Nitrous Color" | "Exhaust_material" => {
            if side_exhaust { SIDE_EXHAUST } else { EXHAUST }
        }
        "Wheelie Bar" => 16,
        "Front Window" => 6,
        "Rear Window" | "Louvers" => 7,
        "Sides slot 1" | "Sides slot 2" | "Sides slot 3" | "Sides slot 4" => 8,
        "Sides slot 5" | "Sides slot 6" | "Sides slot 7" => 17,
        "Sides slot 8" | "Sides slot 9" | "Sides slot 10" => 12,
        "Rims" | "Tires" | "Front Dimensions" | "Rim color" | "Calipers Color" | "Insert Color" | "Tires_Type" | "Brake" => 13,
        "Front-Rear Dimensions" => 14,
        "Rear Dimensions" | "Ride Height Rear" => 5,
        "Rims Color" if current == OVERVIEW => 13,
        "Badges_Sides" => 20,
        "Badges_Rear" => 21,
        _ => return None,
    })
}

/// The array naming a menu's rows, for the menus whose rows are menus themselves.
fn rows(menu: &str) -> Option<&'static str> {
    Some(match menu {
        "Body Upgrades" => "BodyUpgradeNames",
        "Wheels" => "WheelUpgradesNames",
        "Rider" => "RiderNames",
        "Paint" => "PaintTypeNames",
        "Rims Color" => "ColorRimsTypeNames",
        "Neon" => "ColorNeonTypeNames",
        "Licence Plate" => "LicencePlateUpgradeNames",
        "Decals" => "DecalChoiceNames",
        "Badges" => "BadgesPositionsNames",
        "Vinyls" => "VinylChoiceNames",
        "Power_Engine" => "PowerUpgradeNames",
        "Transmission" => "TransmissionUpgradeNames",
        "Chassis" => "ChassisUpgradeNames",
        "Hoods" => "BodyUpgradeHoodNames",
        "Tail Lights" => "BodyUpgradeTaillightsNames",
        "Front-Rear Dimensions" | "Front Dimensions" | "Rear Dimensions" => "WheelDimensionNames",
        "Decals_Windows" => "DecalPositionsWindowNames",
        "Decals_Body" => "DecalPositionsBodyNames",
        _ => return None,
    })
}

/// The entered menu on top of the garage's stack (+0x1B0): the row chosen at the deepest level.
fn menu(p: &flash::Player, stack: Stack) -> String {
    let mut name = String::new();
    let mut names = Some("UpgradeTypesNames");
    for row in stack.into_iter().take_while(|&row| row > 0) {
        name = names.map(|k| entry(p, k, row)).unwrap_or_default();
        names = rows(&name);
    }
    name
}

/// FUN_0032D478: the shown car's exhaust (FUN_004AF280, part 10) is a side pipe, i.e. `UseSideExhaust` is set and the
/// selected side exhaust's node is named `mext..`.
pub(crate) fn side_exhaust(car: &crate::vehicle::Car, scene: &mc3_assets::Scene) -> bool {
    let Some(c) = car.bones.as_ref().map(|b| b.config).filter(|c| c.use_side) else { return false };
    scene.instances.iter().any(|i| {
        i.parts.iter().any(|(k, n)| k == "ExhaustSide" && i32::from(*n) == c.side) && is_side_pipe(&i.name)
    })
}

fn is_side_pipe(node: &str) -> bool {
    node.rsplit('/').next().unwrap_or(node).split('_').any(|w| w.starts_with("mext"))
}

impl Screen {
    fn menu_view(&self, stack: Stack, side_exhaust: bool, current: usize) -> Option<usize> {
        // Both camera matrices in the supplied showroom state match the
        // Scion RearBumperCamera and LookRearBumper, relative to CarSpotsd.
        if !self.shop && stack[0] == 3 {
            return Some(2);
        }
        if !self.shop || stack[0] == 0 {
            return Some(OVERVIEW);
        }
        view(&menu(&self.player, stack), side_exhaust, current)
    }

    pub(crate) fn camera_view(&mut self, g: &mut GarageLive, buttons: &mut u32, clock: f32, side_exhaust: bool) {
        // 0x331874: choice changes (B7/B8), never row highlights (B9) outside the Exhaust menu (0x32D520).
        let n = |k: &str| self.player.get_global(k).int();
        let stack: Stack = ["choice1", "choice2", "choice3", "choice4", "choice5"].map(n);
        let selected3 = n("selected3");
        let reloaded = self.camera_choice.stack.is_none();
        let moved = std::mem::replace(&mut self.camera_choice.selected3, selected3) != selected3;
        let changed = self
            .camera_choice
            .stack
            .map_or(self.shop || stack[0] == 3, |previous| previous != stack)
            || (moved && self.shop && menu(&self.player, stack) == "Exhaust");
        self.camera_choice.stack = Some(stack);
        if g.cam.tour {
            // Let control consume the input that ends the tour, then re-evaluate
            // the current shop on the first frame outside it.
            self.camera_choice.stack = None;
            self.camera_choice.l3 = *buttons & 0x200 != 0;
            return;
        }
        let down = *buttons & 0x200 != 0;
        let pressed = down && !self.camera_choice.l3;
        self.camera_choice.l3 = down;
        // GarageCamera::control owns the reverse move to overview. Consume
        // L3 here when returning to the part so it cannot immediately undo it.
        let restore = pressed && g.cam.view == OVERVIEW;
        if down && (!pressed || restore) {
            *buttons &= !0x200;
        }
        if changed || restore {
            let mut view = self.menu_view(stack, side_exhaust, g.cam.view);
            if reloaded {
                // A purchase reloads the car and the camera; go back to the view the parent menus had chosen.
                let mut parent = stack;
                while let Some(last) = parent.iter().rposition(|row| *row > 0).filter(|_| view.is_none()) {
                    parent[last] = 0;
                    view = self.menu_view(parent, side_exhaust, g.cam.view);
                }
            }
            if let Some(view) = view {
                g.cam
                    .move_to(&g.shared, &g.views, g.city, view, 0.6, clock, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_names_route_to_views() {
        for (id, to) in [
            ("Front Bumper", 0), ("Rear Bumpers", 2), ("Side Parts", 1), ("Spoiler", 3), ("Hood_Style", 4), ("Tail Lights", 18),
            ("Exhaust", EXHAUST), ("Rims", 13), ("Front-Rear Dimensions", 14), ("Rear Dimensions", 5), ("Sides slot 4", 8),
            ("Sides slot 5", 17), ("Sides slot 8", 12), ("Hydraulics", OVERVIEW),
        ] {
            assert_eq!(view(id, false, 3), Some(to), "{id}");
        }
        assert_eq!(view("Nitrous Color", true, 3), Some(SIDE_EXHAUST));
        assert_eq!((view("Rims Color", false, OVERVIEW), view("Rims Color", false, 13)), (Some(13), None));
        // Menus the original's table leaves out keep the view.
        for id in ["", "Wheels", "Neon", "Chassis", "Rim Size", "Decals", "Vinyl_Color"] {
            assert_eq!(view(id, false, 3), None, "{id}");
        }
        assert!(is_side_pipe("resources/vehicle/a/vroot_side_ext_mext1_x.mesh.pck"));
        assert!(!is_side_pipe("resources/vehicle/a/vroot_rear_ext_mrext5_x.mesh.pck"));
    }

    /// The menu under a stack, walked through the shops' own arrays.
    #[test]
    fn stacks_name_their_menu() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash");
        for (file, stack, name) in [
            ("vs_vp_350z_04.pck", [1, 2, 0, 0, 0], "Rear Bumpers"),
            ("vs_vp_350z_04.pck", [2, 4, 1, 0, 0], "Rim Size"),
            ("ds_vp_350z_04.pck", [2, 2, 8, 0, 0], "Sides slot 8"),
            ("ds_vp_350z_04.pck", [2, 1, 2, 1, 0], ""),
            ("ps_vp_350z_04.pck", [3, 2, 0, 0, 0], "Insert Color"),
            ("ms_vp_350z_04.pck", [3, 3, 0, 0, 0], "Airbags"),
        ] {
            let path = dir.join(file);
            if !path.exists() {
                return;
            }
            let mut p = crate::load_flash(&path).unwrap();
            p.step().unwrap();
            assert_eq!(menu(&p, stack), name, "{file} {stack:?}");
        }
    }
}

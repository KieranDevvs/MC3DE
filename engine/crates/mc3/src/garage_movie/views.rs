//! FUN_0032D4B8 (jump table 0x64F8E0) for the menus the garage movie can enter.
use super::{OVERVIEW, Screen, Value};
use crate::GarageLive;

#[derive(Default)]
pub(super) struct Choice {
    stack: Option<[i32; 2]>,
    window: i32,
    l3: bool,
}

fn body_view(id: &str) -> Option<usize> {
    Some(match id {
        "Front Bumper" | "Front Bumpers" => 0,
        "Rear Bumper" | "Rear Bumpers" => 2,
        "Side Parts" => 1,
        "Spoiler" | "Spoilers" => 3,
        "Hoods" | "Hood" => 4,
        "Tail Lights" => 18,
        "Wheelie Bar" => 16,
        "Chop Top" => OVERVIEW,
        _ => return None,
    })
}

impl Screen {
    fn menu_view(&self, [group, item]: [i32; 2]) -> Option<usize> {
        // Both camera matrices in the supplied showroom state match the
        // Scion RearBumperCamera and LookRearBumper, relative to CarSpotsd.
        if !self.shop && group == 3 {
            return Some(2);
        }
        if !self.shop || group == 0 {
            return Some(OVERVIEW);
        }
        if self.visual.is_some() {
            if group == 2 { return Some(14); }
            if item <= 0 {
                return Some(OVERVIEW);
            }
            let p = &self.player;
            let Value::Object(names) = p.get_global("BodyUpgradeNames") else {
                return None;
            };
            return body_view(&p.get(names, &(item - 1).to_string()).text());
        }
        if self.detail.is_some() {
            return Some(match group {
                1 => 11,
                2 if item == 1 => match self.player.get_global("choice3").int() {
                    1 => 6, 2 => 7, _ => OVERVIEW,
                },
                2 if item == 2 => 8,
                3 if item == 1 => 20,
                3 if item == 2 => 21,
                4 => 9,
                _ => OVERVIEW,
            });
        }
        if self.paint.is_some() {
            return Some(if matches!(group, 3 | 4) { 13 } else { OVERVIEW });
        }
        // Performance Shop Tires_Type and Brake (0x48 and 0x49).
        matches!(group, 4 | 5).then_some(13)
    }

    pub(crate) fn camera_view(&mut self, g: &mut GarageLive, buttons: &mut u32, clock: f32) {
        // 0x331874: choice changes (B7/B8), never row highlights (B9).
        let stack = ["choice1", "choice2"].map(|k| self.player.get_global(k).int());
        let changed = self
            .camera_choice
            .stack
            .map_or(self.shop || stack[0] == 3, |previous| previous != stack);
        let window = if self.detail.is_some() && stack == [2, 1] { self.player.get_global("choice3").int() } else { 0 };
        let changed = changed || self.camera_choice.window != window;
        self.camera_choice.window = window;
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
            if let Some(view) = self.menu_view(stack) {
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
    fn movie_labels_route_to_camera_table_indices() {
        for (id, view) in [
            ("Front Bumper", 0),
            ("Rear Bumpers", 2),
            ("Side Parts", 1),
            ("Spoiler", 3),
            ("Hoods", 4),
            ("Tail Lights", 18),
        ] {
            assert_eq!(body_view(id), Some(view));
        }
        assert_eq!(body_view(""), None);
    }
}

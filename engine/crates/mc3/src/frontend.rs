//! The front-end screens (U-03, docs/formats/frontend.md "Main menu"): MenuModeSelect (front-end screen 0x14,
//! constructor FUN_00353B90 on MenuSimple, vtable 0x629B88) lists its items in `PauseMenuList` (the list class the
//! pause menu uses, `pause::PauseMenu`) laid out by `tune/ui/<lang>/menumodeselect.ui`, over the background movie
//! `bg_main.swf` with `MenuOptionScreen` = 3.

use crate::pause::{Action, Item};

/// MenuModeSelect's activation (FUN_00353C50) sets the front-end movie's `MenuOptionScreen` to 3 (and its update
/// FUN_00353DE0 puts it back to 3 whenever it differs).
pub const MAIN_MENU_OPTION_SCREEN: i32 = 3;

/// What FUN_00353FC0 tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct MainMenuContext {
    /// (DAT_006144F0 +0x293E0 or the PAL byte DAT_0061C4A4) and DAT_00614430 +4: the network entry.
    pub network: bool,
    /// The garage's car count DAT_006E08FC.
    pub garage_cars: usize,
}

/// FUN_00353FC0, MenuModeSelect's item builder: `CM_Career`, `CM_Tokyo`, `CM_Arcade`, `CM_Networking` (with the
/// network), `GE_EXIT_TO_RE` (FUN_0033B480(9)), `SD_Garage` (FUN_0033B480(0x0C), with cars in the garage),
/// `CM_Options` (FUN_00339D58(7)) and `CM_QuitGame` (FUN_0033B480(0x26)); the selection starts on the first
/// (FUN_00587FF8(list, 0, −1)). The heading call FUN_00339020(`Frontend`) is the empty stub.
pub fn main_menu_items(c: &MainMenuContext) -> Vec<Item> {
    let mut v = Vec::new();
    let mut push = |label, action| v.push(Item { label, action });
    push("CM_Career", Action::Career);
    push("CM_Tokyo", Action::Tokyo);
    push("CM_Arcade", Action::Arcade);
    if c.network {
        push("CM_Networking", Action::Network);
    }
    push("GE_EXIT_TO_RE", Action::RaceEditor);
    if c.garage_cars != 0 {
        push("SD_Garage", Action::Garage);
    }
    push("CM_Options", Action::Options);
    push("CM_QuitGame", Action::QuitGame);
    v
}

/// The question MenuConfirm (front-end screen 6, FUN_0034AA68; set up by FUN_0033B580 from the stored choice
/// +0xFC) shows for a front-end action (pause state 7): the race-editor and garage exits take the plain texts
/// there, the `_Warn` ones being for a race before its state 6.
pub fn confirm_prompt(action: Action) -> Option<&'static str> {
    match action {
        Action::QuitGame => Some("PM_AreYouSureQuitGame"),
        Action::RaceEditor => Some("PM_AreYouSureExitToEditor"),
        Action::Garage => Some("PM_AreYouSureExitToGarage"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(c: &MainMenuContext) -> Vec<&'static str> {
        main_menu_items(c).iter().map(|i| i.label).collect()
    }

    #[test]
    fn the_main_menu_follows_the_network_and_garage() {
        assert_eq!(labels(&MainMenuContext::default()), ["CM_Career", "CM_Tokyo", "CM_Arcade", "GE_EXIT_TO_RE", "CM_Options", "CM_QuitGame"]);
        let all = MainMenuContext { network: true, garage_cars: 1 };
        assert_eq!(labels(&all), ["CM_Career", "CM_Tokyo", "CM_Arcade", "CM_Networking", "GE_EXIT_TO_RE", "SD_Garage", "CM_Options", "CM_QuitGame"]);
        assert_eq!(confirm_prompt(Action::QuitGame), Some("PM_AreYouSureQuitGame"));
        assert_eq!(confirm_prompt(Action::Arcade), None);
    }
}

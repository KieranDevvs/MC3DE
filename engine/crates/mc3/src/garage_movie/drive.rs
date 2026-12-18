//! Showroom test drive (FUN_00335140, FUN_003389F8). The displayed vehicle
//! is temporary. Keep the entire career, including unsaved changes, out of
//! the free drive and its trip accounting.
use crate::{App, Args, career_root, flash, pause, save, stats};

pub(crate) struct Drive {
    garage: Args,
    row: i32,
    paint: Option<[u8; 2]>,
    career: Option<career_root::Career>,
    save: Option<save::Save>,
    changed: bool,
    saving: bool,
    stats: stats::Stats,
    play_time: f32,
}

pub(crate) fn pause_menu(style: pause::Style) -> pause::PauseMenu {
    use pause::{Action, Item};
    let items = [
        ("GE_CONTINUE_TESTDRIVE", Action::Continue),
        ("GE_RETURN_TO_GARAGE", Action::Garage),
    ]
    .into_iter()
    .map(|(label, action)| Item {
        label: label.into(),
        value: false,
        action,
    })
    .collect();
    pause::PauseMenu::new(style, items)
}

impl App {
    pub(super) fn start_test_drive(&mut self, model: &str, row: i32, paint: Option<[u8; 2]>) {
        let file = self.game.scene_dir.join(format!("{model}.glb"));
        if !file.is_file() || !self.career_session || self.test_drive.is_some() {
            return;
        }
        self.test_drive = Some(Box::new(Drive {
            garage: self.args.clone(),
            row,
            paint,
            career: self.career.take(),
            save: self.game.save.take(),
            changed: std::mem::take(&mut self.game.save_changed),
            saving: std::mem::take(&mut self.game.start_saving),
            stats: std::mem::take(&mut self.game.stats),
            play_time: std::mem::take(&mut self.game.play_time),
        }));
        // The career garage already holds this city's non-race setup.
        self.career_session = false;
        self.args.profile = None;
        self.args.garage = false;
        self.args.garage_slot = None;
        self.args.carcfg = None;
        self.args.performance = None;
        self.args.body = Default::default();
        self.args.body.paint = paint;
        self.args.car = Some(file.to_string_lossy().into_owned());
        log::info!("showroom test drive {model}, row {row}");
        self.begin_loading(self.args.clone(), false);
    }

    pub(crate) fn end_test_drive(&mut self) {
        self.close_pause();
        let Some(drive) = &self.test_drive else {
            return;
        };
        self.args = drive.garage.clone();
        self.begin_loading(self.args.clone(), false);
    }

    pub(crate) fn restore_showroom(&mut self) {
        let row = self.test_drive.take().map(|drive| {
            self.career = drive.career;
            self.career_session = true;
            self.game.career_session = true;
            self.game.career_changed = self.career.as_ref().is_some_and(|c| c.root.changed);
            self.game.save = drive.save;
            self.game.save_changed = drive.changed;
            self.game.start_saving = drive.saving;
            self.game.stats = drive.stats;
            self.game.play_time = drive.play_time;
            (drive.row, drive.paint)
        });
        // A first visit has no owned slot. Reuse the movie's showroom entry
        // with its one-based row, preserving an actual test drive's selection.
        let first = self.career_session && self.game.save.as_ref().is_none_or(|s| s.garage.is_empty());
        let row = row.or_else(|| first.then_some((1, None)));
        self.garage_movie = self.garage_screen(false);
        if let (Some((row, paint)), Some(screen)) = (row, &mut self.garage_movie) {
            screen.swatches.row = paint.map(|color| (row - 1, color));
            // The breadcrumb sprite samples NamesLevel1 during the first
            // update, before the host sees the movie commit choice1.
            screen.player.set_global("selected1", flash::Value::Int(3));
            screen.player.set_global(
                "NamesLevel1",
                flash::Value::Str(self.game.strings.get("Showroom").into()),
            );
            // DAT_006179B6: toplevel consumes fromtestdrive to select showroom.
            screen
                .player
                .set_global("selected2", flash::Value::Int(row));
            screen
                .player
                .set_global("fromtestdrive", flash::Value::Int(1));
            screen.wait_release = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drive_has_only_resume_and_return() {
        let mut menu = pause_menu(pause::Style::from_tunes(
            &Default::default(),
            &Default::default(),
        ));
        assert_eq!(menu.items.len(), 2);
        assert_eq!(menu.action(), Some(pause::Action::Continue));
        menu.down();
        assert_eq!(menu.action(), Some(pause::Action::Garage));
    }
}

//! Showroom preset cycling, FUN_003341F8 and 0x33484C..0x334954.
use super::*;
use mc3_assets::paint::{PaintJob, paint_map};

// Order is independent of the paint shop, and varies by vehicle.
fn palette(model: &str, group: u8) -> &'static [u8] {
    if group == 1 {
        return match model {
            "vp_gto_68" | "vp_montecarlo_78" | "vp_z28_81" | "vp_elcamino_70" => {
                &[7, 21, 17, 12, 18, 19]
            }
            "vp_delegance_03" => &[7, 21, 17, 4, 18, 19],
            "vp_monster_sr4_04" | "vp_jetta_03" => &[7, 1, 17, 3, 18, 19],
            "vp_d_lux_05" => &[7, 4, 17, 12, 18, 19],
            "vp_350z_04"
            | "vp_saleen_sr_00"
            | "vp_charger_99"
            | "vp_aprilia_mille_04"
            | "vp_cuevito_99"
            | "vp_skully_01" => &[7, 1, 17, 4, 18, 19],
            _ => &[7, 1, 17, 12, 18, 19],
        };
    }
    match model {
        "vp_gto_70" => &[1, 3, 0, 7, 9, 8, 15],
        "vp_h2_03" | "vp_hummer_02" => &[1, 8, 0, 7, 9],
        "vp_corvette_68" | "vp_belair_57" | "vp_fleetline_49" => &[1, 3, 0, 7, 9, 8, 14],
        "vp_ducati_999r_04" | "vp_ducati_ss1000_04" | "vp_ninja_03" | "vp_srt4_04" => {
            &[1, 3, 4, 7, 9, 8, 0]
        }
        "vp_ram_04"
        | "vp_silverado_ss_04"
        | "vp_corvettez06_03"
        | "vp_golfr32_04"
        | "vp_eclipse_04"
        | "vp_lancer_04"
        | "vp_supra_98"
        | "vp_skyline_02"
        | "vp_wcc_cfl_03"
        | "vp_wcc_eldiablo_st_00" => &[1, 3, 0, 7, 9, 8],
        _ => &[1, 3, 4, 7, 9, 8, 15, 0, 14],
    }
}
fn next(model: &str, [g, i]: [u8; 2], button: i32) -> [u8; 2] {
    let order = palette(model, g);
    let step = if button == 1 { -1 } else { 1 };
    let pos = order.iter().position(|&v| v == i).map_or(0, |k| {
        (k as i32 + step).rem_euclid(order.len() as i32) as usize
    });
    [g, order[pos]]
}
#[derive(Default)]
pub(super) struct Swatches {
    pub row: Option<(i32, [u8; 2])>,
    groups: Option<Vec<Vec<PaintJob>>>,
}
impl Swatches {
    pub fn for_row(&self, row: i32) -> Option<[u8; 2]> {
        self.row.filter(|(r, _)| *r == row).map(|(_, v)| v)
    }
    pub fn cycle(&mut self, app: &mut App, row: i32, model: &str, button: i32) -> Option<()> {
        let dir = std::path::Path::new(app.game.tune_dir.as_deref()?).parent()?;
        let cfg = mc3_assets::tune::Tune::load(
            dir.join("tune/vehicle/customdata")
                .join(format!("{model}.carcfg")),
        )
        .ok()?;
        let base = self.for_row(row).unwrap_or([
            cfg.i32("PaintType", 0) as u8,
            cfg.i32("PaintPreset", 0) as u8,
        ]);
        if self.groups.is_none() {
            let read = |file: &str| {
                mc3_assets::overlay::read(dir.join("resources/vehicle").join(file)).ok()
            };
            let packs =
                mc3_assets::vinyl::VinylPacks::new(read("decal.pck")?, read("decal.ppf")?).ok()?;
            self.groups = Some(PaintJob::groups(&packs).ok()?);
        }
        let [g, i] = next(model, base, button);
        let job = self.groups.as_ref()?.get(g as usize)?.get(i as usize)?;
        let (active, map, _) = app.game.car_paint.as_mut()?;
        *active = job.clone();
        *map = paint_map(job);
        self.row = Some((row, [g, i]));
        log::info!("showroom {model} paint {}", job.name);
        Some(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scion_and_hummer_wrap() {
        assert_eq!(next("vp_d_scion_tc_05", [1, 18], 2), [1, 19]);
        assert_eq!(next("vp_d_scion_tc_05", [1, 19], 2), [1, 7]);
        assert_eq!(next("vp_h2_03", [0, 1], 1), [0, 9]);
        assert_eq!(next("vp_h2_03", [0, 5], 1), [0, 1]);
    }
}

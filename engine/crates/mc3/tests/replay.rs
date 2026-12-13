//! The Instant Replay's determinism (X-22): `mc3 --replay-check N` records N frames of a headless race through the
//! replay recorder, reloads the race with the recorded seed and replays the stream; every 30-frame position check
//! must match and every racer must end where it was recorded. Run in its own process, as the check draws from the
//! engine's global seeds. Skipped without the exported data (out/engine, git-ignored).

#[test]
fn a_recorded_race_replays_without_a_desync() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
    if !data.join("atlanta_midnight_clear.glb").is_file() {
        eprintln!("skipped: no exported data at {}", data.display());
        return;
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_mc3"))
        .args(["atlanta_midnight_clear", "--car", "vp_350z_04", "--race", "atl_circuit_easy_cityloop_race01", "--mute", "--replay-check", "1200", "--data"])
        .arg(&data)
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .expect("run mc3");
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.starts_with("replay check:")).unwrap_or_else(|| panic!("no report: {text}\n{}", String::from_utf8_lossy(&out.stderr)));
    assert!(out.status.success(), "{line}");
    assert!(line.contains("no desync") && line.contains("stream end true"), "{line}");
    let drift = line.split("car drift [").nth(1).expect("drift list").trim_end_matches(']');
    assert!(drift.split(", ").all(|d| d.parse::<f32>() == Ok(0.0)), "{line}");
}

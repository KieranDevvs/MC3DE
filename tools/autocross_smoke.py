"""Hidden PAL Beachcross save, retry and results test. Run after building mc3 in release mode.
Pass --slow-loss to also spend about three minutes deliberately losing a rematch.
"""
import argparse
import json
import tempfile
from pathlib import Path

from career_smoke import ROOT, game, inputs, menu, wait_for

TRACK = "sd_autox_easy_beachcross_race01"
ARGS = ("sd", "--car", "vp_d_scion_tc_05", "--race", TRACK, "--profile", "Test")


def ready(send):
    return wait_for(send, "autocross ready", lambda s: s["app"] == "race"
                    and s["race"]["type"] == 21 and s["race"]["state"] == 4
                    and not s["paused"])["race"]


def finish(send, slow=False):
    path = next((ROOT / "out/assets/tune/race/sd").rglob(TRACK + ".rac"))
    points = [line.split()[1:4] for line in path.read_text().splitlines() if line.startswith("Checkpoint ")]
    assert len(points) == 3
    for lap in range(3):
        for point in points:
            if slow:
                send("wait 18")
            send("tp " + ",".join(point) + ",90")
            send("wait 0.55")
        print(f"lap {lap + 1}", flush=True)
    state = wait_for(send, "results", lambda s: s["screen"].strip() == "RESULTS")
    place = state["race"]["place"]
    print("place", place, menu(state), flush=True)
    assert place == (7 if slow else 1)
    assert "Test" in menu(state)[place - 1]
    inputs(send, "cross")
    wait_for(send, "race over", lambda s: "RestartRace" in menu(s))


def saved_best(folder):
    save = json.loads((folder / "saves/Test.json").read_text())
    times = [r["value"]["v"] for r in save["stats"] if r["key"] == "r:TI" and r["sid"] == 63]
    assert len(times) == 1 and times[0] > 0, times
    return times[0]


def run(folder, slow):
    (folder / "saves").mkdir()
    with game(folder, *ARGS) as send:
        assert ready(send)["personal_best"] == 0
        finish(send)
        best = saved_best(folder)
        inputs(send, "cross")
        assert ready(send)["personal_best"] == best
        print("retry", best, flush=True)
    with game(folder, *ARGS) as send:
        assert ready(send)["personal_best"] == best
        print("reload", best, flush=True)
        if slow:
            finish(send, slow=True)
            assert saved_best(folder) == best
            print("slower finish kept record", best)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--slow-loss", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp), args.slow_loss)

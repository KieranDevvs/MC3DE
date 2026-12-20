"""Hidden PAL map, movie archive and garage check on a disposable profile copy.

Pass a San Diego save with Atlanta unlocked and the opening race complete, or an
Atlanta save with Detroit unlocked. Requires an exported game
and a release build. The approaches below are for the stock Scion tC.
"""
import argparse
import json
import tempfile
from pathlib import Path

from career_smoke import game, inputs, open_career, press_until, wait_for


def state(send):
    return json.loads(send("state"))


def panel(send):
    return state(send)["navigation"]["map"]


def approach(send, point):
    assert send("tp " + point) == "ok"
    send("wait 1")
    pos = state(send)["player"]["pos"]
    print("door approach", pos, flush=True)
    assert abs(pos[1]) < 2, pos
    send("throttle 1")
    send("wait 3")
    send("drive off")


def run(folder, source, folder_shots=None):
    data = json.loads(source.read_bytes())
    home = data["city"]
    assert home in (0, 1)
    dest = home + 1
    data["profile"] = "Test"
    saves = folder / "saves"
    saves.mkdir()
    profile = saves / "Test.json"
    profile.write_text(json.dumps(data), encoding="utf8")
    with game(folder) as send:
        open_career(send)
        press_until(send, "career cruise", "cross 2", lambda s: s["app"] == "free_roam" and s["player"] and not s["screen"])
        inputs(send, "2 select 1")
        initial = panel(send)
        assert initial["city"] == home and initial["clips"] >= 8
        inputs(send, "circle 1 right")
        clip = panel(send)
        assert clip["panel"] == 2 and clip["clip"] != initial["clip"], clip
        if folder_shots:
            send(f"shot {folder_shots / 'nav_clip.png'}")
        inputs(send, "cross 1 up cross")
        wait_for(send, "movie started", lambda s: s["app"] == "movie")
        inputs(send, "2 start")
        wait_for(send, "map resumed", lambda s: s["app"] != "movie" and s["screen"] == "navsys")
        assert panel(send)["clip"] == clip["clip"] and panel(send)["panel"] == 2
        inputs(send, "circle 1")
        assert panel(send)["name"] == initial["name"]
        if home == 0:
            inputs(send, "l1 1")
            locked = panel(send)
            assert locked["city"] == 2, locked
            print("Detroit", "locked" if locked["locked"] else "unlocked", flush=True)
            inputs(send, "r1 1")
        # Another city: a notice only (frontend.md "The selection"), so no confirmation makes a destination.
        inputs(send, "r1 1")
        remote = panel(send)
        assert remote["city"] == dest and remote["prompt"] == "Change city to race?", remote
        inputs(send, "cross 1 up cross 1")
        assert state(send)["navigation"]["target"] is None
        if state(send)["screen"] == "navsys" and panel(send)["panel"]:
            inputs(send, "cross 1")
        inputs(send, "l1 1")
        # The list runs west to east and opens on the garage.
        seen = []
        for _ in range(panel(send)["count"]):
            seen.append(panel(send))
            inputs(send, "right 1")
        print("\n".join(f"{s['x']:8.1f} {s['kind']:10} {s['name']} | {s['prompt']} | {s['image']} | {s['line']} | {s['description']}" for s in seen), flush=True)
        xs = [s["x"] for s in seen]
        k = xs.index(min(xs))
        assert seen[0]["kind"] == "Garage" and xs[k:] + xs[:k] == sorted(xs), xs
        if folder_shots:
            send(f"shot {folder_shots / 'nav_list.png'}")
        assert panel(send)["kind"] == "Garage"
        inputs(send, "cross 1")
        if folder_shots:
            send(f"shot {folder_shots / 'nav_panel.png'}")
        inputs(send, "up cross 1")
        assert state(send)["navigation"]["target"] == seen[0]["name"]
        if home == 0:
            approach(send, "366,0,-63,-30")
            wait_for(send, "entered garage", lambda s: s["screen"].startswith("garage:"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    parser.add_argument("--shots", type=Path, help="a folder for two screenshots")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp), options.profile, options.shots and options.shots.resolve())

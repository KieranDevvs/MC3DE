"""Hidden PAL map, movie archive, garage and Movers check on a disposable profile copy.

Pass a San Diego save with Atlanta unlocked, Detroit locked and the opening race
complete, or an Atlanta save with Detroit unlocked. Requires an exported game
and a release build. The approaches below are for the stock Scion tC.
"""
import argparse
import json
import tempfile
from pathlib import Path

from career_smoke import game, inputs, wait_for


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


def run(folder, source):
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
        inputs(send, "4 cross 2 cross")
        wait_for(send, "career cruise", lambda s: s["app"] == "free_roam" and s["player"] and not s["screen"])
        inputs(send, "2 select 1")
        initial = panel(send)
        assert initial["city"] == home and initial["clips"] >= 8
        inputs(send, "circle 1 right")
        clip = panel(send)
        assert clip["panel"] == 2 and clip["clip"] != initial["clip"], clip
        inputs(send, "cross 1 up cross")
        wait_for(send, "movie started", lambda s: s["app"] == "movie")
        inputs(send, "2 start")
        wait_for(send, "map resumed", lambda s: s["app"] != "movie" and s["screen"] == "navsys")
        assert panel(send)["clip"] == clip["clip"] and panel(send)["panel"] == 2
        inputs(send, "circle 1")
        assert panel(send)["name"] == initial["name"]
        if home == 0:
            inputs(send, "l1 1 cross")
            locked = panel(send)
            assert locked["locked"] and locked["city"] == 2 and locked["panel"] == 0, locked
            inputs(send, "r1 1 up up cross 1 up cross 1")
            assert state(send)["navigation"]["target"] == "Garage"
            approach(send, "366,0,-63,-30")
            wait_for(send, "entered garage", lambda s: s["screen"] == "garage:Garage")
            inputs(send, "start")
            wait_for(send, "left garage", lambda s: s["app"] == "free_roam" and not s["screen"])
            inputs(send, "2 select 1")
        inputs(send, "r1 1")
        remote = panel(send)
        assert remote["city"] == dest and remote["action"] == "Travel", remote
        inputs(send, "cross 1 cross 1")
        assert panel(send)["panel"] == 0 and state(send)["navigation"]["target"] is None
        inputs(send, "cross 1 up cross 1")
        nav = state(send)["navigation"]
        print("route", nav, flush=True)
        assert nav["target"] == "Movers" and nav["via"] == [dest, remote["name"]]
        approach(send, "120,0,406,90" if home == 0 else "-773,0,-193,-174.5")
        arrived = lambda s: s["app"] == "free_roam" and s["navigation"]["city"] == dest
        s = wait_for(send, "changing city", lambda s: s["app"] == "movie" or arrived(s))
        if s["app"] == "movie":
            inputs(send, "2 start")
        wait_for(send, "new cruise", arrived)
        inputs(send, "2")
        nav = state(send)["navigation"]
        print("arrival", nav, flush=True)
        assert nav["target"] == remote["name"] or (nav["target"] == "Garage" and nav["via"] == [dest, remote["name"]])
        assert json.loads(profile.read_bytes())["city"] == dest
    with game(folder) as send:
        inputs(send, "4 cross 2 cross")
        s = wait_for(send, "reloaded profile", lambda s: s["app"] in ("movie", "free_roam"))
        if s["app"] == "movie":
            inputs(send, "2 start")
        wait_for(send, "reloaded destination city", lambda s: s["app"] == "free_roam"
                 and s["navigation"]["city"] == dest and s["player"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp), parser.parse_args().profile)

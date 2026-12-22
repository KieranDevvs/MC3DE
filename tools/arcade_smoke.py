"""Headless arcade playthrough from the menus. Requires exported game assets.

Run python tools/arcade_smoke.py from the repository after a release build.
Sets a San Diego ordered race up in the arcade menus, visits its checkpoints over the development control channel,
then goes through the results to the Race Over menu: restart, finish again, instant replay, next race, exit.
"""
import json
from pathlib import Path
import tempfile

from career_smoke import RACE, game, inputs, menu, press_until, wait_for

OVER = ["RestartRace", "NextRace", "InstantReplay", "CM_Options", "CM_ChangeVehicle", "GE_EXIT_TO_MC3FE"]


def pick(send, item):
    """Moves the selection to `item` and accepts it."""
    for _ in range(20):
        state = json.loads(send("state"))
        items = menu(state)
        if item in items and items[state["menu"]["selected"]] == item:
            return inputs(send, "cross")
        inputs(send, "down")
    raise TimeoutError(f"{item}: {state['menu']}")


def racing(send, label):
    """The race under way, any film or intro before it skipped."""
    return press_until(send, label, "cross 2", lambda s: s["app"] == "race" and s["race"] and s["race"]["state"] == 4 and not menu(s), 40)


def finish(send):
    for line in RACE.read_text().splitlines():
        if line.startswith("Checkpoint "):
            send("tp " + ",".join(line.split()[1:4]) + ",90")
            send("wait 0.6")
    wait_for(send, "results", lambda s: s["screen"].strip() == "RESULTS")
    press_until(send, "race over", "2 cross", lambda s: menu(s) == OVER)


def run(folder):
    (folder / "saves").mkdir()
    (folder / "saves/Test.json").write_text(json.dumps(dict(version=1, profile="Test", garage=[], current=0,
        money=0, career=[], percent=0, city=0, nickname="Test", stats=[], cars=[])))
    with game(folder) as send:
        wait_for(send, "main menu", lambda s: "CM_Arcade" in menu(s))
        inputs(send, "2")
        pick(send, "CM_Arcade")
        wait_for(send, "race menu", lambda s: "HS_short_Cruise" in menu(s))
        press_until(send, "race type", "down", lambda s: s["menu"]["selected"] == 1)
        press_until(send, "ordered race", "1 right 1", lambda s: any(RACE.stem in i for i in menu(s)))
        inputs(send, "cross 3 cross 3 cross 3")
        racing(send, "racing")
        finish(send)
        pick(send, "RestartRace")
        racing(send, "restarted")
        finish(send)
        pick(send, "InstantReplay")
        wait_for(send, "replay", lambda s: s["app"] == "race" and not menu(s))
        press_until(send, "replay menu", "3 start", lambda s: "ContinueReplay" in menu(s))
        pick(send, "NextRace")
        racing(send, "next race")
        press_until(send, "paused", "start 2", lambda s: s["paused"])
        pick(send, next(i for i in menu(json.loads(send("state"))) if "EXIT" in i))
        # "Are you sure you want to exit?" starts on No.
        inputs(send, "1 up cross")
        wait_for(send, "back in the menus", lambda s: s["app"] == "front_end" and menu(s))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="mc3-arcade-") as tmp:
        try:
            run(Path(tmp))
        except Exception:
            print((Path(tmp) / "engine.log").read_text(errors="replace")[-1500:])
            raise

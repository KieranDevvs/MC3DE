"""Headless PAL first purchase, race payout and reload. Requires exported game assets.

Run python tools/career_smoke.py from the repository after a release build.
Uses the development control channel to visit the ordered checkpoints.
"""
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import time
from contextlib import contextmanager

import mc3ctl

ROOT = Path(__file__).resolve().parents[1]
ENGINE = ROOT / "engine"
EXE = ENGINE / "target/release" / ("mc3.exe" if os.name == "nt" else "mc3")
RACE = ROOT / "out/assets/tune/race/sd/drag/easy/sd_drag_easy_firstrace_race01.rac"


@contextmanager
def game(folder, *args):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    env = dict(os.environ, MC3_SAVES=str(folder / "saves"), RUST_LOG="info", MC3_SETTINGS=str(folder / "settings.json"))
    with (folder / "engine.log").open("ab") as log:
        proc = subprocess.Popen(
            [EXE, "--hidden", "--no-intro", "--mute", "--control", str(port), "--size", "960x720", *args],
            cwd=ENGINE, env=env, stderr=log, stdout=log,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        try:
            for _ in range(150):
                if proc.poll() is not None:
                    raise RuntimeError(f"game exited with {proc.returncode}")
                try:
                    sock, reader = mc3ctl.connect(port, timeout=35)
                    break
                except ConnectionRefusedError:
                    time.sleep(0.1)
            else:
                raise TimeoutError("waiting for control socket")
            with sock, reader:
                def send(cmd):
                    reply = mc3ctl.send(sock, reader, cmd)
                    if reply.startswith("error"):
                        raise RuntimeError(f"{cmd}: {reply}")
                    return reply
                yield send
                send("quit")
                if proc.wait(timeout=15):
                    raise RuntimeError("game failed on exit")
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def wait_for(send, label, check, seconds=40):
    deadline = time.monotonic() + seconds
    while True:
        state = json.loads(send("state"))
        if check(state):
            print(label, flush=True)
            return state
        if time.monotonic() > deadline:
            raise TimeoutError(f"{label}: {state}")
        send("wait 0.4")


def inputs(send, sequence):
    for item in sequence.split():
        if item[0].isdigit():
            send("wait " + item)
        else:
            send("pad " + item)
            send("wait 0.8")


def menu(state):
    return (state["menu"] or {}).get("items", [])


def press_until(send, label, sequence, check, tries=15):
    """`sequence` again until `check` holds: the boot sequence and the menus' transitions drop presses."""
    for _ in range(tries):
        state = json.loads(send("state"))
        if check(state):
            print(label, flush=True)
            return state
        inputs(send, sequence)
    raise TimeoutError(f"{label}: {state}")


def open_career(send):
    wait_for(send, "main menu", lambda s: "CM_Career" in menu(s))
    press_until(send, "career", "cross 2", lambda s: menu(s) and "CM_Career" not in menu(s))


def run(folder):
    (folder / "saves").mkdir()
    profile = folder / "saves/Test.json"
    profile.write_text(json.dumps(dict(version=1, profile="Test", garage=[], current=0,
        money=0, career=[], percent=0, city=0, nickname="Test", stats=[], cars=[])))
    with game(folder) as send:
        open_career(send)
        wait_for(send, "empty career", lambda s: "BuyACar" in menu(s))
        press_until(send, "leaving the menu", "cross 2", lambda s: "BuyACar" not in menu(s))
        press_until(send, "showroom", "start 3", lambda s: s["screen"].startswith("garage:"))
        # The dealer's movie: "Purchase this vehicle?", accepted, then the garage's main menu.
        inputs(send, "2 cross cross")
        wait_for(send, "garage", lambda s: s["screen"] == "garage:Menus")
        # Exit Garage; the race's tutorial film is skipped.
        inputs(send, "4 start 3 cross")
        wait_for(send, "first race", lambda s: s["app"] == "race" and s["race"]["state"] == 4)
        points = [line.split()[1:4] for line in RACE.read_text().splitlines() if line.startswith("Checkpoint ")]
        # GU-148: two grounded samples before the finish volume. The second advances
        # the >10 m sampling threshold and stores the first for the return to cruise.
        approach = [["956.55", "0", "569.33"], ["953.55", "0", "581.33"]]
        for point in points[:-1] + approach + points[-1:]:
            send("tp " + ",".join(point) + ",90")
            send("wait 1.25" if point in approach else "wait 0.55")
            if point in approach:
                state = json.loads(send("state"))
                if state["race"]["state"] != 4:
                    raise ValueError("finish triggered before the cruise samples")
                last = state["player"]["pos"]
        wait_for(send, "results", lambda s: s["screen"].strip() == "RESULTS")
        inputs(send, "1 cross")
        wait_for(send, "rewards", lambda s: s["screen"].strip() == "REWARDS")
        inputs(send, "4 cross")
        wait_for(send, "race over", lambda s: "ContinueCareer" in menu(s))
        inputs(send, "1 cross 4 start")
        roam = wait_for(send, "free roam with rivals", lambda s: s["app"] == "free_roam" and s["rivals"])
    save = json.loads(profile.read_text())
    import math
    import struct
    raw = dict(save["career"])["CruiseStartData"]["v"]
    x, _, z, yaw, city = struct.unpack("<4fi", bytes(raw))
    car = roam["player"]
    rx, _, rz = car["pos"]
    gap = math.hypot(last[0] - rx, last[2] - rz)
    log = (folder / "engine.log").read_text(errors="replace")
    starts = re.findall(r"career cruise: start from CruiseStartData .* yaw ([-0-9.]+)", log)
    # The logged request precedes ground alignment. The settled car can turn slightly.
    if (not starts or abs(float(starts[-1]) - yaw) > 0.051
            or city != roam["navigation"]["city"] or math.hypot(rx - x, rz - z) > 0.5
            or math.hypot(x - 956.55, z - 569.33) > 0.5 or not 12 < gap < 13
            or abs(yaw - 90) > 3 or abs(car["heading"] - yaw) > 3):
        raise ValueError(f"unexpected cruise return: {city=} {x=} {z=} {yaw=} {car=} {gap=}")
    print(f"cruise return {gap:.2f} m behind last approach sample", flush=True)
    if save["garage"][save["current"]]["car"] != "vp_d_scion_tc_05":
        raise ValueError("unexpected active car")
    # FUN_004CE6F8 draws the prize from the career seed. Read the amount
    # displayed by Rewards independently of the wallet and save serializer.
    awards = re.findall(r'rewards: ".*?", place 1, prize ([0-9]+),', log)
    if len(awards) != 1 or int(awards[0]) <= 0:
        raise ValueError(f"expected one first-place prize, got {awards}")
    expected = 22000 - 16000 + int(awards[0])
    if save["money"] != expected or dict(save["career"])["Money"]["v"] != expected:
        raise ValueError(f"expected balance {expected}, got {save['money']}")
    print(f"prize {awards[0]}, balance {expected}", flush=True)
    with game(folder) as send:
        open_career(send)
        state = wait_for(send, "reloaded career", lambda s: "ContinueCareer" in menu(s) and "SD_Garage" in menu(s))
        inputs(send, "down " * menu(state).index("SD_Garage") + "cross")
        wait_for(send, "direct garage entry", lambda s: s["screen"] == "garage:Garage")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="mc3-career-") as tmp:
        try:
            run(Path(tmp))
        except Exception:
            log = (Path(tmp) / "engine.log").read_text(errors="replace")
            print("\n".join(line for line in log.splitlines() if any(x in line for x in ("race pay:", "garage Buy", "save Test", "race result", "career: state"))))
            print(log[-650:])
            raise

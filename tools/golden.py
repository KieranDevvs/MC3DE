"""Golden-image render tests (T-05): render fixed scenes with `mc3 --shot` and compare them with stored references.

The references are renders of game content, so they live in the git-ignored out/golden/ref/ (never committed).
Create or refresh them with --update after checking the new images by eye.

  python tools/golden.py            # render to out/golden/new/, compare with out/golden/ref/, exit 1 on a mismatch
  python tools/golden.py --update   # render and store the results as the new references
  python tools/golden.py --update NAME...   # store only the named scenes; compare the others as usual

Tolerance per image: mean absolute difference <= 2.0 (0..255, over RGB) and at most 1 % of pixels off by more than 24.
Needs the exported data (out/engine) and a release build of the engine (engine/target/release/mc3[.exe]).
"""
import os
import shutil
import subprocess
import sys

from PIL import Image, ImageChops, ImageStat

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "engine", "target", "release", "mc3" + (".exe" if os.name == "nt" else ""))
NEW = os.path.join(ROOT, "out", "golden", "new")
REF = os.path.join(ROOT, "out", "golden", "ref")

# (name, engine arguments): fixed cameras and a fixed headless drive, all deterministic.
SCENES = [
    ("atlanta_midnight_fly", ["atlanta_midnight_clear", "--cam", "-150,15,-50,0.6,0.05"]),
    ("atlanta_dawn_fly", ["atlanta_dawn_clear", "--cam", "-150,15,-50,0.6,0.05"]),
    ("tokyo_dusk_rainy_fly", ["tokyo_dusk_rainy", "--cam", "0,40,0,0.8,-0.2"]),
    ("tokyo_water", ["tokyo_midnight_clear", "--cam", "560,15,-540,0.8,-0.5"]),
    ("atlanta_drive_4s", ["atlanta_midnight_clear", "--car", "vp_350z_04", "--simulate", "240", "--throttle", "1"]),
    ("detroit_garage_street", ["detroit_midnight_clear", "--car", "vp_350z_04", "--simulate", "30"]),
    ("sd_garage_street", ["sd_dawn_clear", "--car", "vp_350z_04", "--simulate", "30"]),
    ("tokyo_garage_street", ["tokyo_midnight_clear", "--car", "vp_350z_04", "--simulate", "30"]),
]
MEAN_LIMIT = 2.0
PIXEL_DELTA = 24
PIXEL_FRACTION = 0.01


def render(name, args):
    os.makedirs(NEW, exist_ok=True)
    out = os.path.join(NEW, name + ".png")
    subprocess.run([EXE, *args, "--mute", "--shot", out], cwd=os.path.join(ROOT, "engine"), check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=300)
    return out


def compare(a_path, b_path):
    a, b = Image.open(a_path).convert("RGB"), Image.open(b_path).convert("RGB")
    if a.size != b.size:
        return float("inf"), 1.0
    diff = ImageChops.difference(a, b)
    mean = sum(ImageStat.Stat(diff).mean) / 3.0
    gray = diff.convert("L").point(lambda v: 255 if v > PIXEL_DELTA else 0)
    frac = ImageStat.Stat(gray).mean[0] / 255.0
    return mean, frac


def main():
    argv = sys.argv[1:]
    update = "--update" in argv
    # Named scenes after --update: only those are stored (a traced change to one scene), the rest compared.
    only = {a for a in argv if a != "--update"}
    unknown = only - {name for name, _ in SCENES}
    if unknown:
        sys.exit(f"unknown scenes: {', '.join(sorted(unknown))}")
    if not os.path.exists(EXE):
        sys.exit(f"build the engine first: {EXE} not found")
    failed = 0
    for name, args in SCENES:
        new = render(name, args)
        ref = os.path.join(REF, name + ".png")
        if update and (not only or name in only):
            os.makedirs(REF, exist_ok=True)
            shutil.copyfile(new, ref)
            print(f"{name}: reference stored")
            continue
        if not os.path.exists(ref):
            print(f"{name}: no reference (run with --update)")
            failed += 1
            continue
        mean, frac = compare(new, ref)
        ok = mean <= MEAN_LIMIT and frac <= PIXEL_FRACTION
        failed += not ok
        print(f"{name}: {'ok' if ok else 'MISMATCH'} (mean diff {mean:.2f}, {frac * 100:.2f} % pixels > {PIXEL_DELTA})")
    if failed:
        sys.exit(f"{failed} of {len(SCENES)} scenes failed")


if __name__ == "__main__":
    main()

"""Release build (D-03): builds the engine and the setup tool and packs them into dist/mc3de-<version>-<target>.zip.

    python tools/release.py            # Windows x64 (the host build)
    python tools/release.py --out DIR  # into DIR instead of dist/

The version is the engine's (engine/crates/mc3/Cargo.toml); the tool's <Version> (src/MC3DE.Tool/MC3DE.Tool.csproj)
must match and CHANGELOG.md must have a section for it. The archive holds:

    mc3.exe          the engine (cargo build --release)
    mc3de.exe        the setup tool and launcher, self-contained single file (no .NET install needed)
    nvngx_dlss.dll   NVIDIA's DLSS and its notices, when DLSS_SDK and VULKAN_SDK are set (CONTRIBUTING.md)
    play.cmd         `mc3de play %*`: sets up from the disc on first run (--iso), then starts the engine
    README.md, CHANGELOG.md, LICENSE, THIRD_PARTY_NOTICES.md, CONTRIBUTING.md

No game code or data goes in: the user's own disc is extracted and exported by `mc3de play --iso <image>` into
game/ and out/ beside the executables (README "Legal"). Linux packages wait on a Linux build of the engine (E-10).
"""

import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = {"win32": ("windows-x64", "win-x64", ".exe")}

PLAY_CMD = """@echo off
rem MC3DE launcher: first run `play --iso <your SLES-53717 disc image>`; afterwards `play` (engine options after --).
cd /d "%~dp0"
"%~dp0mc3de.exe" play %*
if errorlevel 1 pause
"""


def version() -> str:
    cargo = (ROOT / "engine/crates/mc3/Cargo.toml").read_text(encoding="utf-8")
    v = re.search(r'^version\s*=\s*"([^"]+)"', cargo, re.M).group(1)
    csproj = (ROOT / "src/MC3DE.Tool/MC3DE.Tool.csproj").read_text(encoding="utf-8-sig")
    t = re.search(r"<Version>([^<]+)</Version>", csproj)
    if not t or t.group(1) != v:
        sys.exit(f"version mismatch: engine {v}, tool {t.group(1) if t else 'unset'}")
    if not re.search(rf"^## \[?{re.escape(v)}\]?", (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"), re.M):
        sys.exit(f"CHANGELOG.md has no section for {v}")
    return v


def run(*cmd, cwd=ROOT):
    print(">", " ".join(map(str, cmd)), flush=True)
    subprocess.run(cmd, cwd=cwd, check=True)


def main():
    if sys.platform not in TARGETS:
        sys.exit(f"no release target for {sys.platform} yet (E-10)")
    name, rid, exe = TARGETS[sys.platform]
    v = version()
    args = sys.argv[1:]
    if args and (len(args) != 2 or args[0] != "--out"):
        sys.exit("usage: release.py [--out DIR]")
    stage = (Path(args[1]).resolve() if args else ROOT / "dist") / f"mc3de-{v}-{name}"
    shutil.rmtree(stage, ignore_errors=True)
    stage.mkdir(parents=True)

    run("cargo", "build", "--release", "-p", "mc3", cwd=ROOT / "engine")
    # The same test as mc3-dlss's build.rs, which builds without DLSS when one is missing.
    sdk, vulkan = (Path(os.environ.get(k) or "missing") for k in ("DLSS_SDK", "VULKAN_SDK"))
    needed = (sdk / "lib/Windows_x86_64/rel/nvngx_dlss.dll", sdk / "include/nvsdk_ngx_vk.h", vulkan / "Include/vulkan/vulkan.h")
    if not all(f.is_file() for f in needed):
        print("note: DLSS_SDK or VULKAN_SDK is not set or incomplete: this release has no DLSS (CONTRIBUTING.md)")
    else:
        shutil.copy2(sdk / "lib/Windows_x86_64/rel/nvngx_dlss.dll", stage)
        shutil.copy2(sdk / "LICENSE.txt", stage / "NVIDIA_DLSS_LICENSE.txt")
        shutil.copy2(ROOT / "docs/dlss-notices.txt", stage / "NVIDIA_DLSS_NOTICES.txt")
    shutil.copy2(ROOT / "engine/target/release" / f"mc3{exe}", stage)
    run("dotnet", "publish", "src/MC3DE.Tool/MC3DE.Tool.csproj", "-c", "Release", "-r", rid, "--self-contained", "true",
        "-p:PublishSingleFile=true", "-p:IncludeNativeLibrariesForSelfExtract=true", "-o", stage / "publish")
    shutil.copy2(stage / "publish" / f"mc3de{exe}", stage)
    shutil.rmtree(stage / "publish")
    for doc in ("README.md", "CHANGELOG.md", "LICENSE", "THIRD_PARTY_NOTICES.md", "CONTRIBUTING.md"):
        shutil.copy2(ROOT / doc, stage)
    (stage / "play.cmd").write_text(PLAY_CMD, encoding="ascii", newline="\r\n")

    archive = stage.parent / (stage.name + ".zip")
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(stage.rglob("*")):
            z.write(f, f.relative_to(stage.parent))
    print(f"{archive} ({archive.stat().st_size / 1048576:.1f} MB)")


if __name__ == "__main__":
    main()

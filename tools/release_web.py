"""Browser build (PC-09): the engine and the disc tool as WebAssembly, packed as a folder of static files in
dist/mc3de-<version>-web, and as a .zip of it.

    python tools/release_web.py               # into dist/
    python tools/release_web.py --out DIR     # into DIR
    python tools/release_web.py --serve 8080  # then serve it on http://localhost:8080 (this computer only)

Put the folder on any web server, on an https address (browsers allow WebGPU and private storage only there and on
localhost), or in a page of your own with <iframe src="…/index.html" allow="autoplay; fullscreen; gamepad">.

It is another way to the same game beside the Windows release (tools/release.py), not a replacement for it. No game code
or data goes in: the page takes the files from the user's own disc image, in the user's browser.
"""

import argparse
import functools
import hashlib
import http.server
import json
import shutil
import sys
import zipfile
from pathlib import Path

from release import ROOT, run, version

PAGE = ("index.html", "main.js", "storage.js", "pack.js", "files.js", "mount.js", "disc-tool.js", "maker.js", "extract-worker.js", "engine-worker.js", "sound.js")
KINDS = {".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json", ".html": "text/html"}
WASM = "wasm32-unknown-unknown"
# The lines the set-up prints, for the page's progress bar.
SETUP_LINES = 307


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, **KINDS}

    def end_headers(self):
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def log_message(self, *_):
        pass


def build(stage: Path):
    shutil.rmtree(stage, ignore_errors=True)
    stage.mkdir(parents=True)
    run("cargo", "build", "--release", "--locked", "-p", "mc3", "--target", WASM, cwd=ROOT / "engine")
    target = ROOT / "engine/target"
    run("cargo", "run", "--release", "--manifest-path", ROOT / "web/glue/Cargo.toml", "--target-dir", target / "web-glue", "--",
        target / WASM / "release/mc3.wasm", stage / "engine")
    published = target / "web-tool"
    shutil.rmtree(published, ignore_errors=True)
    run("dotnet", "publish", "src/MC3DE.Web/MC3DE.Web.csproj", "-c", "Release", "-o", published,
        # Else each commit would change the tool, and with it make every player's browser set up again.
        "-p:IncludeSourceRevisionInInformationalVersion=false")
    shutil.copytree(published / "wwwroot/_framework", stage / "tool/_framework")
    for f in PAGE:
        shutil.copy2(ROOT / "web" / f, stage)
    for doc in ("LICENSE", "THIRD_PARTY_NOTICES.md", "CHANGELOG.md"):
        shutil.copy2(ROOT / doc, stage)
    # The page takes the game files again when the tool that made them has changed.
    tool = hashlib.sha256()
    for f in ("MC3DE.Formats.wasm", "mc3de.wasm"):
        tool.update((stage / "tool/_framework" / f).read_bytes())
    (stage / "build.json").write_text(json.dumps({"version": version(), "tool": tool.hexdigest()[:16], "steps": SETUP_LINES}), encoding="ascii")


def main():
    p = argparse.ArgumentParser(description="Builds the browser version.")
    p.add_argument("--out", type=Path, default=ROOT / "dist")
    p.add_argument("--serve", type=int, metavar="PORT")
    p.add_argument("--no-build", action="store_true", help="only serve what the last run built")
    a = p.parse_args()
    stage = a.out.resolve() / f"mc3de-{version()}-web"
    if not a.no_build:
        build(stage)
        archive = stage.with_name(stage.name + ".zip")
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            for f in sorted(stage.rglob("*")):
                z.write(f, f.relative_to(stage.parent))
        print(f"{archive} ({archive.stat().st_size / 1048576:.1f} MB)")
    if a.serve:
        print(f"http://localhost:{a.serve}", flush=True)
        http.server.ThreadingHTTPServer(("127.0.0.1", a.serve), functools.partial(Handler, directory=str(stage))).serve_forever()


if __name__ == "__main__":
    sys.exit(main())

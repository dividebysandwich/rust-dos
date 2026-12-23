"""Replay the menu's driver and title inputs on the host OpenGL renderer."""

import argparse
import io
import json
import os
from pathlib import Path
import sys
import time

from PIL import Image, ImageChops

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import run


def dialog_title(file):
    with Image.open(file) as frame:
        return frame.convert("RGB").crop((182, 189, 455, 222))


def play(server, menu, target):
    steps = json.loads((menu / "source-menu.plan.json").read_text())["stops"]
    driver = dialog_title(menu / "driver.png")
    server.ask("POST", "/api/control/resume", {})
    number = 0
    sent = False
    while True:
        server.left()
        quiet = os.getenv("RUST_DOS_QUIET_FLAG")
        if quiet and Path(quiet).exists():
            raise SystemExit("Quiet requested")
        time.sleep(0.25)
        status = server.ask("GET", "/api/status")
        ms = status["activity"]["emulated_ns"] // 1000000
        if not sent or ms >= 36000:
            data = server.ask("GET", "/api/screenshot", kind="image/png")
            if not sent:
                title = dialog_title(io.BytesIO(data))
                if not ImageChops.difference(driver, title).getbbox():
                    events = [
                        {"type": "wait", "ms": 500},
                        *steps[1]["input"],
                        {"type": "wait", "ms": 1300},
                        steps[2]["input"][0],
                    ]
                    server.ask("POST", "/api/input/batch?wait=false", {"events": events})
                    sent = True
            if ms >= 36000:
                (target / f"frame-{number:03d}.png").write_bytes(data)
                number += 1
        if ms >= 65000 or number >= 360:
            break

    backend = server.ask("GET", "/api/stats")["voodoo_renderer"]
    triangles = status["video"]["voodoo"]["triangles"]
    print(backend, triangles, "triangles,", number, "screenshots")
    if not sent or backend != "opengl" or not triangles:
        raise SystemExit("Missing driver input or OpenGL rendering")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True, help="Verified rust-dos build")
    parser.add_argument("menu", type=Path, help="Complete menu run by fixtures/run.py")
    parser.add_argument("target", type=Path, help="New private output directory")
    args = parser.parse_args()
    menu = args.menu.resolve()
    target = args.target.resolve()
    result = json.loads((menu / "result.json").read_text())
    exe = args.exe.resolve()
    if run.hash_file(exe) != result["exe"]:
        raise SystemExit("Use the menu run's original executable")
    if result["status"] != "complete":
        raise SystemExit("Complete the menu run first")
    template = (menu / "run.conf").read_text()
    original = result["same"]["run"]
    if original not in template or "machine=svga_voodoo3" not in template:
        raise SystemExit("Expected the Voodoo3 menu configuration")
    target.mkdir()
    for folder in ("overlay-C", "capture", "no-roms"):
        (target / folder).mkdir()
    # The menu's configuration has renderer=software.
    config = template.replace(original, str(target)).replace("renderer=software\n", "")
    config = config.replace(
        "machine=svga_voodoo3", "machine=svga_voodoo3\nrenderer=opengl\nvoodoo_scale=1"
    )
    (target / "test.conf").write_text(config)
    command = [
        str(exe), "-c", "test.conf", "--hidden", "--mute",
        "--debug-server", "127.0.0.1:0", "--cycles", "150000",
        "--log", "game.log", "--trace-3d", "graphics.trace",
    ]
    child = run.spawn(command, os.environ.copy(), target)
    server = None
    try:
        server = run.find_server(child, target, time.monotonic() + 360)
        play(server, menu, target)
    finally:
        run.stop_child(child, server)


if __name__ == "__main__":
    main()

"""Compare the original AFL disc with its subchannel data intact."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

sys.path.insert(0, str(Path.cwd() / "fixtures"))
import run

scene = Path(__file__).resolve().parent
output_dir, installed, disc = (Path(arg).resolve() for arg in sys.argv[1:4])
output_dir.mkdir(parents=True, exist_ok=True)
builds = [Path(exe).resolve() for exe in sys.argv[4:]]
subchannel = disc.with_suffix(".sub")
files = json.loads((scene / "files.json").read_text())
for name, expected in files["args"]["installed"].items():
    if run.hash_file(installed / name) != expected:
        raise RuntimeError(f"Installed file changed: {name}")
for name, expected in files["args"]["disc"].items():
    path = disc if name == "." else disc.parent / name
    if run.hash_file(path) != expected:
        raise RuntimeError(f"Original disc input changed: {path.name}")
if not subchannel.is_file():
    raise RuntimeError("The original AFL disc subchannel is missing")
print("Disc subchannel XXH3:", run.hash_file(subchannel), flush=True)

plan = json.loads((scene / "teams.plan.json").read_text())
configuration = (scene / "afl.conf").read_text()

quiet = os.environ.get("RUST_DOS_QUIET_FLAG")


class Server(run.Server):
    def left(self, most=60.0):
        if quiet and Path(quiet).exists():
            raise run.Incomplete("The machine requested quiet")
        return super().left(most)


for exe in builds:
    result = output_dir / exe.parent.name
    result.mkdir()
    config = result / "run.conf"
    drives = f'[drives]\nC="{installed}" -overlay "{result / "overlay"}"\nD="{disc}" cdrom'
    config.write_text(drives + "\n\n[shell]\nsave_history=false\n\n" + configuration)
    stdout = result / "output.txt"
    deadline = time.monotonic() + 85
    with stdout.open("wb") as stream:
        child = subprocess.Popen(
            [
                str(exe), "--config", str(config), "--log", str(result / "game.log"),
                "--debug-server", "127.0.0.1:0", "--deterministic", "--mute",
                "--cycles", str(plan["cycles"]), "--start-time", plan["start_time"],
            ],
            cwd=result,
            env={**os.environ, "SDL_VIDEO_DRIVER": "dummy"},
            stdout=stream, stderr=subprocess.STDOUT,
        )
        try:
            while child.poll() is None and time.monotonic() < deadline:
                if quiet and Path(quiet).exists():
                    raise run.Incomplete("The machine requested quiet")
                address = re.search(rb"127\.0\.0\.1:[0-9]+", stdout.read_bytes())
                if address:
                    break
                time.sleep(0.1)
            else:
                raise RuntimeError("The emulator did not open its debug port")
            server = Server(child, address.group().decode(), deadline)
            _, now, _ = server.now()
            for stop in plan["stops"]:
                status, now, _ = run.stop_at_time(server, stop["ms"], now)
                print(exe.parent.name, stop["shot"], now, status.get("shell_idle"), flush=True)
                picture = server.ask("GET", "/api/screenshot", kind="image/png")
                (result / (stop["shot"] + ".png")).write_bytes(picture)
                if "input" in stop:
                    events = run.settled(stop["input"], plan["click_settle_ms"])
                    held = server.ask("POST", "/api/input/batch?wait=false", {"events": events})
                    if not held.get("held"):
                        raise RuntimeError("Input was not held while the emulator was paused")
        finally:
            if child.poll() is None:
                child.terminate()
            child.wait(timeout=10)

"""Compare the original AFL disc with its subchannel data intact."""

import argparse
from copy import deepcopy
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
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("output_dir", type=Path)
parser.add_argument("installed", type=Path)
parser.add_argument("disc", type=Path)
parser.add_argument("builds", nargs="+", type=Path, help="baseline first")
parser.add_argument("--plan", type=Path)
parser.add_argument(
    "--install", action="store_true", help="compare clean installs from a blank drive"
)
parser.add_argument(
    "--no-baseline",
    action="store_true",
    help="check every build against the candidate's pictures",
)
args = parser.parse_args()
output_dir, installed, disc = (
    path.resolve() for path in (args.output_dir, args.installed, args.disc)
)
output_dir.mkdir(parents=True, exist_ok=True)
builds = [exe.resolve() for exe in args.builds]
subchannel = disc.with_suffix(".sub")
files_name = "installer.files.json" if args.install else "files.json"
files = json.loads((scene / files_name).read_text())
if args.install:
    if not installed.is_dir() or any(path.is_file() for path in installed.rglob("*")):
        raise RuntimeError("The installer needs a blank drive containing only directories")
else:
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

default_plan = "installer.plan.json" if args.install else "teams.plan.json"
plan = json.loads((args.plan or scene / default_plan).read_text())
configuration = (scene / "afl.conf").read_text()
if args.install:
    configuration = configuration.replace("windows_color_depth=16", "windows_color_depth=8")

quiet = os.environ.get("RUST_DOS_QUIET_FLAG")


class Server(run.Server):
    def left(self, most=60.0):
        if quiet and Path(quiet).exists():
            raise run.Incomplete("The machine requested quiet")
        return super().left(most)


for number, exe in enumerate(builds):
    baseline = number == 0 and not args.no_baseline
    result = output_dir / exe.parent.name
    result.mkdir()
    config = result / "run.conf"
    drives = f'[drives]\nC="{installed}" -overlay "{result / "overlay"}"\nD="{disc}" cdrom'
    config.write_text(drives + "\n\n[shell]\nsave_history=false\n\n" + configuration)
    stdout = result / "output.txt"
    deadline = time.monotonic() + (220 if args.install else 400)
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
            stops = plan.get("baseline_stops", plan["stops"]) if baseline else plan["stops"]
            if args.install and baseline:
                stops = deepcopy(stops)
                stops[-2]["input"][-1]["hash"] = plan["baseline_result_hash"]
            playback = {**plan, "stops": stops}
            evidence = {
                "same": {},
                "answers": plan["setups"]["afl"]["answers"],
                "inputs": [],
                "stops": [],
                "waits": [],
            }
            try:
                run.play(server, playback, "afl", files, None, result, evidence)
            finally:
                run.write_json(result / "evidence.json", evidence)
            print(exe.parent.name, [wait["label"] for wait in evidence["waits"]], flush=True)
            if args.install:
                created = plan["installed_files"]
                if baseline:
                    if (result / "overlay" / "AFL/FOOTY.EXE").exists():
                        raise RuntimeError("The baseline unexpectedly installed the game")
                else:
                    for name, expected in created.items():
                        path = result / "overlay" / name
                        if not path.is_file() or run.hash_file(path) != expected:
                            raise RuntimeError(f"Missing or different installed file: {name}")
                    run.write_json(result / "installed-files.json", created)
        finally:
            if child.poll() is None:
                child.terminate()
            child.wait(timeout=10)

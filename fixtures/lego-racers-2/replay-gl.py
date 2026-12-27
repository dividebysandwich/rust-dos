"""Play the Arcade fixture with live OpenGL and sample the grid."""

import importlib.util
import json
import os
from pathlib import Path
import sys
import time


path = Path.cwd() / "fixtures" / "run.py"
sys.path.insert(0, str(path.parent))
spec = importlib.util.spec_from_file_location("fixture_runner", path)
runner = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = runner
spec.loader.exec_module(runner)

if len(sys.argv) != 6:
    sys.exit("usage: replay-gl.py EXE FIXTURE_DIR OUTPUT_DIR GAME_DIR DISC")
exe, folder, out, game, disc = (Path(arg).resolve() for arg in sys.argv[1:])
plan = json.loads((folder / "arcade.plan.json").read_text())
files = json.loads((folder / "files.json").read_text())
args = {"game": game, "disc": disc}
before = runner.check_files(files, args, "files.json")
out.mkdir()
lines, copies = runner.drive_lines(plan["drives"], args, out)
assert not copies
for name in ("no-roms", "capture"):
    (out / name).mkdir()
conf = (folder / "voodoo3.conf").read_text().replace(
    "renderer=software", "renderer=opengl"
)
runner.write_config(conf, lines, args, out)
env, _ = runner.environment(
    {"window": "hidden", "renderer": ["video.voodoo.renderer", "opengl"]}, "0"
)
command = [
    str(exe), "--config", str(out / "run.conf"),
    "--log", str(out / "emulator.log"), "--hidden",
    "--cycles", str(plan["cycles"]),
    "--debug-server", "127.0.0.1:0", "--exit-with-parent", str(os.getpid()),
    "--trace-3d", str(out / "d3d.trace"),
]
quiet = os.environ.get("RUST_DOS_QUIET_FLAG")
deadline = time.monotonic() + 240
child = runner.spawn(command, env, out)
server = None


def status():
    return server.ask("GET", "/api/status")


def ns(state):
    return state["activity"]["emulated_ns"]


def wait_to(ms):
    while True:
        if quiet and Path(quiet).exists():
            raise RuntimeError("Timing quiet flag active")
        server.left()
        state = status()
        if ns(state) >= ms * 1_000_000:
            return
        if state["paused"]:
            raise RuntimeError(f"machine paused before {ms} ms")
        time.sleep(0.012)


def shot(name):
    state = status()
    renderer = state["video"]["voodoo"]["renderer"]
    if renderer.lower() != "opengl":
        raise RuntimeError(f"Voodoo renderer is {renderer}")
    (out / f"{name}.png").write_bytes(
        server.ask("GET", "/api/screenshot", kind="image/png")
    )
    (out / f"{name}.json").write_text(json.dumps(state, indent=2))
    print(f"{name}: {ns(state)} ns, {renderer}", flush=True)


try:
    server = runner.find_server(child, out, deadline)
    keys = [
        action["key"]
        for stop in plan["stops"]
        for action in stop.get("input", [])
        if action["type"] == "key"
    ]
    for i, key in enumerate(keys):
        due = 35_000 + i * 1_500
        wait_to(due)
        server.ask("POST", "/api/control/pause", {})
        shot(f"choice-{i:02}")
        server.ask("POST", "/api/input/key?wait=false", {"key": key, "action": "down"})
        server.ask("POST", "/api/control/resume", {})
        wait_to(due + 200)
        server.ask("POST", "/api/input/key?wait=false", {"key": key, "action": "up"})
    for i, t in enumerate(range(57_000, 68_001, 125)):
        wait_to(t)
        server.ask("POST", "/api/control/pause", {})
        shot(f"grid-{i:02}")
        server.ask("POST", "/api/control/resume", {})
finally:
    runner.stop_child(child, server)

assert runner.check_files(files, args, "files.json") == before

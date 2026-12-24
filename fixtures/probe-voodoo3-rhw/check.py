"""Run our RHW.EXE on rust-dos and compare the probe's readback by state."""

import argparse
import os
from pathlib import Path
import shutil
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import run

HERE = Path(__file__).resolve().parent


def read_samples(path):
    samples = {}
    lines = path.read_text().splitlines()
    if not lines or lines[-1] != "done":
        raise SystemExit("Incomplete readback")
    for line in lines:
        if line.startswith("linear="):
            state = line[:16]
        elif line.startswith("  "):
            name, hr, *values = line.split()
            if hr != "00000000" or len(values) != 4:
                raise SystemExit(line)
            samples[state, name] = values
    return samples


def check_counts(path):
    # Rust-DOS already reports guard-band counts, even when a triangle
    # falls outside the viewport. The Win98 driver returns E_NOTIMPL.
    checked = 0
    for line in path.read_text().splitlines():
        if line.startswith("stats "):
            _, hr1, hr2, _, t0, t1, _, v0, v1 = line.split()
            if hr1 != "00000000" or hr2 != "00000000":
                raise SystemExit(line)
        elif line.startswith("outside stats "):
            _, _, hr, _, t2, _, v2 = line.split()
            triangles = int(t1) - int(t0), int(t2) - int(t1)
            vertices = int(v1) - int(v0), int(v2) - int(v1)
            print("GetStats deltas", triangles, vertices)
            if hr != "00000000" or triangles != (2, 2) or vertices != (4, 4):
                raise SystemExit("Viewport clipping changed GetStats")
        elif line.startswith("edge stats "):
            _, _, hr, _, t3, _, v3 = line.split()
            edge = int(t3) - int(t2), int(v3) - int(v2)
            print("Culled edge deltas", edge)
            if hr != "00000000" or edge != (0, 3):
                raise SystemExit("Viewport clipping counted a culled triangle")
            checked += 1
    if checked != 2:
        raise SystemExit("Missing GetStats controls")


def compare(path):
    expected = read_samples(HERE / "results-win98se.txt")
    actual = read_samples(path)
    if actual.keys() != expected.keys():
        raise SystemExit("Different strips")
    # These are controls for texture selection. The gradient itself
    # differs on main too (#4893), so report every pixel below but
    # check that binding the unused texture has no effect.
    state = "linear=0 persp=0"
    controls = {(state, "diffuseBound"), (state, "diffuseUnbound")}
    for samples in (actual, expected):
        if samples[state, "diffuseBound"] != samples[state, "diffuseUnbound"]:
            raise SystemExit("Unused texture changed the diffuse strip")
    wrong = []
    for mode in ("0", "1"):
        correct = total = 0
        for key, pixels in expected.items():
            state, name = key
            if state.endswith(mode):
                correct += sum(a == b for a, b in zip(actual[key], pixels))
                total += len(pixels)
                if actual[key] != pixels:
                    print(state, name, *actual[key], "expected", *pixels)
                    if state == "linear=0 persp=0" and key not in controls:
                        wrong.append(name)
        print(f"persp={mode}: {correct}/{total} exact samples")
    if wrong:
        raise SystemExit("Incorrect affine point samples in " + ", ".join(wrong))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True, help="rust-dos executable")
    parser.add_argument("--probe", type=Path, required=True, help="RHW.EXE from build.cmd")
    parser.add_argument("--opengl", action="store_true")
    parser.add_argument("work", type=Path, help="New private output directory")
    args = parser.parse_args()
    work = args.work.resolve()
    work.mkdir()
    shutil.copyfile(args.probe, work / "RHW.EXE")
    config = f"""[emulator]
version_check=never
builtin_windows=true
windows_version=98se
machine=svga_voodoo3
cpu=pentium_ii
memsize=128
keyboard_layout=us
windows_color_depth=16
windows_resolution=800x600
"""
    if args.opengl:
        config += "renderer=opengl\nvoodoo_scale=1\n"
    else:
        config += "renderer=software\n"
    config += f"""[drives]
C="{work}"
[shell]
save_history=false
[autoexec]
C:
RHW.EXE
"""
    (work / "test.conf").write_text(config)
    command = [
        str(args.exe.resolve()), "-c", "test.conf", "--hidden", "--mute",
        "--debug-server", "127.0.0.1:0", "--cycles", "150000",
        "--log", "rhw.log", "--trace-3d", "graphics.trace",
    ]
    if not args.opengl:
        command += ["--deterministic", "--start-time", "2000-09-01 12:00:00"]
    child = run.spawn(command, os.environ.copy(), work)
    server = None
    path = work / "RHW" / "RHW.TXT"
    try:
        server = run.find_server(child, work, time.monotonic() + 180)
        if args.opengl:
            server.ask("POST", "/api/control/resume", {})
            while not path.exists() or "done" not in path.read_text():
                server.left()
                quiet = os.getenv("RUST_DOS_QUIET_FLAG")
                if quiet and Path(quiet).exists():
                    raise SystemExit("Quiet requested")
                time.sleep(0.25)
        else:
            run.stop_at_time(server, 45000, server.now()[1])
        backend = server.ask("GET", "/api/stats")["voodoo_renderer"]
        triangles = server.ask("GET", "/api/status")["video"]["voodoo"]["triangles"]
        print(backend, triangles, "triangles")
        if (backend == "opengl") != args.opengl or not triangles:
            raise SystemExit("Check the active renderer")
    finally:
        run.stop_child(child, server)
    check_counts(path)
    compare(path)


if __name__ == "__main__":
    main()

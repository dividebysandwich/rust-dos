"""Add draw-state counts to an otherwise unmodified fixtures/run.py run."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import run

spawn = run.spawn


def trace(command, env, folder):
    return spawn([*command, "--trace-3d", str(folder / "graphics.trace")], env, folder)


if __name__ == "__main__":
    run.spawn = trace
    sys.exit(run.main())

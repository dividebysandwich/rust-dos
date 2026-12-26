"""Play the DOOM wait scenes, and save what the waits did.

    python fixtures/doom/waits.py --mode MODE --exe FILE --work DIR \
        --name NAME --arg game=DIR [--limit SECONDS]
    python fixtures/doom/waits.py --compare RUN_A RUN_B

It plays a plan with fixtures/run.py, setup svga, and adds what a plan
can't do. MODE is one of:

  batch    waits.plan.json, which sends waits.json as the input of its
           1 ms stop.
  script   scripted.plan.json, which sends no input, with the emulator
           started with --input-script waits.json.
  timeout  scripted.plan.json. Before the runner goes on from the 1 ms
           stop, this sends a batch whose wait_text never ends, with a
           typed line after it (TIMEOUT below).

Before the runner goes on to the last stop, it reads the journal's
wait_met and op_failed entries, and in timeout mode its input_delivered
entries and the timed-out operation's end. It writes them, without the
host's times and the journal's numbers, to waits-result.json in the
run's folder, which holds no host path, and prints them.

run.py records the plan and the command it built, so the records of a
script run lack --input-script: waits-result.json has it as "extra".

The second form compares the waits-result.json of two runs, after
compare.py has compared the runs themselves (or their --table, when the
plans differ). Exit codes are run.py's, and for --compare 0 when they
are the same, 22 when they differ.

The run's folder holds pictures of the program: don't commit or publish
it.
"""

import argparse
import json
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import run as runner  # noqa: E402  fixtures/run.py

SCRIPT = HERE / "waits.json"
PLANS = {
    "batch": HERE / "waits.plan.json",
    "script": HERE / "scripted.plan.json",
    "timeout": HERE / "scripted.plan.json",
}
SETUP = "svga"
FIRST_MS, READ_BEFORE_MS = 6000, 14000
TIMEOUT = [
    {"type": "wait_text", "text": "never", "timeout_ms": 2000},
    {"type": "type", "text": "DIR\n"},
]
KEPT = ("type", "emu_ns", "icount", "event", "label", "waited_ms", "error", "wait")


def entries(server, query):
    # Without allow_gap, the server refuses the request if entries are gone.
    reply = server.ask("GET", f"/api/journal?after=0&limit=1000&{query}")
    return [{k: e[k] for k in KEPT if k in e} for e in reply["entries"]]


def play(options):
    work = options.work.resolve()
    original_stop, original_spawn = runner.stop_at_time, runner.spawn
    saved = {"mode": options.mode, "extra": []}

    def stop_at_time(server, ms, now_ns):
        if ms == FIRST_MS and options.mode == "timeout":
            reply = server.ask("POST", "/api/input/batch?wait=false", {"events": TIMEOUT})
            runner.need(reply.get("held") is True, "the batch wasn't held", runner.Incomplete)
            saved["op"] = runner.at_path(reply, "op")
        if ms == READ_BEFORE_MS:
            saved["journal"] = entries(server, "type=wait_met,op_failed")
            if "op" in saved:
                op = saved.pop("op")
                saved["delivered"] = entries(server, "type=input_delivered")
                end = server.ask("GET", f"/api/ops/{op}")
                saved["timeout_end"] = {k: end.get(k) for k in ("state", "error")}
        return original_stop(server, ms, now_ns)

    def spawn(command, env, run):
        if options.mode == "script":
            saved["extra"] = ["--input-script", SCRIPT.name]
            command = [*command[:1], "--input-script", str(SCRIPT), *command[1:]]
        return original_spawn(command, env, run)

    if options.mode == "batch":
        plan = json.loads(PLANS["batch"].read_text(encoding="utf-8"))
        script = json.loads(SCRIPT.read_text(encoding="utf-8"))
        runner.need(plan["stops"][0]["input"] == script, "waits.plan.json isn't waits.json")
    runner.stop_at_time, runner.spawn = stop_at_time, spawn
    argv = [str(PLANS[options.mode]), "--setup", SETUP, "--exe", str(options.exe)]
    argv += ["--work", str(work), "--name", options.name, "--limit", str(options.limit)]
    argv += [x for arg in options.arg for x in ("--arg", arg)]
    code = runner.main(argv)
    if code != 0:
        return code
    result = {"driver": runner.hash_file(pathlib.Path(__file__)), **saved}
    runner.write_json(work / options.name / "waits-result.json", result)
    print(json.dumps(result, indent=1))
    return 0


def compare(first, second):
    a, b = (
        json.loads((run / "waits-result.json").read_text(encoding="utf-8"))
        for run in (first, second)
    )
    differ = sorted(key for key in a.keys() | b.keys() if a.get(key) != b.get(key))
    for key in differ:
        print(f"{key}: {a.get(key)!r} != {b.get(key)!r}")
    print("different" if differ else "the same")
    return 22 if differ else 0


def main():
    raw = argparse.RawDescriptionHelpFormatter
    parser = runner.Arguments(description=__doc__, formatter_class=raw, allow_abbrev=False)
    parser.add_argument("--compare", nargs=2, type=pathlib.Path, metavar="RUN")
    parser.add_argument("--mode", choices=sorted(PLANS))
    parser.add_argument("--exe", type=pathlib.Path)
    parser.add_argument("--work", type=pathlib.Path)
    parser.add_argument("--name")
    parser.add_argument("--arg", action="append", default=[], metavar="KEY=PATH")
    parser.add_argument("--limit", type=float, default=3600, metavar="SECONDS")
    options = parser.parse_args()
    if options.compare:
        return compare(*options.compare)
    if not (options.mode and options.exe and options.work and options.name):
        parser.error("--mode, --exe, --work and --name are needed")
    try:
        return play(options)
    except runner.Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 20


if __name__ == "__main__":
    sys.exit(main())

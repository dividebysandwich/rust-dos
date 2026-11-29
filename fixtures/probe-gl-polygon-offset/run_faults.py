"""The fault runs that README.md describes, with their predictions.

    python -I run_faults.py OUT_FOLDER JOBS

Each run is one cargo command for tests/win32 and one for the library,
with the tests' exact names. Exit 0 if every run counted and was as
predicted."""

import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
LOCAL = (36, 37)
WITH_LOCAL = (0, 1, 3, 19, 20)
PREDICTED = {
    0: [],
    1: [19, 20, 36],
    2: [19],
    3: [20, 21, 36],
    4: [22],
    5: [23],
    6: [25],
    7: [25],
    8: [26],
    9: [27],
    10: [27],
    11: [9, 10, 11, 28],
    12: [14, 15, 29],
    13: [29],
    14: [7, 10, 11, 16, 17, 31],
    15: [32],
    16: [33],
    17: [15, 35],
    18: [20],
    19: [36, 37],
    20: [],
}
NOT_PREDICTED = {20: [37]}

out, jobs = sys.argv[1:]
tests = {}
with open(f"{HERE}/tests.txt", encoding="utf-8") as listed:
    for number, line in enumerate(listed.read().splitlines(), 1):
        _, target, name = line.split()
        tests[number] = (target, name)
assert len(tests) == 38
os.makedirs(out)


def run(fault):
    """The numbers that failed, and what keeps the run from counting."""
    numbers = [n for n in tests if n <= 35 or (n in LOCAL and fault in WITH_LOCAL)]
    env = {k: v for k, v in os.environ.items() if k != "RD_OFFSET_FAULT"}
    if fault:
        env["RD_OFFSET_FAULT"] = str(fault)
    failed, bad = [], []
    for target in ("win32", "lib"):
        of = {n: tests[n][1] for n in numbers if tests[n][0] == target}
        part = ["--lib"] if target == "lib" else ["--test", target]
        command = ["cargo", "test", *part, "-v", "-j", jobs, "--", "--exact"]
        command += ["--include-ignored", "--test-threads=1", *of.values()]
        done = subprocess.run(
            command, env=env, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        )
        text = done.stdout.decode("utf-8", "replace")
        with open(f"{out}/{fault:02}-{target}.out", "w", encoding="utf-8") as f:
            f.write(text)
        if re.search(r"^\s*(?:Compiling|Dirty) ", text, re.M):
            bad.append(f"{target}: something was compiled")
        counts = re.findall(r"^test result: \S+ (\d+) passed; (\d+) failed; (\d+) ignored", text, re.M)
        if len(counts) != 1:
            bad.append(f"{target}: {len(counts)} results, exit {done.returncode}")
            continue
        passed, wrong, ignored = map(int, counts[0])
        # The failures are listed by name, whatever a test printed.
        lists = re.findall(r"^failures:\n((?:    \S+\n)+)", text, re.M)
        names = lists[-1].split() if lists else []
        started = [n for n, name in of.items() if re.search(rf"^test {re.escape(name)} \.\.\. ", text, re.M)]
        if started != list(of) or passed + wrong != len(of) or ignored:
            bad.append(f"{target}: {len(started)} of {len(of)} started, {counts[0]}")
        if len(names) != wrong or (done.returncode == 0) != (wrong == 0):
            bad.append(f"{target}: {wrong} failed, {names}, exit {done.returncode}")
        by_name = {name: n for n, name in of.items()}
        if any(name not in by_name for name in names):
            bad.append(f"{target}: a name that isn't listed, {names}")
        failed += [by_name[name] for name in names if name in by_name]
    return sorted(failed), bad


all_good = True
for fault, want in PREDICTED.items():
    failed, bad = run(fault)
    free = NOT_PREDICTED.get(fault, [])
    same = [n for n in failed if n not in free] == want
    good = same and not bad
    all_good &= good
    print(f"fault {fault:2}: failed {failed}, predicted {want}"
          f"{f', no prediction for {free}' if free else ''}"
          f"{'' if good else '  <-- NOT AS PREDICTED OR NOT VALID'} {bad or ''}", flush=True)
    if fault == 0 and not good:
        print("the build isn't valid: no fault runs")
        sys.exit(1)
sys.exit(0 if all_good else 1)

#!/usr/bin/env python3
"""Split RES16.EXE's times into its calls' costs, from its logs in
results/, and fit a read to a fixed cost and a cost a byte.

Each step's time is the faster of its two runs, less the loop's own
(`timer`). FindResource is `find`'s time (with its SizeofResource),
averaged over the resources. A LoadResource and its FreeResource are
`load_free` less that resource's `find`: a read for a non-discardable
resource, fitted by least squares; a load of one in memory for the
discardable `D10K`. LockResource and GlobalUnlock are `load_lock_free`
less `load_free`, averaged. With a CPU's rate (instructions a ms, as
#4248's), it gives each cost in instructions too.

    python3 fit.py results/res16-486-trio64-8.txt 13569 ...
"""
import sys

STEPS = ("load_lock_free", "load_free", "find", "timer")


def parse(path):
    """Each step's and resource's fastest time a call, and the sizes."""
    steps, sizes = {}, {}
    for line in open(path, encoding="latin-1"):
        words = dict(w.split("=", 1) for w in line.split()[1:] if "=" in w)
        if "ns_per_call" not in words:
            continue
        first = line.split()[0]
        step = next(s for s in STEPS if first.startswith(s))
        name = first[len(step) + 1:] or None
        key, ns = (step, name), int(words["ns_per_call"])
        steps[key] = min(ns, steps.get(key, ns))
        if name:
            sizes[name] = int(words["size"])
    return steps, sizes


def main(args):
    for path, rate in zip(args[::2], (float(r) for r in args[1::2])):
        steps, sizes = parse(path)
        timer = steps.pop(("timer", None), 0)
        steps = {k: ns - timer for k, ns in steps.items()}
        names = sorted(sizes, key=sizes.get)
        find = sum(steps[("find", n)] for n in names) / len(names)
        reads = [(sizes[n], steps[("load_free", n)] - steps[("find", n)])
                 for n in names if n.startswith("R")]
        mx = sum(x for x, _ in reads) / len(reads)
        my = sum(y for _, y in reads) / len(reads)
        byte = (sum((x - mx) * (y - my) for x, y in reads)
                / sum((x - mx) ** 2 for x, _ in reads))
        fixed = my - byte * mx
        cached = steps[("load_free", "D10K")] - steps[("find", "D10K")]
        lock = sum(steps[("load_lock_free", n)] - steps[("load_free", n)]
                   for n in names) / len(names)

        def both(ns):
            return f"{ns / 1000:8.1f} us, {ns * rate / 1e6:8.0f} instructions"
        print(f"{path} (the loop {timer / 1000:.1f} us taken off, rate {rate:.0f})")
        print(f"  FindResource:         {both(find)}")
        print(f"  read, fixed:          {both(fixed)}")
        print(f"  read, a byte:         {byte:8.2f} ns, {byte * rate / 1e6:8.3f} instructions")
        for size, ns in reads:
            model = fixed + byte * size
            print(f"    {size:6} bytes: {ns / 1000:8.1f} us, model {model / 1000:8.1f}"
                  f" ({(model - ns) / ns * 100:+.1f}%)")
        print(f"  load in memory:       {both(cached)}")
        print(f"  lock and unlock:      {both(lock)}")


if __name__ == "__main__":
    main(sys.argv[1:])

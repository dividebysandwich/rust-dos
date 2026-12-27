#!/usr/bin/env python3
"""Split RES16.EXE's times into its calls' costs, from its logs in
results/, and fit them as src/win16/resource.rs charges them.

Each step's time is the faster of its two runs, less the loop's own
(`timer`). FindResource by number is a fixed cost and one for each
entry of the type before it (`lookup_id100` to `lookup_id159`, after
six named entries); by name, a fixed cost (`find_only_C200`, the
type's first entry) and one for each named entry before it
(`lookup_T00` to `lookup_T59`), numbered ones taking the cost a
number's lookup takes for each. SizeofResource is `find` less
`find_only`. A read (LoadResource and FreeResource of a non-discardable
resource, `load_free` less `find`) is fitted by least squares to a
fixed cost and one a byte, or with `--split BYTES` (as for Windows for
Workgroups 3.11's step) to one line below that size and one from it. A load of a resource in memory is the
discardable ones', and of one whose handle is held `load_held`'s.
LockResource and GlobalUnlock are `load_lock_free` less `load_free`.
With a CPU's rate (instructions a ms, #4248's), it gives each cost in
instructions too.

    python3 fit.py results/res16-486-trio64-8.txt 13569 \\
        results/res16-pii350-virge-8.txt 102494
    python3 fit.py --split 8100 results/res16-486-trio64-8-wfw311.txt 13569 \\
        results/res16-pii350-trio64-8-wfw311.txt 102494
"""
import sys

STEPS = ("load_lock_free", "load_free", "load_held", "find_only", "find", "timer",
         "discarded", "cycle", "lookup", "load_bitmap")


def parse(path):
    """Each step's and resource's fastest time a call, the sizes, and
    the first loads' whole milliseconds."""
    steps, sizes, first = {}, {}, {}
    for line in open(path, encoding="latin-1"):
        words = line.split()
        if not words:
            continue
        fields = dict(w.split("=", 1) for w in words[1:] if "=" in w)
        if words[0].startswith("first_"):
            first[words[0][6:]] = int(fields["ms"])
            continue
        if "ns_per_call" not in fields:
            continue
        step = next(s for s in STEPS if words[0].startswith(s))
        name = words[0][len(step) + 1:] or None
        key, ns = (step, name), int(fields["ns_per_call"])
        steps[key] = min(ns, steps.get(key, ns))
        if name and step in ("find", "load_free"):
            sizes[name] = int(fields["size"])
    return steps, sizes, first


def line_fit(points):
    mx = sum(x for x, _ in points) / len(points)
    my = sum(y for _, y in points) / len(points)
    slope = (sum((x - mx) * (y - my) for x, y in points)
             / sum((x - mx) ** 2 for x, _ in points))
    return my - slope * mx, slope


def main(args):
    split = 0
    if args[:1] == ["--split"]:
        split, args = int(args[1]), args[2:]
    for path, rate in zip(args[::2], (float(r) for r in args[1::2])):
        steps, sizes, first = parse(path)
        timer = steps.pop(("timer", None), 0)
        s = {k: ns - timer for k, ns in steps.items()}
        names = sorted(n for n in sizes if ("find", n) in s)

        def both(ns):
            return f"{ns / 1000:8.2f} us, {ns * rate / 1e6:8.1f} instructions"

        print(f"{path} (the loop {timer / 1000:.1f} us taken off, rate {rate:.0f})")
        # By number: id100 has six named entries before it, id130 36
        # entries, id159 65.
        ids = [(6, s[("lookup", "id100")]), (36, s[("lookup", "id130")]),
               (65, s[("lookup", "id159")])]
        id_base, id_entry = line_fit(ids)
        print(f"  FindResource by number: {both(id_base)}, an entry {both(id_entry)}")
        # By name: T00 has 6 named and 60 numbered entries before it.
        name_base = s[("find_only", "C200")]
        ts = [(i, s[("lookup", f"T{i:02}")]) for i in (0, 30, 59)]
        _, named = line_fit(ts)
        print(f"  FindResource by name:   {both(name_base)}, a named entry {both(named)}")
        for label, before_named, before_numbered in (("T00", 6, 60), ("T30", 36, 60),
                                                     ("T59", 65, 60), ("NOPE", 66, 60)):
            model = name_base + named * before_named + id_entry * before_numbered
            got = s[("lookup", label)]
            print(f"    {label}: {got / 1000:7.1f} us, model {model / 1000:7.1f}"
                  f" ({(model - got) / got * 100:+.0f}%)")
        got = s[("lookup", "id999")]
        model = id_base + id_entry * 126
        print(f"    id999: {got / 1000:7.1f} us, model {model / 1000:7.1f}"
              f" ({(model - got) / got * 100:+.0f}%)")
        sizeof = sum(s[("find", n)] - s[("find_only", n)] for n in names) / len(names)
        print(f"  SizeofResource:         {both(sizeof)}")
        reads = [(sizes[n], s[("load_free", n)] - s[("find", n)])
                 for n in names if n[0] in "RCNP"]
        parts = [reads]
        if split:
            parts = [[r for r in reads if r[0] < split], [r for r in reads if r[0] >= split]]
        for part in parts:
            fixed, byte = line_fit(part)
            if split:
                low = part[0][0] >= split
                print(f"  reads of {'at least' if low else 'under'} {split} bytes:")
            print(f"  read, fixed:            {both(fixed)}")
            print(f"  read, a byte:           {byte:8.2f} ns, {byte * rate / 1e6:8.3f}"
                  " instructions")
            for size, ns in sorted(part):
                model = fixed + byte * size
                print(f"    {size:6} bytes: {ns / 1000:8.1f} us, model {model / 1000:8.1f}"
                      f" ({(model - ns) / ns * 100:+.1f}%)")
        cached = [s[("load_free", n)] - s[("find", n)] for n in ("D10K", "D10F")]
        print(f"  load in memory:         {both(sum(cached) / 2)}")
        held = s[("load_held", "R10K")] - s[("find", "R10K")]
        print(f"  load of a held one:     {both(held)}")
        lock = sum(s[("load_lock_free", n)] - s[("load_free", n)] for n in names) / len(names)
        print(f"  lock and unlock:        {both(lock)}")
        print(f"  discarded, reloaded:    {s[('discarded', 'D10K')] / 1000:8.1f} us")
        cycle = s[("cycle", "frames")]
        alone = sum(s[("load_lock_free", n)] for n in ("R1K", "R4K", "R10K", "R16K",
                                                         "R32K", "R65K")) / 6
        print(f"  six bitmaps in turn:    {cycle / 1000:8.1f} us a load, each alone"
              f" {alone / 1000:.1f} on average")
        print(f"  LoadBitmap 10 KB:       {s[('load_bitmap', 'R10K')] / 1000:8.1f} us")
        print("  first loads, ms: " + ", ".join(f"{n} {ms}" for n, ms in first.items()))


if __name__ == "__main__":
    main(sys.argv[1:])

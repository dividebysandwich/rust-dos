"""The helmet animation's span in capture.py's logs.

    python span.py results/run1.txt [results/run2.txt ...]

helmets.txt names the pictures by their hashes: `helmet` for each
complete frame of the animation, `before` for the game's black window
that comes before it, and `after` for the white the game paints after
it. In each log the span starts with the first change after the last
`before` picture that comes before the first helmet frame, and ends
with the first change to an `after` picture after the last helmet
frame: from the first picture that shows a helmet to the first that
shows none, as #4730's rust-dos runs count it. A change came between
the grab before it and its own grab, so the span lies between the
shortest and the longest of the edges' combinations, printed beside
it.

Pictures inside the span that aren't helmet frames are counted: those
are frames caught while the game drew them. A log where the span's
edges don't come as described is reported, so its pictures can be
looked at.

With more than one log, it ends with the spans' range and mean."""

import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent


def load_pictures():
    """{hash: kind} from helmets.txt, and the helmet frames in order."""
    kinds, helmets = {}, []
    for line in (HERE / "helmets.txt").read_text().splitlines():
        line = line.split("#", 1)[0].split()
        if not line:
            continue
        kind, digest = line
        if kind not in ("before", "helmet", "after"):
            sys.exit(f"helmets.txt: unknown kind {kind}")
        kinds[digest] = kind
        if kind == "helmet":
            helmets.append(digest)
    return kinds, helmets


def changes(path):
    rows = []
    for line in pathlib.Path(path).read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        t, before, digest = line.split()
        rows.append((float(t), None if before == "-" else float(before), digest))
    return rows


def span(rows, kinds):
    """The span in one log, or a reason why there is none."""
    hit = [i for i, r in enumerate(rows) if kinds.get(r[2]) == "helmet"]
    if not hit:
        return "no helmet frame"
    first, last = hit[0], hit[-1]
    befores = [i for i in range(first) if kinds.get(rows[i][2]) == "before"]
    if not befores:
        return "no `before` picture before the first helmet frame"
    begin = befores[-1] + 1
    ends = [i for i in range(last + 1, len(rows)) if kinds.get(rows[i][2]) == "after"]
    if not ends:
        return "no `after` picture after the last helmet frame"
    end = ends[0]
    if end != last + 1:
        return (f"{end - last - 1} unknown pictures between the last helmet frame "
                "and the first `after` picture")
    start, stop = rows[begin], rows[end]
    shown = []
    for r in rows[begin:end]:
        if kinds.get(r[2]) == "helmet" and r[2] not in shown:
            shown.append(r[2])
    others = [r for r in rows[begin:end] if kinds.get(r[2]) != "helmet"]
    return {
        "start": start[0], "start_before": start[1],
        "end": stop[0], "end_before": stop[1],
        "span": stop[0] - start[0],
        "low": stop[1] - start[0], "high": stop[0] - start[1],
        "helmets": len(shown), "others": len(others),
        "first_is_helmet": begin == first,
    }


def main():
    kinds, helmets = load_pictures()
    spans = []
    for path in sys.argv[1:]:
        s = span(changes(path), kinds)
        name = pathlib.Path(path).name
        if isinstance(s, str):
            print(f"{name}: {s}")
            continue
        spans.append(s["span"])
        print(f"{name}: first helmet picture at {s['start']:.1f} ms (grab before "
              f"{s['start_before']:.1f}), first picture after the helmets at "
              f"{s['end']:.1f} ms (grab before {s['end_before']:.1f}): span "
              f"{s['span']:.1f} ms (between {s['low']:.1f} and {s['high']:.1f}); "
              f"{s['helmets']} of {len(helmets)} helmet frames, "
              f"{s['others']} pictures caught while drawn"
              + ("" if s["first_is_helmet"] else ", the first of them one of those"))
    if len(spans) > 1:
        mean = sum(spans) / len(spans)
        print(f"{len(spans)} runs: span {min(spans):.1f} to {max(spans):.1f} ms, "
              f"mean {mean:.1f} ms")


if __name__ == "__main__":
    main()

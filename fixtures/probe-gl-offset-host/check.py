#!/usr/bin/env python3
"""python -B -E -P check.py RUN main|branch: compares a run of offset.c,
in the runner's folder RUN, with the expected results of rows.py.

Exit code 0: every cell is as expected. 1: a cell or a count isn't.
2: the run doesn't count, or Python failed. It changes nothing.
"""
import json
import pathlib
import re
import sys
import traceback

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import rows

CELL, ACROSS, WIDTH, HEIGHT = 16, 8, 128, 48
COLOURS = {(255, 0, 0): "red", (0, 0, 255): "blue", (255, 255, 0): "yellow"}
# The cells with units past 16 bits, which only the branch counts: each
# is one glBegin and glEnd, which adds 1 to the count.
PAST = sum(2 for row in rows.ROWS if not -32768 <= row[5] <= 32767 and row[3] & rows.FILL)


class NoResult(Exception):
    """The run doesn't count (exit code 2)."""


def need(ok, why):
    if not ok:
        raise NoResult(why)


def text_of(run):
    """OFFSET.TXT: the colours it has for the cells' pixels, and the size
    of the screen."""
    files = [p for p in run.glob("copy-C/*") if p.name.upper() == "OFFSET.TXT"]
    need(len(files) == 1, "there isn't one OFFSET.TXT")
    text = files[0].read_bytes().decode("ascii")
    print(text.replace("\r\n", "\n"))
    need(text.endswith("\r\nend\r\n"), "OFFSET.TXT has no end")
    for line in ("error after the drawing: 0000", "error after the reading: 0000"):
        need(f"\r\n{line}\r\n" in text, f"not {line!r}")
    need("\r\nswapped: 1\r\n" in text, "SwapBuffers failed")
    need(re.search(r"\r\nformat \d+: flags \w+, color \d+, depth 16, stencil \d+\r\n", text),
         "the depth buffer doesn't have 16 bits")
    screen = re.match(r"screen (\d+)x(\d+), ", text)
    need(screen, "the size of the screen isn't there")
    read = {}
    for found in re.finditer(r"cell (\d+) pixel (\d+),(\d+) color (\w{6})\r\n", text):
        cell, x, y = (int(found[n]) for n in (1, 2, 3))
        read[cell] = ((x, y), tuple(bytes.fromhex(found[4])))
    need(len(read) == 2 * len(rows.ROWS), "not every cell's colour is there")
    return read, (int(screen[1]), int(screen[2]))


def check(run, build):
    from PIL import Image

    result = json.loads((run / "result.json").read_text("utf-8"))
    need((run / "finished.json").is_file(), "there is no finished.json")
    need(result["status"] == "complete", f"the run is {result['status']}")
    need(len(result["stops"]) == 2, "there aren't two stops")
    pictures, wrong = [], []
    for stop in result["stops"]:
        answers = json.loads((run / stop["answers"]).read_text("utf-8"))
        card = answers["/api/status"]["video"]["toadforce"]
        draws = answers["/api/win32/ddraw"]["gl_draws"]
        host = card["host"]
        print(f"{stop['planned_ms']} ms: {card['renderer']}, declined {host['declined_draws']}, "
              f"the host's counts {host['counts']}, gl_draws {draws}")
        need(card["renderer"] == "OpenGL", "the renderer isn't OpenGL")
        need(host["counts"] and host["counts"]["runs"] > 0, "the host drew nothing")
        need(host["declined_draws"] == 0, "the host declined a draw")
        need(draws["refused"] == 0, "a batch wasn't drawn")
        if build == "main":
            need("offset" not in draws, "main has no such count, so this isn't main")
        else:
            need("offset" in draws, "the branch has this count, so this isn't the branch")
            if draws["offset"] != PAST:
                wrong.append(f"{stop['planned_ms']} ms: offset {draws['offset']}, not {PAST}")
        with Image.open(run / stop["shot"]) as image:
            pictures.append(image.convert("RGB"))
    need(pictures[0].size == pictures[1].size, "the pictures' sizes differ")
    need(pictures[0].tobytes() == pictures[1].tobytes(), "the two pictures differ")

    read, screen = text_of(run)
    picture = pictures[0]
    need(picture.size == screen, f"the picture is {picture.size} and the screen {screen}")
    expected = rows.expected()
    for number, (row, (windows, depths, colours)) in enumerate(zip(rows.ROWS, expected), 1):
        for side, name in enumerate("AB"):
            cell = 2 * (number - 1) + side
            x = cell % ACROSS * CELL + row[7][0]
            y = cell // ACROSS * CELL + row[7][1]
            need(read[cell][0] == (x, y), f"cell {cell}: the program read another pixel")
            shown = picture.getpixel((x, HEIGHT - 1 - y))
            need(read[cell][1] == shown,
                 f"cell {cell}: {read[cell][1]} read back, but {shown} in the picture")
            got, want = COLOURS.get(shown, str(shown)), colours[build][side]
            verdict = "as expected" if got == want else "NOT AS EXPECTED"
            print(f"row {number} {name}, {row[0]}: {got}, expected {want}, "
                  f"range {windows[side]}, depth {depths[build]}: {verdict}")
            if got != want:
                wrong.append(f"row {number} {name}: {got}, not {want}")
    print("\n".join(wrong) if wrong else "every cell and count is as expected")
    return 1 if wrong else 0


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[2] not in ("main", "branch"):
        sys.exit(2)
    try:
        code = check(pathlib.Path(sys.argv[1]), sys.argv[2])
    except NoResult as error:
        print(f"the run doesn't count: {error}")
        code = 2
    except Exception:
        traceback.print_exc(file=sys.stdout)
        code = 2
    sys.exit(code)

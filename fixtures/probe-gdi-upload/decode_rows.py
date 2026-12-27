"""decode_rows.py ROWS.txt: each case of rows.c's log as the DIB row each
bitmap row shows, top first: '.' untouched (white), '?' another colour."""
import sys


def row_of(kind, left, right):
    if left == 0xFFFFFF and right == 0xFFFFFF:
        return "."
    # COLORREFs: 0x00BBGGRR.
    lr, lg, lb = left & 255, (left >> 8) & 255, left >> 16
    if kind == "rle4":
        rr = right & 255
        if (lg, lb) == (0x11, 0x22) and (right >> 8 & 255, right >> 16) == (0x11, 0x22):
            return str(((lr - 2) // 16) + 16 * ((rr - 2) // 16))
        return "?"
    if (lg, lb) == (0x11, 0x22) and (lr - 2) % 4 == 0:
        r = (lr - 2) // 4
        g2 = (right >> 8) & 255
        if right & 255 == 0x33 and (g2 - 2) // 4 == r:
            return str(r)
        return f"{r}?"
    return "?"


def next_in_step(rows, i, j):
    """Whether rows[j + 1] goes on the run of numbers from rows[i] by the
    same step of one, up or down."""
    if not rows[j + 1].isdigit():
        return False
    step = int(rows[j + 1]) - int(rows[j])
    return abs(step) == 1 and (j == i or step == int(rows[i + 1]) - int(rows[i]))


def main():
    case = None
    for line in open(sys.argv[1]):
        line = line.strip()
        if " returned=" in line and " into " not in line:
            case = line
            kind = line.split()[0]
            left = None
        elif line.startswith("left:") and case:
            left = [int(v, 16) for v in line.split()[1:]]
        elif line.startswith("right:") and case:
            right = [int(v, 16) for v in line.split()[1:]]
            rows = [row_of(kind, a, b) for a, b in zip(left, right)]
            # Compress runs of consecutive rows.
            out, i = [], 0
            while i < len(rows):
                j = i
                if rows[i].isdigit():
                    while j + 1 < len(rows) and next_in_step(rows, i, j):
                        j += 1
                else:
                    while j + 1 < len(rows) and rows[j + 1] == rows[i]:
                        j += 1
                if i == j:
                    out.append(rows[i])
                elif rows[i].isdigit():
                    out.append(f"{rows[i]}..{rows[j]}")
                else:
                    out.append(f"{rows[i]}x{j - i + 1}")
                i = j + 1
            print(f"{case:70} | {' '.join(out)}")
            case = None
        elif " into " in line:
            print(line)


main()

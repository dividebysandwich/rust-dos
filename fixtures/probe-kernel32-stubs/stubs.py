"""List the functions a KERNEL32.DLL exports as its shared
not-implemented stub, `xor eax,eax; mov cl,n; jmp tail`, one a line:
name, ordinal and the stub's CL byte in hex. All of them jump to one
tail; the script says so, or lists the tails, at the end. Then, for the
lstr and Tls names issue 607 adds, the export at the same address.

    python -I stubs.py KERNEL32.DLL > results-<system>-static.txt
"""

import struct
import sys


def main(path):
    d = open(path, "rb").read()
    pe = struct.unpack_from("<I", d, 0x3C)[0]
    opt = pe + 24
    count = struct.unpack_from("<H", d, pe + 6)[0]
    first = opt + struct.unpack_from("<H", d, pe + 20)[0]
    sections = [struct.unpack_from("<8sIIII", d, first + 40 * i) for i in range(count)]

    def at(rva):
        for _, vsize, va, rsize, raw in sections:
            if va <= rva < va + max(vsize, rsize):
                return raw + rva - va
        return None

    exports = at(struct.unpack_from("<I", d, opt + 96)[0])
    base, functions, names, addresses, name_rvas, ordinals = struct.unpack_from(
        "<IIIIII", d, exports + 16
    )
    name_of = {}
    for i in range(names):
        rva = struct.unpack_from("<I", d, at(name_rvas) + 4 * i)[0]
        index = struct.unpack_from("<H", d, at(ordinals) + 2 * i)[0]
        start = at(rva)
        name_of[index] = d[start : d.index(b"\0", start)].decode()
    address = {}
    tails = set()
    lines = []
    for i in range(functions):
        rva = struct.unpack_from("<I", d, at(addresses) + 4 * i)[0]
        address.setdefault(rva, []).append(name_of.get(i, "-"))
        code = at(rva) if rva else None
        if code is None:
            continue
        b = d[code : code + 9]
        if b[:3] == b"\x33\xc0\xb1" and b[4] == 0xE9:
            tails.add(rva + 9 + struct.unpack_from("<i", b, 5)[0])
            lines.append((name_of.get(i, "-"), i + base, b[3]))
    for name, ordinal, cl in sorted(lines, key=lambda x: x[0].lower()):
        print("%s %d %02X" % (name, ordinal, cl))
    print("%d stubs, %s" % (len(lines), "one tail" if len(tails) == 1 else "%d tails" % len(tails)))
    aliases = ["lstrcat", "lstrcmp", "lstrcmpi", "lstrcpy", "lstrcpyn", "lstrlen"]
    for alias in aliases + ["TlsAllocInternal", "TlsFreeInternal"]:
        same = [n for names in address.values() if alias in names for n in names if n != alias]
        print("%s: at the address of %s" % (alias, ", ".join(same) or "nothing else"))


main(sys.argv[1])

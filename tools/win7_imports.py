"""Check that the Windows 7 build imports nothing Windows 7 lacks.

    python -I tools/win7_imports.py FILE...
    python -I tools/win7_imports.py --write FILE...
    python -I tools/win7_imports.py --toolchain FILE...

reads the import tables (the normal ones and the delay-loaded ones) of
the given executables and DLLs, and compares every function they import
from Windows with packaging/win7-imports.txt, the imports known to
exist on Windows 7. It prints each import that isn't on the list and
exits with 1 if there is one. A program that imports a function its
Windows doesn't have doesn't start at all ("The procedure entry point
... could not be located"), whichever code would call it.

An import the list lacks comes from a new dependency, a new version of
one, or a new call into Windows. Look the function up (Microsoft's page
for it gives "Minimum supported client"): if Windows 7 has it, add the
name as printed (dll!function) to the list in its sorted place, or run
--write over the files, which rewrites the list with every import they
have and keeps the entries they no longer use. --write leaves out what
packaging/windows-imports-toolchain.txt names, which Windows 7 lacks,
so running it over the regular build's files adds nothing the Windows 7
build must not import. CI stops before it uploads the package, so with
CI's build alone add the names by hand. If Windows 7 doesn't have it,
the Windows 7 build needs a way around it.

--toolchain is for the regular Windows build, which CI's tests build on
every pull request, where the Windows 7 build runs only on changes to
the build's configuration. That build's toolchain imports what Windows
7 lacks on purpose: Rust's standard library for that target takes
WaitOnAddress, ProcessPrng and the precise system time from Windows 8,
and the program uses the Visual C++ runtime's DLLs. Those are listed in
packaging/windows-imports-toolchain.txt (patterns, as fnmatch reads
them), and --toolchain accepts them too, so what is left is the
functions the program's own code and its dependencies call: a new
Windows 8 call there fails the tests' run, before it reaches the
Windows 7 build. The list accepts the functions it names whoever calls
them, so a direct call to one of those from the program's own code
passes here and fails only in the Windows 7 build. A new Rust release
whose standard library imports another function from later Windows
fails here too: when the Windows 7 build doesn't import it, it is the
toolchain's, and goes in packaging/windows-imports-toolchain.txt.

Standard library only, so CI runs it with the runner's Python.
"""

import fnmatch
import os
import struct
import sys

PACKAGING = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "packaging")
LIST = os.path.join(PACKAGING, "win7-imports.txt")
TOOLCHAIN = os.path.join(PACKAGING, "windows-imports-toolchain.txt")


class Pe:
    def __init__(self, path):
        with open(path, "rb") as f:
            self.data = f.read()
        if self.data[:2] != b"MZ":
            raise ValueError(f"{path}: not an executable")
        pe = struct.unpack_from("<I", self.data, 0x3C)[0]
        if self.data[pe : pe + 4] != b"PE\0\0":
            raise ValueError(f"{path}: no PE header")
        coff = pe + 4
        sections, opt_size = struct.unpack_from("<2xH12xH", self.data, coff)
        opt = coff + 20
        magic = struct.unpack_from("<H", self.data, opt)[0]
        self.wide = magic == 0x20B
        dirs = opt + (112 if self.wide else 96)
        self.dirs = [struct.unpack_from("<II", self.data, dirs + 8 * i) for i in range(16)]
        self.sections = []
        for i in range(sections):
            s = opt + opt_size + 40 * i
            vsize, va, rsize, raw = struct.unpack_from("<IIII", self.data, s + 8)
            self.sections.append((va, max(vsize, rsize), raw))

    def offset(self, rva):
        for va, size, raw in self.sections:
            if va <= rva < va + size:
                return raw + rva - va
        raise ValueError(f"RVA {rva:#x} in no section")

    def string(self, rva):
        at = self.offset(rva)
        return self.data[at : self.data.index(b"\0", at)].decode("ascii")

    def names(self, dll, table):
        """The functions one DLL's name table lists."""
        size, high = (8, 1 << 63) if self.wide else (4, 1 << 31)
        at = self.offset(table)
        while True:
            thunk = int.from_bytes(self.data[at : at + size], "little")
            if thunk == 0:
                return
            if thunk & high:
                yield f"{dll}!#{thunk & 0xFFFF}"
            else:
                yield f"{dll}!{self.string(thunk + 2)}"
            at += size

    def imports(self):
        rva, _ = self.dirs[1]
        if rva:
            at = self.offset(rva)
            while True:
                lookup, _, _, name, first = struct.unpack_from("<IIIII", self.data, at)
                if name == 0:
                    break
                yield from self.names(self.string(name).lower(), lookup or first)
                at += 20
        rva, _ = self.dirs[13]
        if rva:
            at = self.offset(rva)
            while True:
                fields = struct.unpack_from("<8I", self.data, at)
                name, table = fields[1], fields[4]
                if name == 0:
                    break
                yield from self.names(self.string(name).lower(), table)
                at += 32


def read_list(path=LIST):
    header, known = [], set()
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if line.startswith("#") or not line:
                if not known:
                    header.append(line)
            else:
                known.add(line)
    return header, known


def main(args):
    write = "--write" in args
    toolchain = "--toolchain" in args
    files = [a for a in args if a not in ("--write", "--toolchain")]
    if not files:
        print(__doc__)
        return 2
    # The DLLs the package ships beside the program (SDL3, mt32emu) are
    # among the files, and checked themselves: what they export isn't
    # Windows'.
    shipped = {os.path.basename(path).lower() for path in files}
    found = {}
    for path in files:
        for name in Pe(path).imports():
            if name.split("!")[0] not in shipped:
                found.setdefault(name, os.path.basename(path))
    header, known = read_list()
    patterns = read_list(TOOLCHAIN)[1]

    def from_toolchain(name):
        return any(fnmatch.fnmatchcase(name, p) for p in patterns)

    if write:
        # Never what the toolchain list names: Windows 7 lacks those, and
        # on the list they would let the Windows 7 build import them.
        added = {n for n in found.keys() - known if not from_toolchain(n)}
        with open(LIST, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(header) + "\n")
            f.write("".join(f"{name}\n" for name in sorted(known | added)))
        print(f"{len(added)} added to {os.path.normpath(LIST)}")
        for name in sorted(found.keys() - known - added):
            print(f"{found[name]}: {name} left out, as the toolchain's")
        return 0
    new = sorted(found.keys() - known)
    if toolchain:
        new = [n for n in new if not from_toolchain(n)]
    for name in new:
        print(f"{found[name]}: {name} is not on the list of Windows 7's imports")
    if new:
        print(f"Check each on Microsoft's documentation; see {__file__}.")
        return 1
    print(f"{len(found)} imports, all on the list")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

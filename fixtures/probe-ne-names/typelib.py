"""Write nresnew.tlb, a 16-bit type library: the one of rust-dos's
OLEAUT32 tests with its SYSKIND, after the help file's name and the help
context, changed from SYS_WIN32 to SYS_WIN16."""

import sys

with open("../../src/win32/oleaut32/testdata/rdtest-sltg.tlb", "rb") as f:
    library = bytearray(f.read())
at = library.index(b"rdtest.hlp") + 10 + 4
assert library[at : at + 2] == b"\1\0"
library[at] = 0
with open(sys.argv[1], "wb") as f:
    f.write(library)

#!/bin/sh
# Builds USER1630.EXE, USER1631.EXE and USER1640.EXE, one Win16 program
# marked as made for Windows 3.0, 3.10 and 4.0, with Open Watcom, in this
# folder. WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$ow/binnt:$PATH"
export WATCOM PATH
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ms -2 -wx -fe=USER16.EXE user16.c
python - <<'PY'
import struct
exe = bytearray(open("USER16.EXE", "rb").read())
ne = struct.unpack_from("<I", exe, 0x3C)[0]
for name, version in (("30", 0x0300), ("31", 0x030A), ("40", 0x0400)):
    struct.pack_into("<H", exe, ne + 0x3E, version)
    open("USER16%s.EXE" % name, "wb").write(exe)
PY
rm -f ./USER16.EXE ./user16.obj

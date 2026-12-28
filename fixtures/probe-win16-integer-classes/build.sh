#!/bin/sh
# Build the same Win16 probe for Windows 3.0 and Windows 3.10.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=CLASS30.EXE class.c
python - <<'PY'
from pathlib import Path
import struct

probe = bytearray(Path("CLASS30.EXE").read_bytes())
header = struct.unpack_from("<I", probe, 0x3C)[0]
assert probe[header:header + 2] == b"NE"
assert struct.unpack_from("<H", probe, header + 0x3E) == (0x0300,)
struct.pack_into("<H", probe, header + 0x3E, 0x030A)
Path("CLASS31.EXE").write_bytes(probe)
PY

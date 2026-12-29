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
wcl -q -bd -bt=windows -l=windows_dll -mm -zu -wx -fe=OWNER.DLL owner.c
wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -dEXTRA \
    -fe=CLSEXTRA.EXE class.c
wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 \
    -fe=CLSSCOPE.EXE scope.c
wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 \
    -fe=CLSSYS.EXE system.c
python - <<'PY'
from pathlib import Path
import struct

for source, target in [("CLASS30.EXE", "CLASS31.EXE"),
                       ("CLSEXTRA.EXE", "CLSEXTRA.EXE"),
                       ("CLSSCOPE.EXE", "CLSSCOPE.EXE"),
                       ("CLSSYS.EXE", "CLSSYS.EXE")]:
    probe = bytearray(Path(source).read_bytes())
    header = struct.unpack_from("<I", probe, 0x3C)[0]
    assert probe[header:header + 2] == b"NE"
    assert struct.unpack_from("<H", probe, header + 0x3E) == (0x0300,)
    struct.pack_into("<H", probe, header + 0x3E, 0x030A)
    Path(target).write_bytes(probe)
PY

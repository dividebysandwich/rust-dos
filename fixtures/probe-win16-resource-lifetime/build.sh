#!/usr/bin/env bash
# Open Watcom Win16 build from WSL. WATCOM points to its installation.
set -euo pipefail
cd "$(dirname "$0")"
: "${WATCOM:?Open Watcom installation folder}"
export PATH="$WATCOM/binl64:$PATH"
export INCLUDE="$WATCOM/h:$WATCOM/h/win"
printf 'A resource\n' >data.bin
wcl -q -bt=windows -ml -zW -l=windows -fe=RESFREE.EXE resource.c
wrc -q -31 -bt=windows resource.rc RESFREE.EXE
wcl -q -bt=windows -ml -zW -l=windows -fe=RESHEAP.EXE heap.c
wrc -q -31 -bt=windows heap.rc RESHEAP.EXE
python3 -I - <<'PY'
import struct
from pathlib import Path

path = Path("RESFREE.EXE")
image = bytearray(path.read_bytes())
def word(at):
    return struct.unpack_from("<H", image, at)[0]

ne = struct.unpack_from("<I", image, 0x3c)[0]
at = ne + word(ne + 0x24) + 2
while kind := word(at):
    count = word(at + 2)
    at += 8
    for _ in range(count):
        if kind == 0x800a and word(at + 6) == 0x8004:
            struct.pack_into("<H", image, at + 4, 0x0c30)
        at += 12
path.write_bytes(image)
PY

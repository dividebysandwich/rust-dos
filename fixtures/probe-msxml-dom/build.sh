#!/bin/sh
# Builds MSXPROBE.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder. -ei makes enums int-sized, as in the SDK's headers
# (DOMNodeType), where Open Watcom's default makes them as small as
# their values allow.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./msxprobe.obj ./MSXPROBE.EXE
wcl386 -q -bt=nt -l=nt -ox -ei -fe=MSXPROBE.EXE msxprobe.c ole32.lib oleaut32.lib uuid.lib \
    advapi32.lib || exit 1
# .gitignore doesn't cover the object file.
rm -f ./msxprobe.obj
ls -l MSXPROBE.EXE

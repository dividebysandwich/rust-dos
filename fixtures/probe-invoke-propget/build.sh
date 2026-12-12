#!/bin/sh
# Builds PROPGET.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder. -ei makes enums int-sized, as in the SDK's
# structures (FUNCDESC's FUNCKIND), where Open Watcom's default
# makes them as small as their values allow.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./propget.obj ./PROPGET.EXE
wcl386 -q -bt=nt -l=nt -ox -ei -fe=PROPGET.EXE propget.c ole32.lib oleaut32.lib uuid.lib || exit 1
# .gitignore doesn't cover the object file.
rm -f ./propget.obj
ls -l PROPGET.EXE

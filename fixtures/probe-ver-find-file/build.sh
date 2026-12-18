#!/bin/sh
# Build the Windows 98 SE probe from this folder with Open Watcom 2.0.
set -eu
ow=$(cygpath -u "$WATCOM")
export WATCOM="$(cygpath -w "$ow")"
export PATH="$ow/binnt:$PATH"
export INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
wcl386 -bt=nt -l=nt_win -zq -w4 -we -fe=VFP.EXE findfile.c version.lib
wcl386 -bt=nt -l=nt_win -zq -w4 -we -fe=VFPPATH.EXE paths.c version.lib
export INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
wcl -bt=windows -l=windows -zq -w4 -we -fe=VFP16.EXE find16.c ver.lib

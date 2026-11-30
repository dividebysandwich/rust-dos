#!/bin/sh
# Builds AVIPRB.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder. A compile: run it only as a build step.
set -e
WATCOM=$(cygpath -u "$WATCOM")
export PATH="$WATCOM/binnt64:$PATH" INCLUDE="$(cygpath -w "$WATCOM/h");$(cygpath -w "$WATCOM/h/nt")"
export WATCOM="$(cygpath -w "$WATCOM")"
# A normal program with the C library: no -bd (whose objects need
# __DLLstart_), no -zl and no nodefaultlibs.
wcc386 -bt=nt -zq -w3 -s -fo=aviprb.obj aviprb.c
wlink option quiet system nt_win name AVIPRB.EXE file aviprb.obj library kernel32,version
ls -l AVIPRB.EXE

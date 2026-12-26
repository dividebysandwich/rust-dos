#!/bin/sh
# Builds HASHDLL.DLL and HASHPRB.EXE with Open Watcom, in this folder,
# then marks both for Windows 3.10. WATCOM has the compiler's folder. A
# compile: run it only as a build step.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE

# Old outputs go first, so none can pass for a new one.
rm -f ./hashdll.obj ./hashprb.obj ./HASHDLL.DLL ./HASHPRB.EXE
wcc -q -bt=windows -bd -ml -zu -zW -s hashdll.c || exit 1
wlink option quiet system windows_dll name HASHDLL.DLL file hashdll.obj \
  option modname=HASHDLL anonymousexport ANON6.6 export NAMED7.7 || exit 1
wcl -q -bt=windows -ml -zW -l=windows -fe=HASHPRB.EXE hashprb.c || exit 1
wrc -q -31 -t HASHDLL.DLL || exit 1
wrc -q -31 -t HASHPRB.EXE || exit 1
ls -l HASHDLL.DLL HASHPRB.EXE

#!/bin/sh
# Builds STKPRB.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10. WATCOM has the compiler's folder. A compile: run it only
# as a build step.
#
# -s leaves out stack checks, so no compiler code looks at the stack's
# bounds. The stack is 8192 bytes (-k8192). The assembler is given no
# memory model, because stkrec.asm names its own segments.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE

# Old outputs go first, so none can pass for a new one.
rm -f ./stkrec.obj ./stkprb.obj ./STKPRB.EXE
wasm -q -fo=stkrec.obj stkrec.asm
code=$?
echo "== stkrec.asm assembled: exit code $code"
[ "$code" -eq 0 ] || exit 1
ls -l stkrec.obj || exit 1
wcl -q -bt=windows -ml -zW -s -k8192 -l=windows -fe=STKPRB.EXE stkprb.c stkrec.obj
code=$?
echo "== STKPRB.EXE compiled and linked: exit code $code"
[ "$code" -eq 0 ] || exit 1
ls -l STKPRB.EXE || exit 1
wrc -q -31 -t STKPRB.EXE
code=$?
echo "== STKPRB.EXE marked for 3.1: exit code $code"
[ "$code" -eq 0 ] || exit 1
ls -l STKPRB.EXE || exit 1

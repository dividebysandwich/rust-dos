#!/bin/sh
# Runs FOPEN.EXE in 86Box, one system after another:
#   run86.sh MSDOS710_IMAGE MSDOS622_IMAGE OUT_FOLDER
# RUST_DOS_86BOX is 86Box's program. guest_probe.py copies the images, so
# they stay as they are.
set -e
here=$(cd "$(dirname "$0")" && pwd)
command -v cygpath >/dev/null && here=$(cygpath -m "$here")
mkdir -p "$3"
printf 'DEVICE=C:\\WINDOWS\\HIMEM.SYS\r\nDOS=HIGH\r\nFILES=30\r\n' >"$3/config.sys"
printf '@ECHO OFF\r\n' >"$3/plain.bat"
printf '@ECHO OFF\r\nC:\\DOS\\SHARE.EXE\r\n' >"$3/share.bat"
one() {
    name=$1 image=$2 out=$3
    shift 3
    python "$here/../../tools/guest_probe.py" --kind dos --image "$image" \
        --put "$here/FOPEN.EXE=C:\PRB\FOPEN.EXE" "$@" \
        --run 'C:\PRB\FOPEN.EXE' --log 'C:\PRB\PRB.TXT' --done done \
        --timeout 400 --work "$out/work-$name" --shot "$out/$name.png" \
        --out "$out/results-$name-86box.txt"
}
one msdos710 "$1" "$3"
one msdos622 "$2" "$3" --put "$3/config.sys=C:\CONFIG.SYS" \
    --put "$3/plain.bat=C:\AUTOEXEC.BAT"
one msdos622-share "$2" "$3" --put "$3/config.sys=C:\CONFIG.SYS" \
    --put "$3/share.bat=C:\AUTOEXEC.BAT"

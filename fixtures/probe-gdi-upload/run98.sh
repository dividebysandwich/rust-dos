#!/usr/bin/env bash
# run98.sh NAME EXE BITS [guest_probe.py options...]: runs the probe
# EXE.EXE (CAL32, CALX32, MONO32 and the others) on a Windows 98 SE
# image on guest_probe.py's standard machine, a Pentium II 350 with a
# ViRGE, after DEPTH<BITS>.EXE set the desktop to BITS bits a pixel.
# IMAGE is the image, PROBE_LOG the probe's log (CAL.LOG unless set),
# and 86Box comes from RUST_DOS_86BOX. The log goes to results/NAME.txt.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
name=$1 exe=$2 bpp=$3; shift 3
: "${IMAGE:?Set IMAGE to a Windows 98 SE disk image}"
mkdir -p "$here/results"
python3 "$repo/tools/guest_probe.py" --kind windows --image "$IMAGE" \
    --put "$here/$exe.EXE=C:\\CAL.EXE" \
    --put "$here/DEPTH$bpp.EXE=C:\\DEPTH.EXE" \
    --run 'C:\DEPTH.EXE' --log "C:\\${PROBE_LOG:-CAL.LOG}" --done done \
    --timeout "${TIMEOUT:-2400}" \
    --work "$here/work-$name" --out "$here/results/$name.txt" "$@"

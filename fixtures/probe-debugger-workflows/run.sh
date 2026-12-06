#!/usr/bin/env bash
set -euo pipefail
umask 077

# The output directory is private: the Doom runner copies DOOM.EXE/DOOM.WAD.
: "${BENCH_RUST_BIN:?set BENCH_RUST_BIN to rust-dos 1.9.5}"
: "${BENCH_DOSBOX_BIN:?set BENCH_DOSBOX_BIN to the fDisBull DOSBox-X agent}"
: "${BENCH_FDISBULL_SITE:?set BENCH_FDISBULL_SITE to fdisbull site-packages or source root}"
: "${BENCH_DOOM_DIR:?set BENCH_DOOM_DIR to a private GOG Doom DOS directory}"
: "${BENCH_PRIVATE_OUT:?set BENCH_PRIVATE_OUT to a NEW private output directory}"

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd -P)"
out="$(python3 -c 'import pathlib,sys; print(pathlib.Path(sys.argv[1]).resolve())' "$BENCH_PRIVATE_OUT")"
: "${BENCH_RUN_LOCK:=$repo/tools/run-lock.sh}"
if [ ! -f "$BENCH_RUN_LOCK" ]; then
  echo "Exclusive run lock unavailable: $BENCH_RUN_LOCK" >&2
  exit 2
fi
case "$out" in
  "$repo"|"$repo"/*)
    echo 'BENCH_PRIVATE_OUT must be outside the repository' >&2
    exit 2 ;;
esac
case "$out" in
  /Volumes/*)
    component="${out#/Volumes/}"
    volume="/Volumes/${component%%/*}"
    if [ ! -d "$volume" ] ||
       [ "$(stat -f %d "$volume")" = "$(stat -f %d /Volumes)" ]; then
      echo "External destination is not mounted: $volume" >&2
      exit 2
    fi ;;
esac
if [ -e "$out" ]; then
  echo "Output already exists; choose a new path: $out" >&2
  exit 2
fi
mkdir -p "$out/tmp"
mkdir -p "$out/fixtures"
export TMPDIR="$out/tmp"
export PYTHONPATH="$BENCH_FDISBULL_SITE${PYTHONPATH:+:$PYTHONPATH}"

# Build the two authored COM fixtures into private output; no binary
# program or compiled build is kept in this repository.
nasm -f bin -DOUTER=10000 -o "$out/fixtures/B100.COM" \
  "$here/fixtures/BENCH.ASM"
nasm -f bin -o "$out/fixtures/GFX.COM" "$here/fixtures/GFX.ASM"
python3 - "$out/fixtures/B100.COM" "$out/fixtures/GFX.COM" <<'PY'
import hashlib
import pathlib
import sys

expected = (
    "8d58ff9805ea5dcaa1c6acf7b09f886cc9a721929487e42839014bb4e923391a",
    "5f3a5f4e1ab152b454203c347599bc35932a7bd2e5bb4afc0c21e1288581d7e8",
)
for path, digest in zip(sys.argv[1:], expected, strict=True):
    actual = hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()
    if actual != digest:
        raise SystemExit(f"Fixture build differs: {path}: {actual}")
PY

sdl_lib_dir="$(pkg-config --variable=libdir sdl2)"
clang -dynamiclib -O2 \
  -o "$out/libheadless_coreaudio.dylib" \
  "$here/scripts/headless_coreaudio_interpose.c" \
  -L"$sdl_lib_dir" -lSDL2 -Wl,-rpath,"$sdl_lib_dir"
export BENCH_AUDIO_SHIM="$out/libheadless_coreaudio.dylib"

measure() {
  local label="$1"
  shift
  bash "$BENCH_RUN_LOCK" measure "ds-repro-$label" 600 -- "$@"
}

measure spin python3 -B "$here/scripts/ds_repro_spin.py" \
  --rust "$BENCH_RUST_BIN" --dosbox "$BENCH_DOSBOX_BIN" \
  --output "$out/spin" --rounds 3 --inspection-steps 32 --guest-ms 5000

measure b100 python3 -B "$here/scripts/ds_repro_cpu.py" \
  --rust "$BENCH_RUST_BIN" --dosbox "$BENCH_DOSBOX_BIN" \
  --shim "$BENCH_AUDIO_SHIM" --fixture "$out/fixtures/B100.COM" \
  --out "$out/b100" --rounds 5

measure doom python3 -B "$here/scripts/ds_repro_doom.py" \
  --rust "$BENCH_RUST_BIN" --dosbox "$BENCH_DOSBOX_BIN" \
  --shim "$BENCH_AUDIO_SHIM" --game-dir "$BENCH_DOOM_DIR" \
  --out "$out/doom" --rounds 3

measure gfx python3 -B "$here/scripts/ds_repro_gfx.py" \
  --rust "$BENCH_RUST_BIN" --dosbox "$BENCH_DOSBOX_BIN" \
  --shim "$BENCH_AUDIO_SHIM" --fixture "$out/fixtures/GFX.COM" \
  --out "$out/gfx" --rounds 3 --shots 5

# Separate RSS run: memory sampling can perturb timing.
measure rss python3 -B "$here/scripts/ds_repro_cpu.py" \
  --rust "$BENCH_RUST_BIN" --dosbox "$BENCH_DOSBOX_BIN" \
  --shim "$BENCH_AUDIO_SHIM" --fixture "$out/fixtures/B100.COM" \
  --out "$out/b100-rss" --rounds 3 --sample-rss

echo "Private raw results: $out"

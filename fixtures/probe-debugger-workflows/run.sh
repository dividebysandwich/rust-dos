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

# Keep the wrapper alive until its command has reaped its children, also
# when cancellation targets this outer script rather than the wrapper.
active_lock=
starting_lock=0
cancel_signal=0
cancel() {
  cancel_signal="$1"
  [ "$starting_lock" = 0 ] || return
  trap '' HUP INT TERM
  if [ -n "$active_lock" ]; then
    kill -TERM "$active_lock" 2>/dev/null || :
    wait "$active_lock" || :
  fi
  exit "$((128 + cancel_signal))"
}
trap 'cancel 1' HUP
trap 'cancel 2' INT
trap 'cancel 15' TERM

run_locked() {
  local result=0
  starting_lock=1
  bash "$BENCH_RUN_LOCK" "$@" &
  active_lock=$!
  starting_lock=0
  [ "$cancel_signal" = 0 ] || cancel "$cancel_signal"
  wait "$active_lock" || result=$?
  active_lock=
  return "$result"
}

# Compilation takes a shared hold; measurements take exclusive holds.
run_locked heavy "ds-repro-prepare-$$" 600 -- \
  python3 -B "$here/scripts/prepare.py" --root "$here" --out "$out"
export BENCH_AUDIO_SHIM="$out/libheadless_coreaudio.dylib"

measure() {
  local label="$1"
  shift
  run_locked measure "ds-repro-$label-$$" 600 -- "$@"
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

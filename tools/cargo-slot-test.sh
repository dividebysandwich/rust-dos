#!/usr/bin/env bash
# Tests tools/cargo-slot.sh against slot directories of its own.
#
#   bash tools/cargo-slot-test.sh [SCRATCH_DIR]
#
# SCRATCH_DIR defaults to a new folder under TMPDIR. Exits 1 if a check
# failed. It takes a few seconds.

set -u
here=$(cd "$(dirname "$0")" && pwd)
if [ $# -ge 1 ]; then
    base=$1
    made_base=""
else
    base=$(mktemp -d)
    made_base=$base
fi
work=$base/cargo-slot-test.$$
mkdir -p "$work"
cd "$work" || exit 1

export CARGO_SLOT_FAST="$work/fast/slot1 $work/fast/slot2"
export CARGO_SLOT_SLOW="$work/slow/slot1"
export CARGO_SLOT_LOG=$work/cargo-slot.log
export CARGO_SLOT_STALE_HOURS=8
export CARGO_SLOT_MIN_FREE_GB=0
F1=$work/fast/slot1
F2=$work/fast/slot2
S1=$work/slow/slot1

passed=0
failed=0
cs() { sh "$here/cargo-slot.sh" "$@"; }

ok() {
    passed=$((passed + 1))
    echo "ok: $1"
}

bad() {
    failed=$((failed + 1))
    echo "FAILED: $1"
}

check() { # NAME CONDITION
    if eval "$2"; then ok "$1"; else bad "$1 [$2]"; fi
}

reset() {
    rm -rf "$work/fast" "$work/slow" "$CARGO_SLOT_LOG"
    mkdir -p "$work/fast" "$work/slow"
}

# A slot with a profile directory in it, as a build leaves it.
make_slot() {
    mkdir -p "$1/debug/deps"
    touch "$1/debug/deps/rust_dos.rlib"
}

# Claims slot $1 for task $2 at time $3 (a date -d string), as an
# earlier claim would have.
old_claim() {
    mkdir -p "$1.lock"
    echo "$2 $(date -u -d "$3" +%Y-%m-%dT%H:%M:%SZ)" >"$1.lock/owner"
}

# Sets every modification time that last_use reads in slot $1 to $2.
age_slot() {
    find "$1" -maxdepth 2 -exec touch -d "$2" {} +
}

reset
make_slot "$F1"
make_slot "$F2"
out=$(cs claim t1)
check "claim takes a free fast slot that exists" '[ "$out" = "$F1" ]'
check "the owner file names the task" 'grep -q "^t1 " "$F1.lock/owner"'
out=$(cs claim t2)
check "the next claim takes the next fast slot" '[ "$out" = "$F2" ]'

reset
out=$(cs claim t1)
check "claim creates a fast slot while there is room" '[ "$out" = "$F1" ] && [ -d "$F1" ]'
out=$(CARGO_SLOT_MIN_FREE_GB=999999999 cs claim t2)
check "claim skips a new fast slot when its drive is short of space" '[ "$out" = "$S1" ]'

reset
make_slot "$F1"
make_slot "$F2"
old_claim "$F1" gone1 "3 days ago"
age_slot "$F1" "2 days ago"
old_claim "$F2" gone2 "2 days ago"
age_slot "$F2" "2 days ago"
out=$(cs claim new 2>err.txt)
check "a claim takes over the oldest stale fast slot" '[ "$out" = "$F1" ]'
check "the owner file shows the takeover" \
    'grep -q "^new .*(took over from stale claim: gone1 " "$F1.lock/owner"'
check "the takeover is logged" 'grep -q " new took $F1 from stale claim: gone1 " "$CARGO_SLOT_LOG"'
check "the takeover is reported on stderr" 'grep -q "took over $F1" err.txt'
check "no stale lock directory is left" '[ -z "$(ls -d "$F1".lock.stale.* 2>/dev/null)" ]'
out=$(cs claim next 2>/dev/null)
check "a slot just taken over is not taken again" '[ "$out" = "$F2" ]'

reset
make_slot "$F1"
make_slot "$F2"
old_claim "$F1" busy1 "3 days ago"
old_claim "$F2" busy2 "3 days ago"
age_slot "$F2" "2 days ago"
out=$(cs claim new 2>/dev/null)
check "an old claim with a recent write is not taken" '[ "$out" != "$F1" ]'
check "and its owner file is unchanged" 'grep -q "^busy1 " "$F1.lock/owner"'
check "the slot with both old is taken instead" '[ "$out" = "$F2" ]'

reset
make_slot "$F1"
make_slot "$F2"
old_claim "$F1" recent "1 hour ago"
age_slot "$F1" "2 days ago"
old_claim "$F2" busy "3 days ago"
out=$(cs claim new 2>/dev/null)
check "with no stale fast slot a claim takes a slow slot" '[ "$out" = "$S1" ]'
check "the fast owners are unchanged" \
    'grep -q "^recent " "$F1.lock/owner" && grep -q "^busy " "$F2.lock/owner"'
check "nothing is logged" '[ ! -e "$CARGO_SLOT_LOG" ]'
cs claim more 2>err.txt >/dev/null
check "claim exits 1 when every slot is taken" \
    '[ $? -eq 1 ] && grep -q "every slot is taken" err.txt'

reset
make_slot "$F1"
make_slot "$F2"
old_claim "$F1" gone "3 days ago"
age_slot "$F1" "2 days ago"
old_claim "$F2" busy "1 hour ago"
CARGO_SLOT_STALE_HOURS=100 cs claim new >/dev/null 2>&1
check "CARGO_SLOT_STALE_HOURS moves the limit" 'grep -q "^gone " "$F1.lock/owner"'

reset
make_slot "$F1"
cs claim t1 >/dev/null
cs release "$F1"
check "release frees the slot" '[ ! -e "$F1.lock" ] && [ -e "$F1/debug/deps/rust_dos.rlib" ]'
out=$(cs claim t2)
check "a released slot can be claimed again" '[ "$out" = "$F1" ]'
cs release "$F1" t1 2>err.txt
check "release with another task's name is refused" \
    '[ $? -eq 1 ] && grep -q "^t2 " "$F1.lock/owner" && grep -q "held by t2" err.txt'
cs release "$F1" t2
check "release with the holder's name frees the slot" '[ $? -eq 0 ] && [ ! -e "$F1.lock" ]'

reset
make_slot "$F1"
old_claim "$F1" held "3 hours ago"
age_slot "$F1" "2026-01-02 03:04 UTC"
cs list >list.txt
check "list shows the holder and the last use" \
    'grep -qx "$F1  held by held .*, last used 2026-01-02T03:04Z" list.txt'
check "list shows a slot not created yet" 'grep -qx "$F2  free (not created yet)" list.txt'
make_slot "$S1"
cs list >list.txt
check "list shows a free slot" 'grep -qx "$S1  free" list.txt'

reset
cs claim 2>/dev/null
check "claim without a task exits 2" '[ $? -eq 2 ]'
cs nonsense 2>/dev/null
check "an unknown command exits 2" '[ $? -eq 2 ]'

reset
make_slot "$F1"
make_slot "$F2"
mkdir "$F1.lock"
touch -d "2 days ago" "$F1.lock"
age_slot "$F1" "2 days ago"
mkdir "$F2.lock"
age_slot "$F2" "2 days ago"
cs list >list.txt
check "list shows a claim with no owner file as held" \
    'grep -q "^$F1  held by a claim with no owner file, last used " list.txt'
out=$(cs claim new 2>/dev/null)
check "an old claim with no owner file is taken over" '[ "$out" = "$F1" ]'
out=$(cs claim next 2>/dev/null)
check "a new claim with no owner file is not taken over" '[ "$out" = "$S1" ]'

reset
cs claim "two words" >/dev/null 2>&1
check "claim with a space in the task exits 2" '[ $? -eq 2 ] && [ ! -e "$F1.lock" ]'

reset
make_slot "$F1"
cs claim t1 >/dev/null
cs release "$F1/"
check "release takes a path with a trailing slash" '[ $? -eq 0 ] && [ ! -e "$F1.lock" ]'
cs release "$F1" 2>err.txt
check "release of a slot with no claim exits 1" \
    '[ $? -eq 1 ] && grep -q "has no claim" err.txt'

cd / || exit 1
rm -rf "$work"
[ -z "$made_base" ] || rmdir "$made_base"
echo "$passed passed, $failed failed on $(uname -s)"
[ "$failed" -eq 0 ]

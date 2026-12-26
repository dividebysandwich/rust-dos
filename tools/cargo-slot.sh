#!/bin/sh
# Reusable cargo target directories (slots) for rust-dos worktrees on a
# machine where several agents build at once. Needs GNU find, date and
# df, as Git Bash on Windows and Linux have.
#
#   sh tools/cargo-slot.sh claim TASK           claim a slot, print it
#   sh tools/cargo-slot.sh release PATH [TASK]  give it back, files kept
#   sh tools/cargo-slot.sh list                 slots, holders, last use
#
# A slot keeps its compiled dependencies between tasks, so a task that
# claims one rebuilds only the workspace's crates. One task holds a slot
# at a time: builds that share a target directory wait on each other and
# overwrite each other's binaries. Pass the printed path as
# CARGO_TARGET_DIR to every cargo command, and follow AGENTS.md's touch
# and `cargo -v` checks, since the slot's last user was another worktree.
#
# Fast slots (an SSD) come first and slow ones (an HDD) only when the
# fast ones are taken or the fast drive is short of space. A claim takes
# a fast slot that exists, else creates the next fast slot while its
# drive has CARGO_SLOT_MIN_FREE_GB free, else takes over a stale fast
# claim (below), else takes a slow slot. It exits with 1 when every slot
# is taken. A claim is a directory PATH.lock next to the slot (mkdir is
# atomic), with an owner file that holds the task's name and the claim
# time in UTC.
#
# Stale claims. A task that ends without `release` keeps its slot. Such
# claims once held every fast slot for days, and new builds went to the
# slow drive. So when no fast slot is free, a claim takes over the fast
# slot with the oldest claim among those whose claim and last write are
# both older than CARGO_SLOT_STALE_HOURS. The last write is the newest
# modification time in the slot, its profile directories and their
# direct entries (find -maxdepth 2), which every build changes. The
# takeover is noted in the owner file and in CARGO_SLOT_LOG. A task that
# comes back to a slot taken from it finds the other task's crates
# there, which AGENTS.md's checks catch when it runs cargo again. They
# don't catch a program it built before and runs straight from the
# slot, which the new holder's builds overwrite, so a task copies such a
# program out of the slot. `release PATH TASK` gives the slot back only
# while TASK holds it, so that task can't free the claim of the one that
# took over.
#
# Settings, with this machine's defaults:
#
#   CARGO_SLOT_FAST         fast slots, separated by spaces
#                           (C:/cargo-targets/rust-dos-slot1 to slot6)
#   CARGO_SLOT_SLOW         slow slots
#                           (D:/cargo-targets/rust-dos-slot4 to slot6)
#   CARGO_SLOT_LOG          takeover log (D:/cargo-targets/cargo-slot.log)
#   CARGO_SLOT_STALE_HOURS  hours before a claim is stale (8)
#   CARGO_SLOT_MIN_FREE_GB  free space a new fast slot needs (20)
#
# docs/cargo-targets.md, "Target slots", says more.

set -e

FAST=${CARGO_SLOT_FAST:-"C:/cargo-targets/rust-dos-slot1
C:/cargo-targets/rust-dos-slot2 C:/cargo-targets/rust-dos-slot3
C:/cargo-targets/rust-dos-slot4 C:/cargo-targets/rust-dos-slot5
C:/cargo-targets/rust-dos-slot6"}
SLOW=${CARGO_SLOT_SLOW:-"D:/cargo-targets/rust-dos-slot4
D:/cargo-targets/rust-dos-slot5 D:/cargo-targets/rust-dos-slot6"}
LOG=${CARGO_SLOT_LOG:-D:/cargo-targets/cargo-slot.log}
STALE_HOURS=${CARGO_SLOT_STALE_HOURS:-8}
MIN_FREE_GB=${CARGO_SLOT_MIN_FREE_GB:-20}

now_utc() {
    date -u +%Y-%m-%dT%H:%M:%SZ
}

# Seconds since the epoch of the newest write to slot $1 (the slot, its
# profile directories and their direct entries such as deps and
# .fingerprint), or 0 when it doesn't exist.
last_use() {
    [ -d "$1" ] || {
        echo 0
        return
    }
    find "$1" -maxdepth 2 -printf '%T@\n' 2>/dev/null | sort -n | tail -1 | cut -d. -f1
}

# Seconds since the epoch of the claim in lock directory $1: the time in
# its owner file, else the directory's own modification time (a claim
# that died before it wrote its owner file), or 0 when there is none.
claim_time() {
    t=$(cut -d' ' -f2 "$1/owner" 2>/dev/null) || t=""
    if [ -n "$t" ] && date -u -d "$t" +%s 2>/dev/null; then
        return
    fi
    t=$(find "$1" -maxdepth 0 -printf '%T@\n' 2>/dev/null | cut -d. -f1) || t=""
    echo "${t:-0}"
}

# Free gigabytes on the drive of the fast slots: df on the nearest
# directory that exists above the first one.
fast_free_gb() {
    for d in $FAST; do
        break
    done
    while [ ! -d "$d" ]; do
        p=$(dirname "$d")
        [ "$p" != "$d" ] || break
        d=$p
    done
    df -BG --output=avail "$d" | tail -1 | tr -dc 0-9
}

# Take slot $1 for task $2 if nobody holds it; print it and exit.
take() {
    mkdir -p "$(dirname "$1")"
    if mkdir "$1.lock" 2>/dev/null; then
        echo "$2 $(now_utc)" >"$1.lock/owner"
        mkdir -p "$1"
        echo "$1"
        exit 0
    fi
}

# The fast slot with the oldest stale claim, or nothing.
stale_slot() {
    now=$(date -u +%s)
    limit=$((STALE_HOURS * 3600))
    best=""
    best_t=$now
    for s in $FAST; do
        [ -d "$s.lock" ] || continue
        u=$(last_use "$s")
        c=$(claim_time "$s.lock")
        if [ $((now - u)) -ge "$limit" ] && [ $((now - c)) -ge "$limit" ] &&
            [ "$c" -lt "$best_t" ]; then
            best=$s
            best_t=$c
        fi
    done
    echo "$best"
}

# Take over slot $1's stale claim for task $2; print it and exit. The
# old claim is renamed out of the way first, and a rename succeeds for
# one caller only. Between stale_slot and the rename, another claim may
# have replaced the stale one (a takeover, or a release and a new
# claim), so the renamed claim's time is checked again and a fresh claim
# is put back, so two claims can't take the same slot.
take_over() {
    gone="$1.lock.stale.$$"
    mv "$1.lock" "$gone" 2>/dev/null || return 0
    old=$(cat "$gone/owner" 2>/dev/null || echo unknown)
    if [ $(($(date -u +%s) - $(claim_time "$gone"))) -lt $((STALE_HOURS * 3600)) ]; then
        # Not the stale claim any more: give it back.
        if ! mv -T "$gone" "$1.lock" 2>/dev/null; then
            echo "cargo-slot: $1 was claimed again while the claim of $old" \
                "was being put back; both may now use it" >&2
            rm -rf "$gone"
        fi
        return 0
    fi
    if ! mkdir "$1.lock" 2>/dev/null; then
        # A claim of a free slot came in between.
        rm -rf "$gone"
        return 0
    fi
    rm -rf "$gone"
    echo "$2 $(now_utc) (took over from stale claim: $old)" >"$1.lock/owner"
    echo "$(now_utc) $2 took $1 from stale claim: $old" >>"$LOG" 2>/dev/null || true
    echo "cargo-slot: took over $1 from a stale claim ($old)" >&2
    echo "$1"
    exit 0
}

case "$1" in
claim)
    # The owner file holds "TASK TIME", split on the first space.
    case "$2" in
    '' | *[[:space:]]*)
        echo "usage: cargo-slot claim <task>, with no spaces in <task>" >&2
        exit 2
        ;;
    esac
    # A fast slot that exists keeps its dependencies: take one first.
    for s in $FAST; do
        [ -d "$s" ] && take "$s" "$2"
    done
    # A new fast slot, while its drive has room.
    if [ "$(fast_free_gb)" -ge "$MIN_FREE_GB" ]; then
        for s in $FAST; do
            [ -d "$s" ] || take "$s" "$2"
        done
    fi
    # Every fast slot is claimed: take over the oldest stale claim
    # before falling back to a slow slot.
    s=$(stale_slot)
    [ -z "$s" ] || take_over "$s" "$2"
    for s in $SLOW; do
        take "$s" "$2"
    done
    echo "cargo-slot: every slot is taken; see 'cargo-slot list'" >&2
    exit 1
    ;;
release)
    [ -n "$2" ] || {
        echo "usage: cargo-slot release <path> [<task>]" >&2
        exit 2
    }
    # A path with a trailing slash would name the lock inside the slot.
    slot=$(printf '%s\n' "$2" | sed 's:[/\\]*$::')
    if [ ! -d "$slot.lock" ]; then
        echo "cargo-slot: $2 has no claim to release" >&2
        exit 1
    fi
    if [ -n "$3" ] && [ -f "$slot.lock/owner" ] &&
        [ "$(cut -d' ' -f1 "$slot.lock/owner")" != "$3" ]; then
        echo "cargo-slot: $slot is held by $(cat "$slot.lock/owner"), not $3; left as is" >&2
        exit 1
    fi
    rm -rf "$slot.lock"
    ;;
list)
    for s in $FAST $SLOW; do
        if [ -d "$s.lock" ]; then
            o=$(cat "$s.lock/owner" 2>/dev/null) || o="a claim with no owner file"
            u=$(date -u -d "@$(last_use "$s")" +%Y-%m-%dT%H:%MZ)
            echo "$s  held by $o, last used $u"
        elif [ -d "$s" ]; then
            echo "$s  free"
        else
            echo "$s  free (not created yet)"
        fi
    done
    ;;
*)
    echo "usage: cargo-slot claim <task> | release <path> [<task>] | list" >&2
    exit 2
    ;;
esac

# MCI CD audio plays from a data track on Windows 98 SE

This probe was for #3564. Test Drive: Off-Road 3 picks its menu song
from every track of its disc, the data track included, and asks MCI's
cdaudio device for a play in TMSF from track 1 to track 2 when it picks
the data track. rust-dos played the data track as silence, and the menu
stayed silent until the play ended. The probe asks Windows 98 SE's
MCICDA what it does with plays and seeks that start in the data track or
before the disc's first frame.

`mcicd.c` opens the cdaudio device as the game does (MCI_OPEN_TYPE with
MCI_OPEN_TYPE_ID, MCI_DEVTYPE_CD_AUDIO), sets TMSF, and lists each
track's type, start and length. Then it makes each play below with
MCI_NOTIFY to a window of its own, after an MCI_STOP, and logs the
return code with its text, the mode, position and current track at once
and 1.5 s later, and the MM_MCINOTIFY code that came within 3 s:

- A: TMSF from track 1 to track 2, the game's play;
- B: TMSF from track 2 to track 3, an audio track;
- C: TMSF from track 1 with no end;
- D: TMSF from track 1 to track 3;
- E: TMSF from the last track with no end;
- F: a seek to track 1, then a play with no position;
- G, H, I: MSF from 00:02:00 to 00:10:00, from 00:02:00 to track 2's
  start, and from 00:00:00 to 00:10:00;
- O: MSF from 00:10:00, in the data track, with no end, and seeks L and
  M to MSF 00:00:00 and 00:10:00;
- N: TMSF from track 1 at 0:10:00 to track 3;
- J, K, P: milliseconds from 2000 to 10000, from 0 to 10000, and from
  2000 with no end, and seek Q to 0 ms.

It writes `C:\MCICD.TXT` and shuts Windows down. `build.sh` builds
`MCICD.EXE` with MinGW-w64's i686 compiler, without the C runtime.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image, with Test Drive: Off-Road 3's CD (its CUE sheet: track 1
Mode 1 data, tracks 2 to 11 audio) in an ATAPI drive. The program ran
from the `run=` line of `WIN.INI`. Its log is
`results-win98se-86box.txt`, with CRLF turned into LF. The runs were
made by hand, as `tools/guest_probe.py` then put a CD in the drive only
with `--setup` (#3568).

The same program ran on the built-in Windows 98 SE of rust-dos
(`builtin_windows=true`, `windows_version=98se`, `svga_voodoo3`,
`pentium_ii`, 128 MB) with the same CUE sheet mounted as the emulated drive
D:, on main 9175bc7a2 (`results-rust-dos-main.txt`) and on the pull
request's build (`results-rust-dos-branch.txt`).

The script now puts the disc in both machines' drives, and this command
line repeats the runs on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), with `MCICD.EXE` built by
`build.sh`:

```
rust-dos-lock shared --name guest-probe-mcicd -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-mcicda-data-track/MCICD.EXE='C:\MCICD.EXE' \
    --run 'C:\MCICD.EXE' --log 'C:\MCICD.TXT' --done end \
    --cd path/to/TDOR3.CUE \
    --out fixtures/probe-mcicda-data-track/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-mcicda-data-track/results-rust-dos-branch.txt
```

Run with it on main e97125e01's build, rust-dos's log was the same as
`results-rust-dos-branch.txt`. The 86Box log differed from
`results-win98se-86box.txt` only in two positions that depend on how
long the disc had played: B's position after 1.5 s, and the position
that L's failed seek left as it was.

## Results

- **A play from the data track starts at the next audio track.** C, D,
  F (after a seek to track 1), N and O (from inside the data track) and
  P played from track 2's start, as if asked to start there.
- **A play with no audio before its end plays nothing.** A (track 1 to
  track 2's start), G, H and J returned 0 and left the drive stopped
  with its position at the play's end at once, and the notification
  that came within the 3 s the probe waited was MCI_NOTIFY_SUCCESSFUL.
- **A position of 00:00:00 or 0 ms is out of range.** I and K (plays
  from MSF 00:00:00 and from 0 ms) and L and Q (seeks there) returned
  MCIERR_OUTOFRANGE (282). The probe tried no position between those
  and 00:02:00: rust-dos takes every one before 00:02:00 as out of
  range.
- **A seek into the data track goes there.** M left the drive stopped at
  00:10:00, in track 1.
- rust-dos on main played the data track for each of these, returned 0
  for I, K, L and Q, and took them to 00:02:00. The branch's log matches
  Windows 98 SE's in modes, tracks, notifications and return codes. It
  differs in three ways the pull request doesn't touch: the text
  mciGetErrorString gives for 282 (#3567), positions in milliseconds a
  millisecond lower (#695: Windows 98 SE gives 10001 for the end of J,
  rust-dos 10000), and positions read while or after the drive played,
  which depend on how far each machine played in that time.

# Which child gets a queued mouse click

Build in this folder with Open Watcom.

```
wcl386 -q -bt=nt -l=nt_win -fe=probe.exe probe.c
```

From the repository root, use the Windows 98 SE machine described
in docs/guest-probes.md. Leave its guest mouse and keyboard alone.

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-subclass-hit/probe.exe=C:\PROBE.EXE' \
  --run 'C:\PROBE.EXE' --log 'C:\PROBE.TXT' --done done
```

The program moves the guest cursor over its owner-drawn static
control (group 0) or group box (group 1). It sends a press and a
release to that position. Each line identifies the window in the
retrieved message and whether the subclass saw a hit test since
that half of the click began.

- P is the parent. B is another child behind the control. C is the
  control itself.
- Mode 0 leaves the control alone. Mode 1 installs a subclass which
  forwards the hit test to the original procedure. Both let the click
  through, to B when present or P otherwise.
- Mode 2 makes the subclass return HTCLIENT. Both messages reach C.
  Only the group box receives a release without a second hit test
  in this mode.

The second set filters the press for B. With lower 0, C is the
subclassed static over an ordinary B. With lower 1, C passes through
and B is another subclassed static. Claim 1 makes the selected
subclass return HTCLIENT. Claim 0 forwards to the standard procedure.

Read 0 peeks without a filter. Read 1 peeks for B. Read 2 calls
GetMessage for B with the press queued. Read 3 calls it while a
helper thread delays the press. The windows are on the same thread.
Both peeks remove any message they find. A timer on B bounds the
blocking reads.

Read 4 previews the press with PM_NOREMOVE for B, then calls
PeekMessage again with PM_REMOVE for B. Read 5 does the same
without a window filter. The peek line records the first result.
Windows asks the same controls again for the second read, even
when the first one found a message for the lower window.

A dash means no message. T means the timer fired. The next unfiltered
read still gets the press in either case. Each digit in order records
a hit test, 1 for C and 2 for B. A filtered read asks C first even
when it requests B. For two forwarding statics, the blocking read
checks both again when the timer wakes it.

Compare PROBE.TXT with win98se.txt, recorded on English Windows 98 SE.
This tests same-thread queued clicks, not direct WindowFromPoint calls.

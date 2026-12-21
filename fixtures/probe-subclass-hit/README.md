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

Compare PROBE.TXT with win98se.txt, recorded on English Windows 98 SE.
This tests same-thread queued clicks, not direct WindowFromPoint calls.

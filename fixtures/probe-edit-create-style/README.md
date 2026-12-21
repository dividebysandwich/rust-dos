# Which style an EDIT uses during creation

On English Windows 98 SE, a CBT hook can make the requested multiline
bit differ from the window's own style before WM_NCCREATE. Flight
Simulator 2002 uses a subclassed EDIT to supply the lines that it draws
in a description box. With the wrong style it gets the first line
repeatedly.

Build with Open Watcom in this directory.

```
wcl386 -q -bt=nt -l=nt_win -fe=probe.exe probe.c
```

From the repository root, use the reference disk described in
docs/guest-probes.md. The script runs the program on a private copy.

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-edit-create-style/probe.exe=C:\PROBE.EXE' \
  --run 'C:\PROBE.EXE' --log 'C:\PROBE.TXT' --done done
```

The hook on this thread subclasses the child during HCBT_CREATEWND.
Mode 0 observes it unchanged. Mode 1 flips ES_MULTILINE in the
CREATESTRUCT only. Mode 2 flips the same bit with SetWindowLongA on
the window instead. Each mode starts once with a single-line request
and once with a multiline request.

The subclass records the native style and the CREATESTRUCT at
WM_NCCREATE and WM_CREATE before forwarding to the standard EDIT.
The first bit reported at WM_NCCREATE predicts whether the control
splits two words at CRLF. With the window bit set, EM_GETLINE gives
the two words separately and zero for the next row. With the bit
clear it repeats the full string for all three indexes. The first
character codes 110 and 115 distinguish the two equal-length words.

Compare PROBE.TXT line for line with win98se.txt. These calls test
line selection and the multiline flag at creation. They do not
measure later style changes or exact font-dependent wrap points.

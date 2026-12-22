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

The thread's hook subclasses the child during HCBT_CREATEWND.
Mode 0 observes it unchanged. Mode 1 flips ES_MULTILINE in the
CREATESTRUCT only. Mode 2 flips the same bit with SetWindowLongA on
the window instead. These modes start once with a single-line request
and once with a multiline request.

The subclass records the native style and the CREATESTRUCT at
WM_NCCREATE and WM_CREATE before forwarding to the standard EDIT.
The first bit reported at WM_NCCREATE predicts whether the control
splits two words at CRLF. With the window bit set, EM_GETLINE gives
the two words separately and zero for the next row. With the bit
clear it repeats the full string for all three indexes. The first
character codes 110 and 115 distinguish the two equal-length words.

Mode 3 uses a registered window class. The hook flips all sixteen
control-specific bits with SetWindowLongA, starting with complementary
bit patterns. In each direction WM_NCCREATE and WM_CREATE observe
the new low word on the window and the original in CREATESTRUCT.

Modes 4 and 5 keep ES_MULTILINE set on a narrow EDIT. Here the two
cases labelled multi 0 and 1 start without and with ES_AUTOHSCROLL.
Mode 4 toggles that bit in the request only, mode 5 on the window
only. A single long line wraps only when the window's bit is clear.

Modes 6 and 7 keep ES_AUTOHSCROLL set and toggle ES_CENTER.
Modes 8 and 9 repeat with ES_RIGHT. In each pair the first mode
changes only the request and the second only the window. The
line wraps for either alignment on the window, even if the request
says otherwise.

Modes 10 and 11 leave ES_AUTOHSCROLL clear and toggle WS_HSCROLL,
first in the request only, then on the window only. A horizontal
scroll bar on the window prevents wrapping. Clearing it on the
window restores wrapping, even if the request still asks for it.
These measurements concern standard EDIT controls. They do not
establish Rich Edit normalization.

Modes 12 and 13 repeat the WS_HSCROLL changes on single-line
controls. At WM_NCCREATE, WM_CREATE and after creation, the live
bit retains the hook's changes. These cases measure the style
itself, not wrapping or the appearance of a scroll bar.

Compare PROBE.TXT line for line with win98se.txt. The probe does not
measure later style changes or exact font-dependent wrap points.

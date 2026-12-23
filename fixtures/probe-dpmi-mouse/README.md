# The mouse driver called from protected mode (INT 33h)

Metalizer's setup is a Borland Pascal program that runs in protected
mode under RTM.EXE. It sets the mouse driver's event handler with INT 33h
AX=000Ch, with a selector in ES. `dpmouse.c` (with `handler.asm`) shows
what a DPMI client may give the driver so, and how its handler is called.

DPMOUSE.EXE becomes a 16-bit DPMI client, or a 32-bit one with the
argument 32. It sets a handler for motion and one for the left button,
and logs the registers of the first call. It swaps handlers with
AX=0014h, takes one away, resets the driver, sets one for a key with
AX=0018h, and gives the driver a cursor shape (0009h) and a buffer for
its state (0016h, 0017h). After some steps it also asks for the handler
in real mode, through INT 31h AX=0300h.

MOVER.EXE is a Windows program that runs both clients, one after the
other, and moves the mouse and clicks over their window, so that there
are events.

The log names selectors: `code` and `data` are the client's CS and DS,
`other` is any other.

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`, in a DOS box in a window.
Both clients get the same:

- The driver takes the handler by selector and calls it in protected
  mode at level 3, with interrupts on, the client's DS, and another SS
  than the client's. AX has the event, BX the buttons and CX and DX the
  position, as in real mode. The far call has the client's size, so a
  32-bit client's handler ends with a 32-bit far return.
- AX=0014h gives back the old mask and the old handler as the client
  set it, and a null handler takes it away.
- AX=0016h and 0017h save the state to a buffer addressed by selector
  and restore it from there: the position is the saved one afterwards.
- AX=0018h sets a handler by selector too, and AX=0019h gives it back in
  BX:DX.
- Real mode's AX=0014h gives the handler's selector and offset as they
  are, which real-mode code can't call.

## What rust-dos does

`results-rust-dos-main.txt` is from the built-in DOS of rust-dos
d9c010841. It took the selector for a real-mode segment and called the
handler there at the first motion, so the log ends at that step.

`results-rust-dos-branch.txt` is from the build that calls the handler in
protected mode. Both clients are called as on Windows 98 SE. What still
differs:

- the driver has 3 buttons, where 86Box's mouse has 2;
- real mode's AX=0014h gives the address of a real-mode entry, which
  real-mode code can call, and none after a reset;
- the 32-bit client's handler gets another ES than its DS at the first
  event too;
- AX=0018h and 0019h are missing (#5061).

## Running it

`build.cmd` builds it from this directory with OpenWatcom, `WATCOM` set
and its `binnt64` and `binnt` on the PATH. From the repository's root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dpmi-mouse/dpmouse.exe='C:\PRB\DPMOUSE.EXE' \
    --put fixtures/probe-dpmi-mouse/mover.exe='C:\PRB\MOVER.EXE' \
    --run 'C:\PRB\MOVER.EXE' --log 'C:\PRB\DPMOUSE.TXT' --done done \
    --out fixtures/probe-dpmi-mouse/results-win98se-86box.txt
```

On the built-in DOS, run `DPMOUSE` and then `DPMOUSE 32` themselves, and
move the mouse and click through the debug server until the log ends
with the second `done`.

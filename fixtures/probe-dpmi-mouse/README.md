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
its state (0016h, 0017h). It saves the state with one handler, sets
another and restores it, and asks for the handler after a reset and after
real mode set one. It looks for the cursor's shape in the saved state.
Then it waits for motion with another selector in DS, ES, FS and GS, and
once more with interrupts off, asking AX=0003h all the time; there the
handler also asks for the virtual interrupt state (INT 31h AX=0902h).
After some steps the probe asks for the handler in real mode, through
INT 31h AX=0300h.

MOVER.EXE is a Windows program that runs both clients, one after the
other, and moves the mouse and clicks over their window, so that there
are events.

The log names selectors: `code` and `data` are the client's CS and DS,
`alias` is the second selector of its data, and `other` is any other.

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`, in a DOS box in a window.
Both clients get the same:

- The driver takes the handler by selector and calls it in protected mode at
  level 3, with DS, ES, FS and GS as the client had them at the event, and
  another SS than the client's. Interrupts are on, even for a client that
  turned them off and polls the driver. AX has the event, BX the buttons and
  CX and DX the position, as in real mode. The far call has the client's
  size, so a 32-bit client's handler ends with a 32-bit far return.
- AX=0014h gives back the old mask and the old handler as the client
  set it, and a null handler takes it away.
- AX=0016h and 0017h save the state to a buffer addressed by selector
  and restore it from there: the position and the handler are the saved
  ones afterwards, also when another handler was set meanwhile.
- A reset leaves the handler's address, with mask 0. AX=0014h gives a
  handler that real mode set as its offset, with 0 for the selector.
- AX=0018h sets a handler by selector too, and AX=0019h gives it back in
  BX:DX.
- Real mode's AX=0014h gives the handler's selector and offset as they
  are, which real-mode code can't call.

The log doesn't show whether AX=0009h reads the shape by selector: the
saved state holds no shape, given by selector or by segment. rust-dos reads
it by selector, as it does for the other functions.

## What rust-dos does

`results-rust-dos-main.txt` is from the built-in DOS of rust-dos
d9c010841, with the probe's first version, which has fewer steps. The
driver got the client's real-mode data segment in the selector's place,
and called the handler there at the first motion, so the log ends at that
step.

`results-rust-dos-branch.txt` is from the build that calls the handler in
protected mode. Both clients are called as on Windows 98 SE. What still
differs:

- the driver has 3 buttons, where 86Box's mouse has 2, and a state of
  another size;
- real mode's AX=0014h gives the address of a real-mode entry, which
  real-mode code can call;
- the saved state holds the cursor's shape;
- AX=0018h and 0019h are missing (#5061);
- AX=002Ah gives the hot spot in BX and CX, where Windows 98 SE gives 0.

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

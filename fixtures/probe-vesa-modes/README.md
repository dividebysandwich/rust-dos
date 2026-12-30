# The VESA BIOS's modes, each drawn and flipped

`vmodes.c` (`VMODES.EXE [W H FRAMES]`, 32-bit DOS) lists the modes that the
VESA BIOS has, in `VMODES.TXT`: each number with its size, depth, bytes a
line and pages. In each mode of W by H it then draws whole pictures on two
pages of the linear frame buffer in turn and flips between them with
function 07h at the retrace. At the end it sets the mode again with banks
and its memory kept, writes the last byte of the second page through its
bank (function 05h) and reads it back through the frame buffer.

`build.cmd` builds it with OpenWatcom. It runs with `DOS4GW.EXE` beside it:

```ini
[emulator]
extra_vesa_modes=1920x1080
```

    VMODES.EXE 1920 1080 300

It shows that a size set with `extra_vesa_modes` works in 8, 15, 16 and 32
bits, and with `/api/profile` how many writes a picture takes and what the
emulator's hand-over of each picture costs (`vga.render`, `frame.compose`
and `frame.present`). It has run on Rust-DOS only. A user's sizes and their
numbers are Rust-DOS's own, so no real card has them.

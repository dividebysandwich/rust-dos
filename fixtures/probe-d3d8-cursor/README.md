# A Direct3D 8 device's cursor on Windows 98 SE

This probe is for #5624: over the ground of a level, Magic & Mayhem: The
Art of Magic has no pointer but the one it gives its device with
`SetCursorProperties`, which rust-dos never drew.

`d3dcur.c` makes a HAL device with software vertex processing three
times: in a window of 400x300 at (100, 60) on a 640x480x16 desktop, and in
full screen at 640x480 in R5G6B5 with `D3DSWAPEFFECT_COPY` and with
`D3DSWAPEFFECT_FLIP`. Each time it goes through `SetCursorProperties`,
`SetCursorPosition` and `ShowCursor`, clears the picture to blue, and
looks at the screen after each step in two ways: with `GetFrontBuffer`,
and with GDI's `BitBlt` from the screen's DC. It logs the box of the
pixels that aren't blue, how many there are, and four of them. The
image's upper left quarter is opaque red, its upper right green of alpha
80h, its lower left white of alpha 0 and its lower right opaque white.
Its hot spot is (4, 6).

The log is `C:\PRB\D3DCUR.TXT`. `build.sh` builds `D3DCUR.EXE` with
MinGW's 32-bit compiler, without the C runtime. The probe asks for
DirectX 8.1's SDK version (220), then DirectX 8.0's (120). On a desktop
that isn't 16 bits deep it sets 640x480x16 and starts itself again.

## Running it

From the repository's root, with the images that `docs/guest-probes.md`
describes, a Voodoo 3 3000 PCI as the graphics card:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d8-cursor/D3DCUR.EXE=C:\PRB\D3DCUR.EXE' \
        --run 'C:\PRB\D3DCUR.EXE' --log 'C:\PRB\D3DCUR.TXT' \
        --done done --out OUT --work WORK

The images have Windows 98 SE and 3dfx's driver 4.11.01.1151, in 86Box
6.0. `results-win98se-dx8a-v3-86box.txt` is with DirectX 8.0a (D3D8.DLL
4.08.00.0400). With DirectX 9.0c of October 2006 (D3D8.DLL 4.09.00.0904)
every line is the same but one: in the window, the image of 16x16 shows
512 pixels where 8.0a shows 496, a column less.

Direct3D 9 can't be asked: the Voodoo3 gives it no device
(`fixtures/probe-d3d8-rt-texture`), and 86Box has no card with a
Direct3D 9 driver. Its reference (Microsoft, "IDirect3DDevice9::
SetCursorProperties", "::SetCursorPosition" and "::ShowCursor") agrees
with the results here: the image is A8R8G8B8, its sides powers of two and
less than the mode's; a windowed device uses Windows' cursor; the flag
makes a move show before the next `Present`; the cursor is gone after a
`Reset`. It differs in one thing: the place is signed there.

## What Windows does

`SetCursorProperties` takes an A8R8G8B8 surface whose sides are powers of
two and fit in the mode, 16x16, 64x32 and 64x64 among them, with
the hot spot in it. It answers `D3DERR_INVALIDCALL` for no surface, for
X8R8G8B8 and R5G6B5, 24x24, 512x512 (more than 480 rows), 1024x32, and a
hot spot of (32, 32) or (40, 0) in 32x32. The cursor it had then stays.
`ShowCursor` returns whether the cursor was shown before the call, and
shows none before there is an image. The card's `CursorCaps` is 0.

In full screen Direct3D draws the image into the picture on the screen:

- The back buffer never has it, right after `Present` or later.
  `GetFrontBuffer`'s copy does, and so does the screen's DC. (With two
  buffers that take turns, GDI reads the same one each time, so it sees
  the image every other `Present`.)
- Only the pixels of alpha FFh show. The row of 32 alphas from 0 to F8h
  shows nothing. Nothing is mixed, and the colors become the mode's.
- `ShowCursor` acts at once, with no `Present`, and so does
  `SetCursorProperties` with a new image while the cursor is shown.
- `SetCursorPosition` with `D3DCURSOR_IMMEDIATE_UPDATE` acts at once.
  Without it the image stays until the next `Present`, or until
  `SetCursorProperties`, or `ShowCursor` that shows it again, draws it
  anew.
- Before the first `SetCursorPosition` the hot spot is in the middle of
  the mode, wherever the mouse is. A place set before there is an image
  counts.
- The image doesn't follow the mouse, neither `SetCursorPos` nor
  `mouse_event`.
- The place is unsigned and kept in the mode: (-20, 100) puts the hot
  spot at (639, 100). The part of the image outside the picture is cut
  off.
- The image is a copy: drawing into the surface later, or releasing it,
  changes nothing.
- After `Reset` there is no image, none is shown, and the place is the
  middle again.
- Windows' own cursor isn't touched: USER32's count, `GetCursor` and
  `GetCursorInfo` answer as before, and with the arrow set both are
  there.

In a window the cursor is Windows' own. `SetCursorProperties` makes one
of 32x32 of the image, larger or smaller. While it is shown,
`GetCursorInfo` says that Windows' cursor shows, and it moves with
the mouse. `ShowCursor(FALSE)` leaves no cursor set. `SetCursorPosition`
moves the mouse, in the screen's pixels, at once with either flag, once
there is an image. A program's `SetCursor` takes the image away.
`GetFrontBuffer`'s copy has the image, GDI's hasn't.

## In rust-dos

`results-rust-dos.txt` is the probe on the built-in Windows 98 SE with a
Voodoo3, by the same script with `--no-86box --rust-dos RUST-DOS
--rust-dos-set machine=svga_voodoo3 --rust-dos-set cycles=300000`. On main
before the change (6a0aa8613) no step showed the image, and
`SetCursorProperties` took every image and hot spot that Windows refuses.

What still differs from Windows:

- The screen's DC never has a full-screen device's image. The front ends
  draw it over the picture, and it isn't in the card's memory.
- In the window the probe counts other pixels around the image: the
  desktop beside the window has a taskbar and icons of its own on each.
  The image adds the same number to them, up to 3 pixels where it lies
  over such a pixel, but for the 16x16 image, which has all of its 512
  as with DirectX 9.0c.
- `mouse_event` moves the mouse by what it says, where this Windows
  doubles it (its mouse acceleration).
- After `Reset` the screen is black until the first `Present`, where the
  card's memory still held the blue.
- The back buffer of the device without
  `D3DPRESENTFLAG_LOCKABLE_BACKBUFFER` can be locked.

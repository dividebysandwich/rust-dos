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
Its hot spot is (4, 6). The last steps of each device count only the
pixels that hiding the cursor changes in `GetFrontBuffer`'s copy, and the
`WM_MOUSEMOVE`s that the window gets.

Before that it makes the calls of Wine's `test_cursor`
(`tests/conformance/wine/d3d8/device.c`), whose window is never shown,
twice: as the program starts and 6 seconds later, when Windows no longer has
its starting cursor. After it come a full-screen device of SDK version 120,
and images as wide or as high as the mode (512x384 and 1280x1024) or larger
than a window's back buffer (320x240 on 640x480). Last come the pointer
beside the window with no call to the device in between, moves to where the
mouse is, and `Reset` and `Release` with an arrow set.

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
6.0. `results-win98se-dx9c-v3-86box.txt` is with DirectX 9.0c of October
2006 (D3D8.DLL 4.09.00.0904), and `results-win98se-dx8a-v3-86box.txt` with
DirectX 8.0a (D3D8.DLL 4.08.00.0400).

Direct3D 9 can't be asked: the Voodoo3 gives it no device
(`fixtures/probe-d3d8-rt-texture`), and 86Box has no card with a
Direct3D 9 driver. Its reference (Microsoft, "IDirect3DDevice9::
SetCursorProperties", "::SetCursorPosition" and "::ShowCursor") agrees
with the results here in this: the image is A8R8G8B8 with sides that are
powers of two; a windowed device uses Windows' cursor; the flag makes a
move show before the next `Present`; the cursor is gone after a `Reset`.
The rest of what rust-dos does for Direct3D 9 is Direct3D 8's behaviour,
with no evidence of its own, and so is the reading that a negative place,
an `int` there, puts the image partly outside the picture (#5638 lists
these choices).

## What Windows does

This is 9.0c, which rust-dos's Windows 98 has. The end of the section has
what 8.0a does otherwise.

`SetCursorProperties` takes an A8R8G8B8 surface whose sides are powers of
two and fit in the mode, 16x16, 64x32 and 64x64 among them, with the hot
spot in it. It answers `D3DERR_INVALIDCALL` for no surface, for X8R8G8B8 and
R5G6B5, 24x24, 512x512 (more than 480 rows), 1024x32, and a hot spot of (32,
32) or (40, 0) in 32x32. The cursor it had then stays. A side as large as
the mode's fits: 512x384 takes 512x32 and 512x256, and refuses 32x512, and
1280x1024 takes 32x1024 and refuses 2048x32. In a window the desktop's size
counts and the back buffer's doesn't. Images of 8x8 and 1x1 are taken too,
and a hot spot of (0, 32) in 32x32 isn't. A refused image leaves Windows'
own cursor. Direct3D 9's reference wants the sides less than the mode's;
rust-dos takes equal ones there too (#5638). `ShowCursor` returns whether
the cursor was shown before the call, and shows none before there is an
image. The card's `CursorCaps` is 0.

In full screen Direct3D draws the image into the picture on the screen:

- The back buffer never has it, right after `Present` or later.
  `GetFrontBuffer`'s copy does, and so does the screen's DC. (With two
  buffers that take turns, GDI reads the same one each time, so it sees
  the image every other `Present`.)
- Only the pixels of alpha FFh show. The rows of alphas from 0 to F0h in
  steps of 8 and from E0h to FEh one by one show nothing. Nothing is
  mixed, and the colors become the mode's, which is R5G6B5 here: a 32-bit
  one wasn't asked, as the Voodoo3 has none for Direct3D.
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
  spot at (639, 100), (200, -20) at (200, 479), (700, 100) at (639, 100)
  and (100, 500) at (100, 479). The part of the image outside the picture
  is cut off.
- The image is a copy: drawing into the surface later, or releasing it,
  changes nothing.
- After `Reset` there is no image, none is shown, and the place is the
  middle again. The picture on the screen stays until the next `Present`,
  with the image that was in it.
- `SetCursorProperties` sets Windows' own cursor to none, and so does
  `ShowCursor` with either value once there is an image. Before that it
  leaves it. An arrow that the program sets afterwards is there beside
  the device's cursor. USER32's count isn't touched, its
  `ShowCursor(FALSE)` doesn't hide the device's cursor, and
  `SetCursorPosition` gives the window no `WM_MOUSEMOVE`. (One step, a
  place below the picture given twice, has one. Why isn't known.)
- `ShowCursor(TRUE)` while it is shown changes nothing: a place set
  without the flag goes on waiting.

In a window the cursor is Windows' own. `SetCursorProperties` makes one of
32x32 of the image, larger or smaller. While it is shown, `GetCursorInfo`
says that Windows' cursor shows, and it moves with the mouse.
`ShowCursor(FALSE)` leaves no cursor set. `SetCursorPosition` moves the
mouse, in the screen's pixels, at once with either flag, once there is an
image. The last place again, while the mouse is still there, does nothing,
where USER32's `SetCursorPos` gives the window a `WM_MOUSEMOVE` each time.
Where the mouse is there but another place was the last one, it gives one
too. A program's `SetCursor` takes the image away, and the cursor then
counts as hidden: `ShowCursor(TRUE)` returns FALSE and sets the image again,
and `ShowCursor(FALSE)` returns FALSE and sets none. `SetCursorProperties`
leaves the program's cursor. `Reset` and `Release` take the image away at
once and set none where the cursor was the device's; one that the program
set stays, in full screen too. The hot spot is scaled with the image,
rounded down: (41, 21) of 64x64 becomes (20, 10), and (5, 3) of 16x16
becomes (10, 6).

`GetFrontBuffer`'s copy has the image while Windows shows it: not while
USER32's count is below 0, and not while the pointer is over the desktop
beside the window, `SetCapture` or not. GDI's copy never has it. The desktop
there is Explorer's list of icons (`SysListView32`), or the taskbar at the
bottom. Over them `GetCursorInfo` gives the arrow while the program has the
device's cursor set, and over the icons also while it has none. `GetCursor`
still gives the program the device's cursor, and the device's `ShowCursor`
still counts it as shown. (One step, `SetCursorPosition(700, 100)` off the
window, has `GetCursor` give the arrow. Why isn't known.)

Wine's sequence is a case of it: its window is never shown, the pointer is
over the desktop, and `GetCursorInfo` gives the same cursor before and after
the device's `ShowCursor(TRUE)`, as the test wants. That is the arrow, or in
the first seconds of a program Windows' starting cursor.

DirectX 8.0a differs in three things:

- Its `ShowCursor` leaves a cursor that the program set, with either
  value in full screen and with FALSE in a window. 9.0c doesn't, for a
  device of SDK version 120 (DirectX 8.0's) either.
- In a window, `SetCursorPosition` does nothing for the last place again
  even if the mouse has moved since. 9.0c moves the mouse back.
- The 16x16 image in a window shows 496 pixels, 16 less than with 9.0c.

## In rust-dos

`results-rust-dos.txt` is the probe on the built-in Windows 98 SE with a
Voodoo3, by the same script with `--no-86box --rust-dos RUST-DOS
--rust-dos-set machine=svga_voodoo3 --rust-dos-set cycles=300000`. On main
before the change (6a0aa8613) no step showed the image, and
`SetCursorProperties` took every image and hot spot that Windows refuses.

What still differs from Windows, or was chosen without asking it (#5640):

- Over the bare desktop the picture goes on showing the program's or the
  device's cursor, where Windows has the arrow. `GetCursorInfo` and
  `GetFrontBuffer`'s copy do as Windows does.
- While no cursor is set, as after a windowed device's `ShowCursor(FALSE)`
  or a `Reset`, the host's own pointer shows over rust-dos's window, as it
  does after a program's `SetCursor(NULL)`. In full screen, a device with an
  image hides it.
- There is no starting cursor: a program has the arrow from its start.
- The pointer over another program's window, and beside the window of a
  program that took the screen in a DirectDraw mode, weren't asked.
- The two single steps above whose cause isn't known come out as the others
  do.
- The screen's DC never has a full-screen device's image. The front ends
  draw it over the picture, and it isn't in the card's memory. A gamma
  ramp doesn't change it for the same reason. Where Windows' own cursor
  lies over it, Windows' is on top, which is rust-dos's choice.
- In the window the probe counts other pixels around the image: the
  desktop beside the window has a taskbar and icons of its own on each.
  The image adds the same number to them, up to 3 pixels where it lies
  over such a pixel, but for the 16x16 image, which has all of its 512
  as with DirectX 9.0c.
- `mouse_event` moves the mouse by what it says, where this Windows
  doubles it (its mouse acceleration).
- After `Reset` the screen is black until the first `Present`, where
  Windows keeps the last picture (#5636).
- The back buffer of the device without
  `D3DPRESENTFLAG_LOCKABLE_BACKBUFFER` can be locked (#5635).

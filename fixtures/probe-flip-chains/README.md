# Which flip chains the Voodoo3's driver queues

`fixtures/probe-flip-pending` found that 3dfx's driver refuses no flip, and
that after one `Lock` waits for every surface in video memory. Its chain
has `DDSCAPS_3DDEVICE` and 16 bits. This probe shows that the driver does so
for such a chain alone, and what it does with the others, the usual ones
of 2D games: with two back buffers, a game that needs 1.2 refreshes for a
frame shows one every 1.2 refreshes (#5214).

`chains.c` sets 800x600 at 16, 8 and 32 bits in exclusive mode. In each it
makes chains with one and two back buffers, with and without
`DDSCAPS_3DDEVICE`, one after the other, and beside them a plain surface
and a texture in video memory and a surface in system memory. After one to
three flips it makes a call and times it: `Lock` and `GetDC` of each buffer
and surface, `Blt` and `BltFast`, `GetFlipStatus` and a further `Flip`.
Each line has 24 rounds spread over the frame, and gives the shortest,
longest and mean time. `8876021C` is `DDERR_WASSTILLDRAWING`. As `MORE.EXE`
it makes chains in system memory instead, and primary surfaces with a back
buffer attached by `AddAttachedSurface`, both made through `IDirectDraw`. As
`ORDER.EXE` it makes attached and complete chains in turn at 16 bits, and
asks after each only whether flips are queued. As `REST.EXE` it asks what
the other parts leave out: the calls after a flip that was refused, flips
that name their buffer, and a surface with `DDSCAPS_3DDEVICE`, a Z buffer
and a 16-bit texture beside each chain.

`pace.c` measures how fast a program flips that draws each frame in 1, 70
or 150 locks, as the credits of Enemy Infestation do. The work of a frame
takes 0.2 to 3.1 refreshes. It uses chains without `DDSCAPS_3DDEVICE`, at 8
and 16 bits, through `IDirectDraw` and `IDirectDraw7`.

## Results

Windows 98 SE 4.10.2222 A in 86Box 6.0 (build 9001), on the standard
machine of `tools/guest_probe.py` with a Voodoo3 3000 PCI at 75 Hz:

- `results-chains-86box.txt`, `results-chains-more-86box.txt`,
  `results-chains-order-86box.txt` and `results-chains-rest-86box.txt`:
  DirectX 7, 3dfx's driver `3dfx32v3.dll` 4.12.1.666.
- `results-pace-86box.txt`: the same machine.
- `results-pace-86box-dx90c.txt`: DirectX 9.0c with driver 4.11.1.1151, at
  120 Hz. Its first part measured the refresh as 9.1 ms instead of 8.4, so
  a whole refresh reads as 0.91 there.

With one flip still to show:

| | `3DDEVICE`, 16 bits | `3DDEVICE`, 8 or 32 bits | without it |
|---|---|---|---|
| `Flip(20h)` | made at once | refused | refused |
| `Flip(0)` through `IDirectDraw7` | made at once | waits for the frame | waits for the frame |
| `Flip(0)` through `IDirectDraw` | made at once (`probe-flip-pending`) | not tried | refused |
| `Flip(28h)` | made at once | refused | refused |
| `Flip(8)` | made at once | waits for the frame | waits for the frame |
| `GetFlipStatus`, both flags | done | still drawing | still drawing |
| `Lock` of the front buffer | waits | waits | waits |
| `Lock`, `GetDC` of the buffer still on the screen | wait | wait | wait |
| of the other back buffer, if there are two | wait | wait | at once |
| of a plain surface in video memory | wait | at once | at once |
| of a texture | waits | waits | waits |
| of a surface with `DDSCAPS_3DDEVICE` | waits | waits | waits |
| of a Z buffer | waits | at once | at once |
| of a surface in system memory (`Lock`) | at once | at once | at once |
| `Blt` to each buffer, `BltFast` to the first back one | at once | at once | at once |

- **The queue** of three flips is there for 16-bit chains made with
  `DDSCAPS_3DDEVICE` alone.
- **What decides is the chain**, made whole: the four kinds follow each other
  in one mode, and each mode follows another in the same program. The two
  DirectX and driver versions of `pace.c` give the same, and so do its two
  interfaces but for the flags' meaning.
- **With an attached back buffer** the primary surface's caps decide. Its
  flips are queued if it has `DDSCAPS_3DDEVICE`, and not if only the back
  buffer does.
- **An earlier primary surface can still count.** One with
  `DDSCAPS_3DDEVICE` made without back buffers and released leaves the queue
  on for the chains after it, whatever their caps. It goes off as a chain
  made whole is released (`results-chains-order-86box.txt`), and a change
  of the mode leaves it on. So the first chain made whole in
  `results-chains-rest-86box.txt` has queued flips without the cap.
- **A refused flip moves the hold.** From then on `Lock` and `GetDC` wait for
  the buffer that the refused flip was to show, the next one or the one it
  names, and the buffer still on the screen is free, unless it has
  `DDSCAPS_3DDEVICE`. `Blt` goes ahead.
- **`Lock` of a texture** waits with `DDLOCK_DONOTWAIT` too. Of the other
  surfaces it is refused then.
- **A flip made as a retrace begins** is still to show for a whole frame, for
  `Lock` with every chain, and for the next flip where flips aren't queued.
- **After a flip with `DDFLIP_NOVSYNC`** the held surfaces take 0.1 ms. A flip
  right after it is refused where flips aren't queued.
- **A flip of a chain in system memory** copies the picture before it
  returns. Nothing is pending after it: no call waits or is refused.

The pace of a chain without `DDSCAPS_3DDEVICE`, in refreshes a frame:

| The work | one back buffer | two back buffers |
|---|---|---|
| 0.5 | 1.00 | 1.00 |
| 0.9 | 1.00 | 1.00 |
| 1.2 | 2.00 | 1.22 |
| 2.1 | 3.00 | 2.12 |
| 2.9 | 3.00 | 2.92 |

- With one back buffer the first `Lock` of a frame waits until the last
  flip has shown, and the others don't, so each frame takes whole refreshes.
  With two, `Lock` waits only after a refused flip, and `Flip` waits if the
  last is still to show.
- Through `IDirectDraw`, `Flip(0)` with two back buffers and 0.5 refreshes of
  work was refused 30 times in 90. The program goes on and draws over the
  same buffer, whose first `Lock` waits for the flip still to show.

## The built-in Windows

With `machine=svga_voodoo3` it does what the table says. What it still does
otherwise than the Voodoo3's driver:

- The queue holds one flip, and `Flip` waits where the driver takes three
  (`fixtures/probe-flip-pending`).
- After a flip with `DDFLIP_NOVSYNC` nothing is held or refused.
- A flip in the retrace that has begun to show the last one waits until the
  display has taken that one's picture, less than a millisecond.
- A flip after one that copied from system memory waits until the display
  has shown that copy.
- A primary surface that was released doesn't count for later chains.

Of the 330 lines of `results-chains-rust-dos-branch.txt` 314 give the answer
and the wait of `results-chains-86box.txt`. The other 16 are the first two of
these differences. The frames with two back buffers take, in refreshes
(`results-pace-rust-dos-main.txt` is main a04961654, before this change):

| The work | 98 SE | main | with the change |
|---|---|---|---|
| 1.2 | 1.22 | 2.00 | 1.19 |
| 2.1 | 2.12 | 3.00 | 2.09 |
| 2.9 | 2.91 | 3.00 | 2.89 |

The Banshee does as the Voodoo3, which is a judgement. The ToadForce does the
same for every chain, a choice too, since no GeForce was probed: it refuses
no flip, and holds the front buffer alone (`fixtures/probe-flip-pending`).
After a flip that copies it holds nothing, as the Voodoo3 here and the ViRGE
in `fixtures/probe-flip-pending`.

## Running

Both build with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -Wall -Wextra -mwindows -static-libgcc \
    -o chains.exe chains.c -lddraw
i686-w64-mingw32-gcc-win32 -O1 -Wall -Wextra -mwindows -static-libgcc \
    -o pace.exe pace.c -lddraw
```

Then, with an image that has the driver installed:

```sh
rust-dos-lock shared --name guest-probe-chains -- \
    python tools/guest_probe.py --kind windows --image IMAGE \
    --set Video.gfxcard=voodoo3_3k_pci \
    --put chains.exe='C:\PRB\CHAINS.EXE' \
    --run 'C:\PRB\CHAINS.EXE' --log 'C:\PRB\CHAINS.TXT' --done done \
    --timeout 1500 --out results-chains-86box.txt
```

It takes about 14 minutes, as does the program under the name `MORE.EXE`,
2 as `ORDER.EXE` and 9 as `REST.EXE`. `pace.exe` writes
`C:\PRB\PACE.TXT` and takes about 4 minutes.

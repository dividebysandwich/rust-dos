# What a flip that is still to show holds up

After `Flip` at the retrace, the old picture stays on the screen until the
next frame. This probe shows what the display driver does with the calls
that come before that frame: more flips, `GetFlipStatus`, `Lock`, `GetDC`,
blits and 3D drawing. Grom: Terror in Tibet flips twice in a row with
`DDFLIP_DONOTWAIT`, takes both for made, and shows its film on the wrong
buffer if the second was refused (#5021).

`flippend.c` sets 800x600 at 16 bits in exclusive mode (`813h`, as Grom
does) and makes a primary surface with one back buffer. Beside the chain it
makes a plain surface and a texture in video memory, and a plain surface in
system memory. Each measurement has 24 rounds, spread over the frame, and
its line gives the results with their counts and the shortest, longest and
mean time. `8876021C` is `DDERR_WASSTILLDRAWING`.

1. One flip, a call, a second flip with `DDFLIP_DONOTWAIT` (20h). The call
   is one of `GetFlipStatus`, `Lock`, `Blt`, `BltFast`, `GetDC` and, with a
   Direct3D device, `Clear` and a scene.
2. The same through the first interface, `IDirectDrawSurface`, where a flag
   of 0 doesn't wait. Through `IDirectDrawSurface7` it does.
3. Grom's order: 0, 1 or 7 frames with its game flags (28h), then two scenes
   with `Flip(20h)` after each.
4. Twelve flips in a row, with 20h, with 0 and with 28h
   (`DDFLIP_NOVSYNC` too).
5. 0 to 8 flips, then a `Lock` that waits: how much is still to show.
6. Two flips, then `Lock` and `GetDC` of the front buffer and of the
   surfaces beside the chain.
7. Most of it again with two back buffers. Then `Lock` of the last one
   after a flip, and of each buffer after a flip that names the last.
8. Only with `sync`: a flip, `WaitForVerticalBlank` until a retrace begins
   or ends, a call and a second flip.
9. Only with `sync`: a flip, then a second thread that locks the back
   buffer and waits for it. The first thread sleeps for 1 ms, runs with the
   higher priority, and flips. The log keeps the flips apart that were
   called while the `Lock` hadn't returned.
10. Only with `more`: calls that parts 1 to 9 leave out. After one flip,
    `Lock` and `GetDC` of the front buffer, a plain surface and a texture,
    `Lock` of a Z buffer, and `Lock` through each older interface. `GetDC`
    after a wait for the retrace, and a flip made as a retrace begins.
    `Lock` and `GetDC` after flips with `DDFLIP_NOVSYNC`, alone and behind
    one at the retrace. `GetFlipStatus(DDGFS_CANFLIP)` after 1 to 6 flips.
    What `Lock` leaves in the `DDSURFACEDESC2`. A second thread that keeps
    the buffer for 30 ms once its `Lock` has it, with a flip made while it
    waited. `FlipToGDISurface` and a mode change with a flip pending.

11. Only with `draw`: a flip, then each blit that part 1 leaves out: from
    the back buffer, to the front one, to a plain surface, and from system
    memory. `GetBltStatus` after a flip. After a flip and
    `FlipToGDISurface`, `Lock` of the front and of the back buffer. A flip
    that waits, made as a retrace begins, then `Lock`. One call after a
    flip, then `Lock` as the next retrace ends, or as it begins. A flip as a
    frame starts and a call that waits for it, then how long the retrace
    after it still takes. A flip chain in system memory. Then a scene and
    two calls of `Clear`, each call timed on its own, without a flip before
    them and after one.
12. Only with `rest`: a flip, then one call over and over until it goes
    through, at once or with 0.1 ms of work between two. A flip, the chain
    released and a new one made, then `Lock` or a flip. `Clear` of the Z
    buffer alone, then of the target, without a flip before them and after
    one.

A fault ends the log with its address. `flippend rgb` takes the software
Direct3D device, `flippend sync` runs only parts 8 and 9, `flippend more`
only part 10, `flippend draw` only part 11 and `flippend rest` only part
12. The `run=` line of WIN.INI passes no arguments, so the program also goes
by its own name: `SYNC.EXE`, `MORE.EXE`, `DRAW.EXE`, `REST.EXE`, or
`DRAWRGB.EXE` and `RESTRGB.EXE` for the last two with the software device.

## Results

Windows 98 SE 4.10.2222 A with DirectX 9.0c in 86Box 6.0 (build 9001), on
the standard machine of `tools/guest_probe.py`:

- `results-virge-86box.txt`: its S3 ViRGE, `S3V.dll` 4.10.0.1681.
- `results-trio64-86box.txt`: an S3 Trio64 PCI (`--set
  Video.gfxcard=s3_trio64_pci`), the chip of rust-dos's `svga_s3`, with
  Windows' own driver for it, `S3.dll` 4.10.0.1686. Windows installs that at
  the first start with the card, so the probe ran from the second. It has no
  3D device and no textures in video memory, where the plain surface stands
  in for the texture. This run is with 4 MB (`--set "S3 Trio64
  PCI.memory=4"`), as `svga_s3` has, and one with the 2 MB that is 86Box's
  default gave the same answers. The other parts ran with 2 MB.
- `results-voodoo3-86box.txt`: a Voodoo3 3000 PCI with 3dfx's driver
  1.07.00, `3dfx32v3.dll` 4.12.1.666, at 75 Hz.

| With one flip still to show | ViRGE | Voodoo3 |
|---|---|---|
| `Flip(20h)` | refused | made at once |
| `Flip(0)` | waits for the frame | made at once |
| `GetFlipStatus` | refused | done |
| `Lock` of the buffer still on the screen | waits, or refused | waits, or refused |
| `GetDC` of it | waits | waits |
| `Lock` of a plain surface in video memory | at once | waits, or refused |
| `Lock` of a texture in video memory | at once | waits, with `DDLOCK_DONOTWAIT` too |
| `GetDC` of a plain surface in video memory | at once | waits |
| `Lock` and `GetDC` in system memory | at once | at once |
| `Blt`, `BltFast` to the back buffer | wait, or refused | at once |
| `Clear`, 3D scene | wait | at once |

"Waits, or refused": `Lock` fails through `IDirectDrawSurface7` with
`DDLOCK_DONOTWAIT`, and through the first interface without `DDLOCK_WAIT`.

What the Voodoo3 does here is for this probe's chain, made with
`DDSCAPS_3DDEVICE` at 16 bits. For the chains of 2D games its driver queues
nothing and refuses flips: see `fixtures/probe-flip-chains`.

- **The Voodoo3's queue holds three flips.** The first three of twelve
  return in 10 us, the fourth when the first has shown, and each later one
  after a frame (13.3 ms). `Flip(0)` and `Flip(20h)` do the same: a full
  queue makes a flip wait even with `DDFLIP_DONOTWAIT`.
- **`Lock` waits for the whole queue:** 6 ms on average after one flip, 19
  after two, 31 after three and 40 after four or more.
- **With two back buffers** the ViRGE's driver holds the one that took the
  picture still on the screen: the last, after a plain flip and after one
  that names it. `Lock` of the first and of the front buffer go through at
  once. The Voodoo3's driver refuses all of them.
- **In Grom's order** the ViRGE refused 38, 46 and 48 of the loading
  screen's 48 flips after 0, 1 and 7 frames, and the Voodoo3 none. The
  ViRGE's are more than the second of each two: right after a scene it
  refuses a flip with none pending as well (14 of 24 at the start of twelve
  scenes and flips).

`results-virge-86box-sync.txt` and `results-voodoo3-86box-sync.txt` have
parts 8 and 9:

- **The Voodoo3's driver counts a flip as shown once the retrace has
  begun,** or little later. After `DDWAITVB_BLOCKBEGIN`, `Lock` with
  `DDLOCK_DONOTWAIT` goes through in 21 of 24 rounds, and after
  `DDWAITVB_BLOCKEND` in 19. `Lock` that waits takes 0.5 ms at most, and
  `GetDC` doesn't wait.
- **The ViRGE's driver doesn't,** after either wait: it refuses `Lock`,
  `Blt`, `GetFlipStatus` and the second flip. `Lock` that waits goes
  through about a frame after the flip (the two waits add up to 16.5 ms on
  average).
- **With two threads,** a flip called while the other thread's `Lock` waits
  never fails, on either card. It returns after 4 to 7 ms on average, where
  one called after that `Lock` takes 10 to 19 us, with `DDFLIP_DONOTWAIT`
  too. The second thread unlocks at once here. If it keeps the buffer, the
  flip waits for `Unlock` on both cards (part 10).

`results-virge-86box-more.txt` and `results-voodoo3-86box-more.txt` have
part 10:

- **The Voodoo3** holds the Z buffer as it does a plain surface, and `GetDC`
  waits for the front buffer and a texture too. `Lock` through the older
  interfaces does as through `IDirectDrawSurface7`, and of a texture it
  waits through each, whatever its flags.
  `results-voodoo3-86box-more-dx80a.txt` has the same with DirectX 8.0a.
- **A flip made as a retrace begins** isn't shown for the Voodoo3's `Lock`
  until the next one: it waits 13.3 ms, a frame. The ViRGE refuses such a
  flip, though none is pending.
- **After flips with `DDFLIP_NOVSYNC`** the Voodoo3 refuses `Lock` with
  `DDLOCK_DONOTWAIT`, and one that waits takes 0.3 ms on average and 1 ms
  at most. Behind a flip at the retrace it waits for that one as well, 9 ms
  on average. The ViRGE's takes 9 ms in each case.
- **`GetFlipStatus(DDGFS_CANFLIP)`** says yes on the Voodoo3 after up to six
  flips, though its queue is full after three.
- **A `Lock` refused for a flip** leaves 0 in `lpSurface` on both cards and
  changes nothing else, through `IDirectDrawSurface7`.
- **After a flip and `FlipToGDISurface`** a flip is still pending on both
  cards. On the ViRGE the call waits, 9.5 ms on average, so it is the call's
  own (part 11). On the Voodoo3 it can be the first: the probe doesn't show
  which.
- **After a mode change,** which takes more than 100 ms, a new chain has no
  flip pending on the Voodoo3. On the ViRGE the chain's first call takes
  0.34 s, and the first flip is refused.

`results-virge-86box-draw.txt` and `results-virge-86box-draw-rgb.txt` have
part 11, for the ViRGE only, with its Direct3D device and with the software
one:

- **Only writes to the buffer still on the screen wait.** Blits from it, to
  the front buffer and to a plain surface go through at once.
- **A blit from system memory to that buffer waits whatever its flags,**
  9 ms on average, with `DDBLT_DONOTWAIT` and through the first interface
  with a flag of 0 too. (I take it that Windows makes that copy itself and
  not the driver. The probe doesn't show it.)
- **A scene waits in `EndScene`,** 8 ms on average, with both devices.
  `BeginScene` and `DrawPrimitive` return at once. The software device takes
  179 ms for this scene without a flip, and 188 ms after one.
- **`Clear` waits** 8 ms on average, and a second one right after it takes
  15 us.
- **`GetBltStatus(DDGBS_CANBLT)`** of the buffer still on the screen is
  refused, and of a plain surface it isn't. `DDGBS_ISBLTDONE` never is.
- **`FlipToGDISurface` is a flip itself:** after it `Lock` of the front
  buffer goes through at once, and of the back buffer it is refused.
- **A flip with `DDFLIP_WAIT` made as a retrace begins** returns in 75 us,
  where one that doesn't wait is refused (part 10). `Lock` then waits 16.5
  ms, a whole frame, so a program that waits for the retrace, flips and
  draws gets one frame done every second retrace.
- **A call before the retrace doesn't let the flip be done sooner:** `Lock`
  and the second flip are refused in that retrace and as it ends, whether
  the program asked before it or not, and whatever it asked. The flip is
  done sooner only for a call that waits as the retrace goes by, or for a
  program that asks without a pause (part 12). I take it that the driver
  has to look before the retrace and in it: a `Lock` that begins to wait in
  the retrace waits a whole frame (part 8), and with 0.1 ms between two
  calls, no more than one of them can be in it.
- **A wait that began at a frame's start** ends after the retrace has: the
  next one's end is a whole frame away. The next retrace begins 16.36 ms
  after the frame does and ends 0.07 ms later, and `Lock`, `Blt` and a flip
  that wait take 16.44 ms.
- **A flip of a chain in system memory** takes 35.7 ms wherever in the
  frame it is made, and leaves nothing pending: `GetFlipStatus`, `Lock` and
  `Blt` of both buffers go through at once, and the next flip isn't refused.

`results-virge-86box-rest.txt` and `results-virge-86box-rest-rgb.txt` have
part 12, for the S3 cards only:

- **A program that asks without a pause** gets the buffer or the next flip
  after 7.7 to 9.5 ms on average, so with the retrace and not after a whole
  frame. With 0.1 ms between two calls it is 9.4 to 11.3 ms: some rounds
  miss the retrace.
- **Releasing the chain and making a new one** waits for the flip, and the
  new chain's back buffer is held at once.
- **`Clear` of the Z buffer alone** doesn't wait for a flip.

**The Trio64 does as the ViRGE does with one back buffer.** Parts 8 to 12
(`results-trio64-86box-sync.txt`, `-more`, `-draw-rgb` and `-rest-rgb`) and
the first section of `results-trio64-86box.txt` have the same answers to the
same calls, apart from what the card lacks. The rest of that file differs:

- **With two back buffers** it refuses no flip and holds nothing, and each
  flip takes 35.7 ms, as one of a chain in system memory does on both cards
  (part 11). So I take it that this chain is in system memory, though the
  card has room for it.
- **`BltFast` to the buffer still on the screen** waits after that, 8.4 ms
  on average, with `DDBLTFAST_DONOTWAIT` and through the first interface
  with a flag of 0 too. In the first section `DDBLTFAST_DONOTWAIT` has it
  refused, as on the ViRGE.
- **After a scene no flip is refused.** Its scenes are drawn by the software
  device and take 90 to 100 ms, so the last flip has long shown.

rust-dos's `svga_s3` has such a chain in video memory, and does for it and
for `BltFast` as the ViRGE.

The same probe on rust-dos's built-in Windows 98 SE, with `--deterministic
--cycles 150000`: `results-CARD-rust-dos-main.txt` before the change that
came with it, and `results-CARD-rust-dos.txt` after, with parts 8 and 9 in
`results-CARD-rust-dos-sync.txt` and part 10 in
`results-CARD-rust-dos-more.txt`. The S3's are from a later change, which
made it hold the buffer still on the screen, with parts 11 and 12 in
`results-s3-rust-dos-draw.txt` and `results-s3-rust-dos-rest.txt`. The
Voodoo3 (`svga_voodoo3`) and the ToadForce (`svga_toadforce`) refuse no flip
there. No GeForce was probed: on the ToadForce a flip waits for the last one
as on the Voodoo3, but `Lock` and `GetDC` only wait for the front buffer. The
buffer that the flip takes off the screen goes through at once, as the
ToadForce's display no longer reads it. That is a choice, and departs from
all three cards probed here. The files for the ToadForce are from before
that: there it is held too. What the built-in Windows still does otherwise:

- On the Voodoo3 the second flip already waits for the first, and `Lock`
  for one flip at most: it shows a flip's picture at once, and would never
  show the first of two flips in one frame. A flip's wait ends 5 us after
  the frame's start, when the emulator's display has its picture of it
  (`PICTURE_TAKEN_NS`). The probe can't show when a real monitor does.
- After a flip made during the retrace, `Lock` of the front buffer on the
  ToadForce waits only until that retrace ends. The Voodoo3 waits for the
  next one, as the real one does.
- A `Flip` waits for another thread's `Unlock` as on the real cards
  (`fixtures/probe-ddraw-system-lock`). The results for rust-dos are from
  before that: there it returns `DDERR_SURFACEBUSY` (`887601AE`).
- After a flip with `DDFLIP_NOVSYNC` no surface is held, where the
  Voodoo3's driver holds them for up to 1 ms, or until the flip at the
  retrace before it has shown.
- The ToadForce doesn't hold the buffer that a flip takes off the screen,
  after `FlipToGDISurface` either. Both real cards do.
- Only `svga_s3` and `svga_s3virge` hold the buffer still on the screen, and
  make a flip with `DDFLIP_NOVSYNC` as any other. The plain `svga`, the
  ViRGE/VX, the Vérité and the ATI 3D RAGEs refuse a second flip until the
  first shows, but hold nothing: no card like them was probed.
- On the S3 (`svga_s3`) a scene waits in `BeginScene`, not `EndScene`: it is
  drawn call by call, and must not start on the picture still shown. What a
  program does within a scene therefore comes after the wait, not during it.
- The S3 makes some flips that the real cards refuse. With none pending, one
  that doesn't wait is made in the retrace, and holds its buffer for a frame
  from there, where the real cards refuse it 24 times of 24 and hold
  nothing. It is made right after a `Blt` or a `Clear` too (refused 24 of
  24), after `BltFast` (12 to 19 of 24), after a scene (21 of 24 on the
  ViRGE) and after a mode change. One with `DDFLIP_WAIT` in the retrace
  returns at once, not as it ends.
- While another thread's `Lock` waits on the S3, a flip that doesn't wait is
  refused, and one that does can go first. The `Lock` then waits for that
  flip as well, for up to two frames.
- A flip of a chain in system memory returns at once, and the next one waits
  until the display has shown it. That pace is the emulator's own: the real
  cards take 35.7 ms for each, whatever the display does.
- Releasing a chain on the S3 doesn't wait for its flip. A flip of the new
  chain is refused as on the real cards, but the buffer held is the one in
  the old one's place: after an odd number of flips the new front buffer,
  and not the back one.
- A program that asks for the S3's flip over and over from within the
  retrace, and not before it, gets through as that ends. On the real cards
  I expect that to take a whole frame, as a `Lock` that waits from there
  does.
- The retrace is longer here: the S3 at 800x600 has 0.7 ms from its start to
  the next picture, and 86Box 0.07 ms. So a program that asks for a flip
  with pauses finds the retrace more often.
- Flips with `DDFLIP_NOVSYNC` are held to the display's rate, the frame
  rate cap of the emulator's own.
- The Voodoo3's driver makes a flip at the retrace wait 4 to 12 ms after
  seven with `DDFLIP_NOVSYNC` (Grom's order after 7 frames), and some of the
  flips with `DDFLIP_NOVSYNC` that each have a scene before them, from the
  eighth on. Here neither does.

## Running

Build `flippend.exe` with `build.cmd` in a Visual Studio x86 command prompt,
then run:

```sh
rust-dos-lock shared --name guest-probe-flippend -- \
    python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put flippend.exe='C:\PRB\FLIPPEND.EXE' \
    --run 'C:\PRB\FLIPPEND.EXE' --log 'C:\PRB\FLIPPEND.TXT' --done done \
    --timeout 1700 --out fixtures/probe-flip-pending/results-virge-86box.txt
```

It takes about 15 minutes, and about 3 for each of the `sync`, `more` and
`draw` parts, with `SYNC.EXE`, `MORE.EXE`, `DRAW.EXE` or `DRAWRGB.EXE` in
place of the guest's `FLIPPEND.EXE`. For the Voodoo3 add
`--set Video.gfxcard=voodoo3_3k_pci` and an image with the driver installed.

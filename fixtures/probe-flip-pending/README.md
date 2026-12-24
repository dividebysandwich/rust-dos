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

A fault ends the log with its address. `flippend rgb` takes the software
Direct3D device, and `flippend sync` runs only parts 8 and 9. The `run=`
line of WIN.INI passes no arguments, so the program also goes by its own
name: `SYNC.EXE`.

## Results

Windows 98 SE 4.10.2222 A with DirectX 9.0c in 86Box 6.0 (build 9001), on
the standard machine of `tools/guest_probe.py`:

- `results-virge-86box.txt`: its S3 ViRGE, `S3V.dll` 4.10.0.1681.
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
  screen's 48 flips after 0, 1 and 7 frames, and the Voodoo3 none. A second
  run on the ViRGE refused all 48 each time.

`results-virge-86box-sync.txt` and `results-voodoo3-86box-sync.txt` have
parts 8 and 9:

- **The Voodoo3's driver counts a flip as shown once the retrace has
  begun,** or little later. After `DDWAITVB_BLOCKBEGIN`, `Lock` with
  `DDLOCK_DONOTWAIT` goes through in 21 of 24 rounds (24 of 24 in an
  earlier run), and after `DDWAITVB_BLOCKEND` in 19. `Lock` that waits
  takes 0.5 ms at most.
- **The ViRGE's driver doesn't,** after either wait: it refuses `Lock`,
  `Blt`, `GetFlipStatus` and the second flip. `Lock` that waits goes
  through about a frame after the flip (the two waits add up to 16.5 ms on
  average).
- **With two threads,** a flip called while the other thread's `Lock` waits
  never fails, on either card. It returns after 4 to 7 ms on average, where
  one called after that `Lock` takes 10 to 19 us, with `DDFLIP_DONOTWAIT`
  too. The second thread unlocks at once: what a flip does while it keeps
  the buffer wasn't probed.

The same probe on rust-dos's built-in Windows 98 SE, with
`--deterministic --cycles 150000`: `results-CARD-rust-dos-main.txt` before
the change that came with it, and `results-CARD-rust-dos.txt` after, with
parts 8 and 9 in `results-CARD-rust-dos-sync.txt`. The Voodoo3
(`svga_voodoo3`) and the ToadForce (`svga_toadforce`) refuse no flip there.
No GeForce was probed: the ToadForce waits as the Voodoo3 does, but `Lock`
and `GetDC` only for the buffer on the screen and the front one. What the
built-in Windows still does otherwise:

- On the Voodoo3 the second flip already waits for the first, and `Lock`
  for one flip at most: it shows a flip's picture at once, and would never
  show the first of two flips in one frame. A flip's wait ends 5 us after
  the frame's start, when the emulator's display has its picture of it
  (`PICTURE_TAKEN_NS`). The probe can't show when a real monitor does.
- A flip made during the retrace shows from the frame after that retrace,
  and `Lock` goes through from then.
- With the S3 (`svga_s3`), `Lock`, `GetDC`, blits, 3D drawing and flips
  with `DDFLIP_NOVSYNC` don't wait for a pending flip and aren't refused.
  A flip counts as shown from the next frame's start, not after a whole
  frame. The second flip is refused beside another thread's `Lock` too.
- Flips with `DDFLIP_NOVSYNC` are held to the display's rate, the frame
  rate cap of the emulator's own.
- The Voodoo3's driver makes a flip at the retrace wait after seven with
  `DDFLIP_NOVSYNC` (32 ms, in Grom's order after 7 frames), and flips with
  `DDFLIP_NOVSYNC` that each have a scene before them wait about 6 ms from
  the eighth on. Here neither does.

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

It takes about 15 minutes, and about 3 for the `sync` parts, with
`SYNC.EXE` in place of the guest's `FLIPPEND.EXE`. For the Voodoo3 add
`--set Video.gfxcard=voodoo3_3k_pci` and an image with the driver installed.

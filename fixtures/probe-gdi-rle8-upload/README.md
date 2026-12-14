# RLE8 DIB uploads to device bitmaps

The probe times 128 calls to `SetDIBits` from a synthetic bottom-up
RLE8 bitmap into a compatible bitmap in an 8-bit GDI display mode.
It checks each return value. For nonempty streams it alternates
the first pixel and checks the final color after each batch. The
zero-run stream consists of an immediate end marker. The probe logs
its pixel without assuming a color. A complete log has 11 batches.

Build with Open Watcom for Linux using `build.sh`. Use `BLIT.EXE`
for Win16, or copy `BLIT32.EXE` as `BLIT.EXE` for Win32 on Windows 98.

Install `BLIT.EXE` as `C:\BLIT.EXE` in a copy of the reference disk
and put `run=C:\BLIT.EXE` under `[windows]` in `WIN.INI`. The output is
`C:\BLIT.LOG` and ends with `done`. Use a disk with the video driver
for that machine already installed.

On a Windows 98 SE copy that starts in a different color depth,
build `depth8.c` with the Open Watcom Win32 headers and start
`C:\DEPTH8.EXE` from `WIN.INI` instead. It changes the desktop to
8-bit color and starts `C:\BLIT.EXE` after two seconds. It records
the return value in `C:\DEPTH.LOG`.

```sh
wcl386 -q -bt=nt -l=nt_win -wx -fe=DEPTH8.EXE depth8.c
```

## Measurements and approximation

The Win16 runs used 86Box 6.0 with Windows for Workgroups 3.11 on
a 486DX2/66 with a Diamond Stealth64 PCI (S3 Vision964), 16 MB and
an 800×600 desktop, and Windows 98 SE on a 350 MHz Pentium II with
an S3 ViRGE PCI, 64 MB and a 640×480 desktop. The Win32 run used
the same Windows 98 setup. See the files ending in `-win16.txt` and
`-win32.txt`. Files ending in `-86box.txt` record the original Win16
probe with separate builds per size and no scan count variation.

Requests for 159 and 158 lines both returned 158. The paired batches
took 3533 ms each on the 486, 82 ms each on Win16 on the Pentium II,
and 83 and 86 ms on Win32. The model uses the effective scan count.

On the 486 the empty stream and 1×1 each cost about 7.5 ms per call.
Subtracting this from the 28-run batches gives about 306 ns per pixel
at 416×158 and 340 ns at 192×96. The estimate uses 310 ns. On the
Pentium II both 1×1 batches took 3 ms, about 24 µs per call. After
subtracting that cost the Win32 28-run batches give about 9.5 and
13.5 ns per pixel. The estimate uses 10 ns for both interfaces.

These rates favor the larger image. They count pixels supplied by
the stream and assume linear cost between empty and full coverage.
They omit packet overhead and driver differences. The Pentium II
Win16 results in particular vary even for identical input. The first
416×158 batch with 28 runs took 290 ms and the repeat took 82 ms.
Neither exact timing nor equivalent Win16 and Win32 performance on
other machines follows from these measurements.

## Sparse streams and partial requests

The main probe uses fresh bitmaps. Its empty case cannot distinguish
preserving pixels from clearing them. For the separate Win16 check,
copy `SPARSE.EXE` as `BLIT.EXE` on the same 486. It fills the bitmap
white and checks the first pixel of the top and bottom rows before
and after each batch. Both batches request all 158 lines. One stream
ends immediately and the other ends after 79 complete rows.

In `results-wfw311-sparse.txt`, the top pixel stayed white in both
cases. The bottom pixel stayed white for the empty stream and turned
black for the half image. The existing emulator copies zero-filled
pixels over skipped areas in this case. This timing change leaves
that rendering discrepancy unresolved.

The half image took 2248 ms per batch, close to the midpoint between
962 ms for the empty stream and 3533 ms for the full image. This
supports interpolation for this pattern on the 486. Other patterns
and intermediate coverage on the Pentium II remain unmeasured.

The Rust tests check approximate model values and equal charges for
clamped and exact requests. Requests for fewer scans keep the previous
timing behavior. The probe does not establish their native cost.

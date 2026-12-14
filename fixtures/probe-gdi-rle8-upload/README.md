# RLE8 DIB uploads to device bitmaps

The Win16 probe times `SetDIBits` from a synthetic bottom-up RLE8
bitmap into a compatible bitmap on an 8-bit desktop. It runs 128
uploads with 8, 28 and 48 encoded runs per row. It checks the
returned line count for every upload, changes the first color
index each time, and checks alternating white and black pixels
after each batch. There are no game files in the probe.

Build with Open Watcom for Linux using `build.sh`. With Open Watcom
already set up in the shell, the Win16 program can also be built
directly.

```sh
wcl -q -bt=windows -l=windows -ms -wx -fe=BLIT.EXE upload.c mmsystem.lib
```

The dimensions default to 416×158. Add `-dWIDTH=192 -dHEIGHT=96`
for the smaller probe, or copy the build script's `BLITSM.EXE` to
the guest as `BLIT.EXE`.

Install `BLIT.EXE` as `C:\BLIT.EXE` in a copy of the reference disk
and put `run=C:\BLIT.EXE` under `[windows]` in `WIN.INI`. The output is
`C:\BLIT.LOG` and ends with `done`. Use a disk with the video driver
for that machine already installed.

- Windows for Workgroups 3.11 in 86Box 6.0 on a 486DX2/66 with a
  Diamond Stealth64 PCI (S3 Vision964), 16 MB and an 800×600, 8-bit
  desktop. The 28- and 48-run batches took about 28 and 29 ms per
  upload at 416×158, and about 14 and 15 ms at 192×96.
- Windows 98 SE in 86Box 6.0 on a 350 MHz Pentium II with an S3
  ViRGE PCI, 64 MB and a 640×480, 8-bit desktop. The 28- and 48-run
  batches took about 0.64 and 0.78 ms per upload.

On a Windows 98 SE copy that starts in a different color depth,
build `depth8.c` with the Open Watcom Win32 headers and start
`C:\DEPTH8.EXE` from `WIN.INI` instead. It changes the desktop to
8-bit color and starts `C:\BLIT.EXE` after two seconds. It records
the return value in `C:\DEPTH.LOG`.

```sh
wcl386 -q -bt=nt -l=nt_win -wx -fe=DEPTH8.EXE depth8.c
```

The 486 timing model approximates the difference between the two
sizes as a fixed call cost plus time per pixel. The Pentium II model
uses the two larger run counts at 416×158 to estimate a per-pixel
cost. These are estimates for complete 8-bit uploads. The results
vary with the encoded runs even at the same dimensions.

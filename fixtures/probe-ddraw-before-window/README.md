# Video memory before the first window shows

On `machine=svga` and `svga_s3` the built-in Windows lost what a program
put in DirectDraw surfaces in video memory before its first window
showed, and the program drew it black. The desktop's display mode was set
only when the first window showed, and setting it clears video memory. An
S3's frame buffer isn't enabled before it, so there a Lock even read
FFFFFFFF back.

`ddearly.c` makes a window that doesn't show, the primary surface and a
64x64 surface in video memory, all with DDSCL_NORMAL. It fills the second
surface, reads it back, shows the window and reads the surface again.
Then it draws it on the screen with Blt, fills it again and draws it once
more, with the screen's pixel read through GetPixel. `build.cmd` builds
it, and it writes its log to `C:\PRB\DDEARLY.TXT`.

The real system's logs are from Windows 98 SE in 86Box 6.0, run with
`tools/guest_probe.py`:

- `results-win98se-virge-86box.txt`: an S3 ViRGE with Windows' own driver
  and DirectDraw.
- `results-win98se-dx8a-voodoo3-86box.txt`: a Voodoo 3 3000 with 3dfx's
  driver 4.11.01.1151, and DirectX 8.0a.

They are the same: the surface has its pixels before and after the window
shows, it isn't lost, and Blt draws them. `results-rust-dos-svga.txt` and
`results-rust-dos-s3.txt` are rust-dos's, the same but for the colour of
the screen's pixel: its desktop has 32 bits a pixel. The real ones' colour
is none that the surface's bytes give at 16 or 32 bits, so their desktops
had 8, with a palette. The probe doesn't log the mode.

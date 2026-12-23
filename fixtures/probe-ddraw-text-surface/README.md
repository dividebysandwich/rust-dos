# The rows of a system memory surface whose caps don't say what it is

Midtown Madness draws each text of a race on a DirectDraw surface of its
own. It sets a full-screen mode of 640x480 at 16 bits, makes a surface as
large as the text with DDSCAPS_SYSTEMMEMORY alone, draws on it with GDI
and locks it. It then copies the surface's rows as if each were the width
times two bytes long, and doesn't read `lPitch`. With rows rounded up to 4
bytes that is right for every even width. rust-dos rounded them up to 8, and
texts of widths such as 58 pixels came out slanted into stripes: "Place",
and the numbers after "Place" and "Check" (#5055).

`ddtext.c` logs the pitch that Windows gives such surfaces, next to those
with other caps. For IDirectDraw, IDirectDraw2 and IDirectDraw4, in a
window and in full-screen modes of 8, 16 and 32 bits, it makes surfaces of
1 to 17 pixels and six larger widths, 16 rows high. It draws a text on
each, locks it and logs the pitch. The first of each row also has the caps
that GetSurfaceDesc gives, and `(+4)` after a pitch says that the pixels
start 4 bytes after a multiple of 8.

## Results

All four logs are from Windows 98 SE in 86Box:

- `results-win98se-dx61-virge-86box.txt` and
  `results-win98se-dx7-virge-86box.txt`: an S3 ViRGE with DirectX 6.1 and
  DirectX 7. The card has no 32-bit mode;
- `results-win98se-dx61-v3-86box.txt`: a Voodoo 3 3000 PCI with DirectX
  6.1 and 3dfx's driver 4.11.01.1151. The log's second line has the version
  from the registry, 4.07.00.0716 in this image, whose DirectDraw is
  DirectX 6.1's, 4.6.3.518;
- `results-win98se-dx7-v3-86box.txt`: the same card with DirectX 7 and
  3dfx's driver 4.12.01.0666.

They agree at 8, 16 and 32 bits, through every interface and in a window or
not:

| Caps | Rows are rounded up to |
|---|---|
| SYSTEMMEMORY, alone or with 3DDEVICE or OWNDC | 4 bytes |
| SYSTEMMEMORY with OFFSCREENPLAIN, TEXTURE or ZBUFFER | 8 bytes |
| VIDEOMEMORY, or no caps, on the ViRGE | 8 bytes |
| VIDEOMEMORY, or no caps, on the Voodoo3 | 16 bytes |

GetSurfaceDesc gives the caps back as they were asked for, so a surface
with SYSTEMMEMORY alone doesn't become an offscreen plain one.

## What rust-dos does

`results-rust-dos-main.txt` is from rust-dos 407b0836c with a Voodoo3, where
every surface's rows are rounded up to 8 bytes.
`results-rust-dos-branch.txt` is from the build that rounds the first row of
the table up to 4. In full screen at 8, 16 and 32 bits, main gives three of
the seven combinations of caps in system memory other rows than Windows 98
SE does, through each interface and at each depth. The branch gives all
seven the same. The window's lines can't be compared one to one: the images'
desktop has 8 bits a pixel and rust-dos's 16. A system memory surface with
any other caps, such as BACKBUFFER, wasn't probed and keeps rows of 8. 24
bits, a pixel format other than the screen's, and SetSurfaceDesc without a
pitch weren't probed either and follow the table. Still different from
Windows 98 SE: video memory surfaces on the Voodoo3 (#4145), and where the
small surfaces' pixels start.

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --put 'fixtures/probe-ddraw-text-surface/ddtext.exe=C:\PRB\DDTEXT.EXE' \
        --run 'C:\PRB\DDTEXT.EXE' --log 'C:\PRB\DDTEXT.TXT' \
        --done done --timeout 600 --out OUT

Add `--set Video.gfxcard=voodoo3_3k_pci` for an image with 3dfx's driver.
For rust-dos, replace `--image` with `--no-86box --rust-dos PROGRAM
--rust-dos-set machine=svga_voodoo3`, and `--out` with `--rust-dos-out`.

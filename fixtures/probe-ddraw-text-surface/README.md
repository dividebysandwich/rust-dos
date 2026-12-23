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
with other caps. For IDirectDraw, IDirectDraw2, IDirectDraw4 and
IDirectDraw7, in a window and in full-screen modes of 8, 16, 24 and 32
bits, it makes surfaces of 1 to 17 pixels and six larger widths, 16 rows
high. It draws a text on each, locks it and logs the pitch. The first of
each row also has the caps that GetSurfaceDesc gives, and `(+4)` after a
pitch says that the pixels start 4 bytes after a multiple of 8. Through the
last two interfaces it also asks for a pixel format of 8, 16, 24 and 32
bits, and gives the surface memory with SetSurfaceDesc, described in five
ways. A failure is logged as its code.

`ddgive.c` goes further into SetSurfaceDesc, in a mode of 16 bits: 20
descriptions, some of them one after another, and surfaces that
CreateSurface gave memory and a pitch. It also makes surfaces with
BACKBUFFER, 3DDEVICE and OWNDC in pairs.

## Results

The logs of `ddtext.c` are from Windows 98 SE in 86Box. The first lines of
each have the versions of the system's files:

| Log | Card | DDRAW.DLL | Driver |
|---|---|---|---|
| `results-win98se-dx61-virge-86box.txt` | S3 ViRGE | 4.6.3.518 | Windows' own |
| `results-win98se-dx7-virge-86box.txt` | S3 ViRGE | 4.7.0.700 | Windows' own |
| `results-win98se-dx61-v3-86box.txt` | Voodoo 3 3000 PCI | 4.6.3.518 | 3dfx's 4.11.1.1151 |
| `results-win98se-dx7-v3-86box.txt` | Voodoo 3 3000 PCI | 4.7.0.700 | 3dfx's 4.12.1.666 |
| `results-win98se-dx9c-v3-86box.txt` | Voodoo 3 3000 PCI | 4.9.0.904 | 3dfx's 4.11.1.1151 |

The DirectX version on the second line is the registry's, which the images'
earlier installs left: only the DLL's tells 6.1 from 7. IDirectDraw7 is in
DirectX 7 and later. The ViRGE has no mode of 32 bits, and 3dfx's newer
driver none of 24.

`ddgive.c` ran on the first and the last of these machines
(`setdesc-win98se-*.txt`), with the same results but for the screen's format
and IDirectDraw7.

The logs agree in every mode, through every interface and in a window or
not:

| Caps | Rows are rounded up to |
|---|---|
| SYSTEMMEMORY, alone or with 3DDEVICE, OWNDC or both | 4 bytes |
| SYSTEMMEMORY with BACKBUFFER, alone or with 3DDEVICE or OWNDC, which only IDirectDraw takes | 4 bytes |
| SYSTEMMEMORY with OFFSCREENPLAIN, TEXTURE, or ZBUFFER of 16 or 32 bits | 8 bytes |
| VIDEOMEMORY, or no caps, on the ViRGE | 8 bytes |
| VIDEOMEMORY, or no caps, on the Voodoo3 | 16 bytes |

- GetSurfaceDesc gives a system memory surface's caps back as they were
  asked for, so one with SYSTEMMEMORY alone doesn't become an offscreen
  plain one.
- Surfaces with rows of 4 take no pixel format but the screen's, and fail
  with 88760091h for another. The probe's 16-bit format is 5-6-5, which the
  ViRGE refuses in its 16-bit mode and the Voodoo3 takes. Offscreen plain
  surfaces and textures take all four formats, with rows of 8.
- SetSurfaceDesc needs the memory. It takes a width and a pitch only
  together, and fails with DDERR_INVALIDPARAMS for one without the other. A
  height can come with them or alone. The pitch has to be a multiple of 4,
  but can be shorter than a row.
- Without a pitch the surface keeps the one it has, from CreateSurface or
  an earlier SetSurfaceDesc, also with a format of other bits.
- SetSurfaceDesc's format follows the rule above: one that isn't the
  screen's fails with 88760091h for a surface with rows of 4.

## What rust-dos does

`results-rust-dos-main.txt` is from rust-dos 407b0836c with a Voodoo3, where
every surface's rows are rounded up to 8 bytes.
`results-rust-dos-branch.txt` is from the build that rounds the first two
rows of the table up to 4 and takes SetSurfaceDesc's widths and pitches as
above. Of the 480 rows in full screen that they share with the Voodoo3's
log with DirectX 9.0c, main gives 231 other pitches or errors and the branch
54. Of these 54, 24 are video memory surfaces, whose rows rust-dos rounds
up to 8 on this card too (#4145). The other 30 are:

- a z-buffer of 24 bits, which Windows refuses and rust-dos makes;
- in a mode of 32 bits, a format that isn't the screen's for a surface with
  rows of 4, which rust-dos takes (#4479).

These counts leave out where the pixels of the small surfaces start, which
isn't 4 bytes after a multiple of 8 in rust-dos, and GetDC. Windows fails it
with 88760249h for a surface of 8 bits in a mode of 16 or 32, and rust-dos
doesn't.

`setdesc-rust-dos-branch.txt` is the branch's log of `ddgive.c`. 12 of the
288 lines that it shares with the Voodoo3's differ, all for a pitch shorter
than a row, which Windows takes and rust-dos doesn't (#5115). Eight give one
to SetSurfaceDesc, and rust-dos fails. Four give a wider format without a
pitch, for which Windows keeps the old pitch and rust-dos makes a new one.

## Running it

`build.cmd` builds both with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --put 'fixtures/probe-ddraw-text-surface/ddtext.exe=C:\PRB\DDTEXT.EXE' \
        --run 'C:\PRB\DDTEXT.EXE' --log 'C:\PRB\DDTEXT.TXT' \
        --done done --timeout 600 --out OUT

Add `--set Video.gfxcard=voodoo3_3k_pci` for an image with 3dfx's driver.
`python fold.py OUT` folds the log's equal rows and neighbouring widths, as
in the logs of `ddtext.c` here: `9-16:16` says that each width from 9 to 16
gave a pitch of 16. For rust-dos, replace `--image` with `--no-86box
--rust-dos PROGRAM --rust-dos-set machine=svga_voodoo3`, and `--out` with
`--rust-dos-out`. `DDGIVE.EXE` runs in the same way and writes
`C:\PRB\DDGIVE.TXT`.

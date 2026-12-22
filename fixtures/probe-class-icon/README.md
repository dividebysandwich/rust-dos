# The small icon of a window that gives only a big one

What a caption shows for a class or a WM_SETICON with a 32 by 32 icon
alone, for `small_of` in `src/win32/user32/resource.rs` and `small_copy`
in `src/win32/user32/paint.rs`. `fixtures/probe-caption-icon` has the
windows that give a small icon too.

`icon.c` is built as a Win32 and as a Win16 program. At 16, 8, 24 and 32
bits it shows a window for each icon that `icons.py` makes, with the icon
in the class and by WM_SETICON (ICON_BIG), and logs the 16 by 16 pixels of
the caption's icon, active and inactive. It also logs CopyImage's 16 by 16
copy. `results-win98se.txt` is from Windows 98 SE in 86Box, with the
Voodoo3 3000 PCI (driver 4.11.01.1151) and the S3 ViRGE, which has no 32
bits. `results-win95.txt` is from Windows 95 OSR 2.5 with the Voodoo3 at
16 and 8 bits. `pack.py` made both from the logs.

- **A group with a 16 by 16 image** (icon 5): the caption shows that
  image, at all depths. Of two, one with 16 colours and one with 256 (icon
  7), it shows the first at 8 bits and the second at 16, 24 and 32.
- **A group with a 32 by 32 image alone** (icons 1 to 3, 6 and 8): each
  pixel is the average of a 2 by 2 block of the image's own colours,
  rounded down. On Windows 98 SE the first row is the average of the
  block's lower row alone.
  - At 24 and 32 bits that is the pixel.
  - At 16 bits a channel's level is the average's, plus 1 unless the
    level is 0, up to the highest.
  - At 8 bits each channel is rounded down to a multiple of 51, and the
    pixel is the nearest of the 20 static colours. On Windows 98 SE the
    picture is also one pixel too far to the right: the first column has
    the last pixels of the rows below, and is black in the last row. The
    mask isn't moved.
- **A colour on a transparent pixel** is XORed into the caption's bar at 8,
  24 and 32 bits: one that lay under the mask (icon 8), and at 8 bits on
  Windows 98 SE one that moved there with the picture (icon 6). At 8 bits
  the pixels' values are XORed. At 16 bits the result of icon 8 is another
  one, which rust-dos doesn't follow (#5025).
- **The mask**, and a two-colour icon's image (icon 4), are the AND of the
  block's four bits.
- A Win16 program gives the same as a Win32 one, and WM_SETICON (icons 1,
  2 and 5) the same as the class.
  After RegisterClass, GCL_HICONSM isn't 0. After WM_SETICON with ICON_BIG,
  WM_GETICON gives no small icon.
- CopyImage differs from it at each depth (#4574).

At 16 bits rust-dos has 5-6-5 pixels. The ViRGE's driver has 5-5-5, so
there the levels differ by one at some pixels. Most of icon 7's 256 colours
differ by a level at 16 bits too: rust-dos cuts them off where Windows
rounds. GCL_HICONSM stays 0 in rust-dos. An icon that came from no resource
is averaged from its bitmap, which has the desktop's colours.

Not measured: Windows 95 at 24 and 32 bits, a class whose hIconSm is a 32
by 32 icon, icons of other sizes or from no resource, icons 6 to 8 on
Windows 95 and with the ViRGE, a desktop with a palette that a program
realized, a group with its 256-colour image before the 16-colour one or
with a two-colour one, and one with two 32 by 32 images.

The test `win32_small_icon_tests` compares icons 1, 2, 3 and 5 with the
Voodoo3's results of both versions, and icons 6 and 7 with those of
Windows 98 SE.

## Running it

Make the icons with `python icons.py`. Build with Open Watcom, with
`INCLUDE` set to its `h` and `h/win` folders for the Win16 program, and `h`
and `h/nt` for the Win32 one:

```sh
wcl -bt=windows -l=windows -zW -ml -fe=icon16.exe icon.c
wrc -bt=windows test.rc icon16.exe
wcl386 -bt=nt -l=nt_win -fe=icon32.exe icon.c
wrc -bt=nt test.rc icon32.exe
```

Then on Windows 98 SE, with `--set Video.gfxcard=voodoo3_3k_pci` for an
image with the Voodoo3's driver:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "icon32.exe=C:\ICON32.EXE" --put "icon16.exe=C:\ICON16.EXE" \
    --run 'C:\ICON32.EXE' --log 'C:\ICON.TXT' --done done \
    --timeout 240 --work WORK --out OUT
```

Windows 95 changes the depth only by a restart, so 16 bits is the depth
the image has. For 8 bits, also `--put` a file with the text `8` as
`C:\DEPTH.TXT`: the program then sets that depth, restarts Windows after
20 seconds and measures it alone.

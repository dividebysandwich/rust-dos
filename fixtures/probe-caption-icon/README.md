# A 32-pixel icon at caption size

LEGO Island CONFIG and Infestation's display selector both load a
two-size icon group with LoadIconA, then pass the same handle to
WM_SETICON for ICON_BIG and ICON_SMALL. Neither uses the implicit
small copy that Windows makes from a class icon. #4836 covers the
resulting 16 by 16 image. The class copy is separate (#4574).

## Running the probe

From an x86 Visual Studio developer prompt, use an empty build folder
and run this directory's `build.cmd` by path. It makes a synthetic
4-bit test resource with black and white stripes, coloured pixels
and an irregular mask in the 32-pixel image. The 16-pixel image is
green so that selecting that resource cannot mimic scaling.

Use `tools/guest_probe.py` with a private Windows 98 SE guest under
the shared run lock. Put CAPTION.EXE on C:, run it from WIN.INI and
read CAP.TXT through the line `done`. The two reference runs used the
S3 ViRGE and the Voodoo3 3000 PCI with driver 4.11.01.1151. The
program requests a 16-bit desktop with solid caption bars in the
disposable guest and restores the original display mode.

For an optional local check, `build.cmd /DCOMPARE_LOCAL` also tries
FIRST.ICO and SECOND.ICO on the guest C: drive as 32-pixel images.
These are private user inputs, outside the two synthetic reference
logs. Each extra run prints counts only. No icon files are included.

## Reading the counts

Each caption is a normal overlapped window. Mode 0 has a class icon.
Mode 1 sets just ICON_BIG. Mode 2 sets ICON_BIG and ICON_SMALL, and
mode 3 sets just ICON_SMALL. The big and small numbers test whether
WM_GETICON returned the supplied handle. The last two trials use
DrawIconEx with DI_NORMAL on a compatible bitmap and a 24-bit DIB
section. All small images are 16 by 16.

The translated trial sets the viewport origin to (3,5) and draws at
(2,1) under a clip. It checks all 144 pixels inside the device bounds
[8,20) by [8,20) against the same part of the uncut drawing, and all
612 pixels outside against the original white background. This checks
a translation. No scaling, shear or metafile playback is inferred.

The probe draws the full icon against black and white. Black gives
the colour bits. XOR of the two pictures gives the mask bits. It
then counts mismatches across all 256 small pixels for each proposed
rule. Rows 0 to 3 pick a single mask bit at top left, top right,
bottom left and bottom right of each 2 by 2 block respectively. Row
4 takes the AND of all four bits and row 5 the OR. Each row gives
the four colour choices in that same corner order. `direct_diff`
compares the caption with DrawIconEx on matching background colours.

Only mask row 4 matches for the explicit small icon. Both cards
use odd rows. On a window or compatible bitmap Voodoo3 picks even
columns and the ViRGE picks odd columns. Both pick odd columns into
a 24-bit DIB section. These are zero-based coordinates from the top
left. Neither mode 0 nor mode 1 matches any single colour corner.
The explicit result does not specify their reduction algorithm.

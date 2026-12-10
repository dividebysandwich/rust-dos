# Probe: ChangeDisplaySettingsA with a size or depth of 0

Trudy's Time & Place House (Edmark, 1995) quits with
`ChangeDisplaySettingsA` and a DEVMODEA whose `dmFields` are
`DM_PELSWIDTH | DM_PELSHEIGHT` and whose sizes are 0x0, flags 0, to put
the desktop's mode back (#3713). `cds0.c` makes that call and others
like it on Windows 98, each with `CDS_TEST` and then for real, and logs
the screen's size and depth after each. Each call it checks starts from
800x600, at the desktop's depth and then at 16 bits, so that it shows
which of the size and the depth go back to the desktop's.

Build it with `build.cmd` from an x86 developer command prompt of Visual
Studio 2019, and run it with `tools/guest_probe.py`:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --86box 86BOX.EXE \
        --put fixtures/probe-change-display-settings-zero-size/cds0.exe='C:\CDS0\CDS0.EXE' \
        --run 'C:\CDS0\CDS0.EXE' --log 'C:\CDS0\CDS0.TXT' --done done \
        --out fixtures/probe-change-display-settings-zero-size/results-win98se-86box.txt \
        --rust-dos RUST-DOS --rust-dos-out RESULTS

## Results

- `results-win98se-86box.txt`: Windows 98 SE in 86Box, its desktop at
  640x480 and 8 bits. Every call returns `DISP_CHANGE_SUCCESSFUL` (0),
  with and without `CDS_TEST`. A width or height that `dmFields` leaves
  out or gives as 0 makes the size the desktop's 640x480, and a depth
  left out or given as 0 makes the depth the desktop's 8 bits, whatever
  the screen's mode was. The other values stay as given: from 800x600
  at 16 bits, 800x600 with a depth of 0 gives 800x600 at 8 bits, and a
  width of 640 or a height of 600 alone, at 16 bits, gives 640x480 at
  16 bits. No fields at all give 640x480 at 8 bits.
- `results-rust-dos-main.txt`: rust-dos main at 83c8abc2c. A size or
  depth of 0 returns `DISP_CHANGE_BADMODE` (-2) and leaves the mode as
  it is. A value left out keeps the screen's, so no fields keep 800x600,
  and a width of 640 alone asks for 640x600 and is refused with -2.
- `results-rust-dos-branch.txt`: this branch, which matches Windows 98
  SE's results apart from the depth, which is the built-in desktop's 32
  bits.

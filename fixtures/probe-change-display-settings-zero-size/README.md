# Probe: ChangeDisplaySettingsA with a size or depth of 0

Trudy's Time & Place House (Edmark, 1995) quits with
`ChangeDisplaySettingsA` and a DEVMODEA whose `dmFields` are
`DM_PELSWIDTH | DM_PELSHEIGHT` and whose sizes are 0x0, flags 0, to put
the desktop's mode back (#3713). `cds0.c` makes that call and others
like it on Windows 98, each with `CDS_TEST` and then for real, and logs
the screen's size and depth after each.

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
  640x480 and 8 bits. A 0 in any size or depth that `dmFields` names
  returns `DISP_CHANGE_SUCCESSFUL` (0), with and without `CDS_TEST`,
  and the call puts the desktop's mode back: 0x0, 0x600, 800x0, and a
  depth of 0 alone each go from 800x600 back to 640x480 at 8 bits.
- `results-rust-dos-main.txt`: rust-dos main at 83c8abc2c. Each of
  those calls returns `DISP_CHANGE_BADMODE` (-2) and leaves the mode as
  it is.
- `results-rust-dos-branch.txt`: this branch, which matches Windows 98
  SE's results apart from the depth, which is the built-in desktop's 32
  bits.

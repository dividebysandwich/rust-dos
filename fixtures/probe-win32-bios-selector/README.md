# Win32 BIOS data selector

The probe makes the same SciTech PM/Pro calls that WinQuake uses to get
and read a BIOS data selector. It also checks selectors based at zero,
the BIOS data area and the colour text buffer. The descriptor and
whether the read succeeded are logged. The read values are discarded.

Run `build.cmd` from this folder with OpenWatcom on `PATH` to build
`bdaprob2.exe`.

Run the probe from the repository root in Git Bash or a POSIX shell.
`GAME` is the GOG Quake installation matching `fixtures/winquake/files.json`.
Compare the log at `RESULTS` with `results-win98se-86box.txt`. Selector
numbers can differ, and the final read should succeed. Run without a
disc in D: so that the probe's attempt to change the current directory
doesn't affect where PM/Pro finds its 16-bit DLL:

```sh
rust-dos-lock shared --name probe-bios-selector -- python tools/guest_probe.py \
  --kind windows --image WIN98SE.IMG --86box 86BOX \
  --put 'fixtures/probe-win32-bios-selector/bdaprob2.exe=C:\BDA\BDAPROB2.EXE' \
  --put 'GAME/pmpro16.dll=C:\BDA\PMPRO16.DLL' \
  --put 'GAME/pmpro32.dll=C:\BDA\PMPRO32.DLL' \
  --run 'C:\BDA\BDAPROB2.EXE' --log 'C:\BDAPROB2.TXT' \
  --settle 25 --out RESULTS --work WORK
```

The results are from Windows 98 SE on the standard AX6BC machine in
86Box 6.0. Selector numbers vary with allocations. The probe reads
linear `410h` using base `0` plus offset `410h` and again using base
`400h` plus offset `10h`. Both segmented reads work, as does the read
through the selector returned by `_PM_getBIOSSelector`. The ordinary
Win32 data segment is expand-down and the same linear address faults
through it before, during and after the selector's use. The selector
for colour text memory also works.

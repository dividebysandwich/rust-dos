# Selector 0040h for a Win16 program on Windows 98 SE

This probe was for #3664. The setup of The Magic School Bus Explores
the Human Body (1995) runs an "Animation Compatibility Test", whose
code sets a video mode the DOS way: it loads 40h into ES, changes the
equipment bits of the BIOS data area at ES:10h, calls INT 10h and puts
the bits back. It doesn't use KERNEL's `__0040H`. The built-in Windows
had no selector 0040h, and the setup ended with a general protection
fault. The probe asks Windows 98 SE what selector 0040h is.

`sel40.c` runs as `C:\PRB\SEL40.EXE` and logs to `C:\PRB\SEL40.TXT`:
GetVersion and GetWinFlags; what GetProcAddress gives for KERNEL's
`__0040H`; for selector 0040h and for `__0040H`'s selector,
GetSelectorBase, GetSelectorLimit, LAR's access rights, LSL's limit,
VERR and VERW, and the words at 10h and 13h and the byte at 49h read
through it; then a write of the equipment word back through 0040h.

`build.sh` builds `SEL40.EXE` with Open Watcom 2.0 (set `WATCOM` to its
folder) and marks it for Windows 3.10.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program on the `run=` line of `WIN.INI`.
Its log is `results-win98se-86box.txt`, with CRLF turned into LF.

```
rust-dos-lock shared --name guest-probe-sel40 -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put SEL40.EXE='C:\PRB\SEL40.EXE' \
    --run 'C:\PRB\SEL40.EXE' --log 'C:\PRB\SEL40.TXT' --done done \
    --out results-win98se-86box.txt --rust-dos path/to/rust-dos.exe
```

## What it shows

- Selector 0040h is a data segment at level 3 (LAR's access byte F3h:
  present, writable, accessed) with a limit of 2FFh, and VERR and VERW
  pass. GetSelectorLimit gives its limit, 2FFh, and GetSelectorBase
  gives 0 for it. The three values read through it are those read
  through `__0040H`'s selector, whose base is 400h, so its base is 400h
  too: it covers linear 400h to 6FFh.
- A write through it works.
- `__0040H` is another selector (a number that changes between runs),
  an LDT selector with base 400h and a limit of FFFFh.
- The values read from the BIOS data area, the version and the flags
  belong to the machine and the run.

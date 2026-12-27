# `AddFontResourceA` and `RemoveFontResourceA` on Windows 98 SE

This probe was written for #4377 / #4378. Monopoly 2 (Japan) calls
`GDI32.AddFontResourceA` on standard Windows `.FON` files (`vgasys.fon`,
`vgafix.fon`, `vgaoem.fon`, `sserife.fon`, `coure.fon`) under
`C:\WINDOWS\FONTS` and by bare filename; when `AddFontResourceA` returns
0, startup crashes. The probe measures how Windows 98 SE handles
`AddFontResourceA` and `RemoveFontResourceA` for standard `.FON`/`.TTF`
files, cross-form add/remove, repeated removes, edge cases, and bare-name
directory search order.

`probe.c` writes to `C:\PROBE\OUT.TXT`:

- all `*.FON` files in `C:\WINDOWS\FONTS` (`FindFirstFileA`), with size
  and attributes;
- `AddFontResourceA` and `RemoveFontResourceA` return values and
  `GetLastError()` (after `SetLastError(0)`) for full paths under
  `C:\WINDOWS\FONTS\` and bare filenames;
- cross-form add/remove (add full path then remove bare name, and vice
  versa);
- repeated `RemoveFontResourceA` calls on pre-installed `vgasys.fon` and
  `sserife.fon`;
- edge cases (`""`, `NULL`, `"."`, `"C:\WINDOWS\FONTS"`, `"MISSING.FON"`,
  `"WIN.INI"`, `"KERNEL32.DLL"`, `"C:\WINDOWS\SYSTEM\KERNEL32.DLL"`, and
  a 2-byte `"MZ"` file `FAKE.FON`);
- bare-name search order across `C:\PROBE` (CWD), `C:\WINDOWS\FONTS`,
  `C:\WINDOWS`, and `C:\WINDOWS\SYSTEM`, using copies of `VGASYS.FON`
  (1 font) and `COURE.FON` (3 fonts) under unique `P4378*.FON` names;
- `done` at the end.

`build.sh` builds `PROBE.EXE` with MinGW-w64's i686 compiler, without
the C library, with subsystem and OS version 4.0.

## The run

`results-win98se-86box.txt` is its log from Windows 98 SE in 86Box, with
CRLF turned into LF. Build `PROBE.EXE` into a temporary location and run
it with `tools/guest_probe.py`:

```
sh build.sh /tmp/PROBE.EXE
rust-dos-lock shared --name guest-probe-add-font-resource -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put /tmp/PROBE.EXE='C:\PROBE\PROBE.EXE' \
    --run 'C:\PROBE\PROBE.EXE' --log 'C:\PROBE\OUT.TXT' --done done \
    --out fixtures/probe-add-font-resource/results-win98se-86box.txt
```

## Results

- **19 `.FON` files** exist in `C:\WINDOWS\FONTS` on a default Windows 98
  SE install (all with `FILE_ATTRIBUTE_HIDDEN`, `0x2`), including
  `VGASYS.FON`, `VGAFIX.FON`, `VGAOEM.FON`, `SSERIFE.FON`, `SERIFE.FON`,
  `COURE.FON`, `SMALLE.FON`, `SYMBOLE.FON`, and `MODERN.FON`. `roman.fon`
  and `script.fon` are absent (`add=0`, `err=2`).
- **Pre-installed fonts return `1` on re-add** (both full path and bare
  name), while a newly loaded copy of `COURE.FON` under a fresh name
  returns `3` (its `RT_FONT` count) and a fresh copy of `VGASYS.FON`
  returns `1`.
- **Cross-form add/remove shares the same entry**: adding by full path
  and removing by bare name (and vice versa) both succeed (`ret=1`).
- **Repeated remove on pre-installed fonts**: `vgasys.fon` and
  `sserife.fon` each start with refcount 1, so the first unmatched
  `RemoveFontResourceA` returns `1` (`err=0`) and subsequent calls return
  `0` (`err=0`).
- **Bare-name search order**: `C:\WINDOWS\FONTS` is searched first (beats
  CWD, `C:\WINDOWS\SYSTEM`, and `C:\WINDOWS`), followed by CWD
  (`C:\PROBE`, which beats `C:\WINDOWS\SYSTEM` and `C:\WINDOWS`), then
  `C:\WINDOWS\SYSTEM` (beats `C:\WINDOWS`), then `C:\WINDOWS`.
- **Edge cases**: `NULL`, invalid files (`WIN.INI`, 2-byte `"MZ"`
  `FAKE.FON`), directories (`"."`, `"C:\WINDOWS\FONTS"` -> `err=5`),
  empty string (`""` -> `err=161`), and missing files (`"MISSING.FON"` ->
  `err=2`) all return `0` from `AddFontResourceA`.

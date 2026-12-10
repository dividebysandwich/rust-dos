# Numbers in profile files on Windows 98 SE

This probe was for the setup of Star Wars: Force Commander (LucasArts,
2000). Its InstallShield script reads the size of each file group from
the disc's `SETUP.INI` with GetPrivateProfileIntA, and the file has them
in hexadecimal: `InstallSize1 = 0x07`, the setup types the group belongs
to. The built-in Windows read decimal digits only, so `0x07` was 0, the
setup put no group in any setup type, and it copied no game files. It
ended with "Couldn't load ...\Install\LecSetup.dll".

`prfint.c` writes `C:\PRFINT\T.INI` with one key for each value it
tries, reads each with GetPrivateProfileIntA (with the defaults 77 and
-1) and four of them with GetPrivateProfileStringA, then writes four of
them to WIN.INI's `[prfint]` and reads them with GetProfileIntA. It
logs to `C:\PRFINT\OUT.TXT`, whose last line is `done`. `build.sh`
builds `PRFINT.EXE` with MinGW-w64's i686 compiler, without the C
library.

## The run

`tools/guest_probe.py` ran it on the standard Windows machine of
[guest-probes.md](../../docs/guest-probes.md) (Windows 98 SE, 86Box 6.0)
and on rust-dos's built-in Windows 98 SE:

```
rust-dos-lock shared --name guest-probe-prfint -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-profile-int/PRFINT.EXE=C:\PRFINT\PRFINT.EXE' \
    --run 'C:\PRFINT\PRFINT.EXE' --log 'C:\PRFINT\OUT.TXT' --done done \
    --out fixtures/probe-profile-int/results-win98se-86box.txt
```

`results-win98se-86box.txt` is Windows 98 SE's log. With `--no-86box
--rust-dos RUST_DOS --rust-dos-out FILE` the same line gave
`results-rust-dos-main.txt` (main, 66040215c) and
`results-rust-dos-branch.txt` (the change, 9931a2af5), which is the
same as Windows 98 SE's log. The unit test
`numbers_are_read_as_windows_98_reads_them` in
`src/win32/kernel32/profile.rs` holds each value's result from
Windows 98 SE's log and checks it with both defaults.

## Results

- **An `x` or `X` switches to base 16 and keeps what was read before
  it.** `0x07` is 7, `0X1F` 31, `x10` and `00x10` 16, `1x10` 0x110
  (272) and `12x1` 0xC1 (193). A second `x` changes nothing: `0x5x2` is
  0x52. Before an `x` the digits are decimal: `010` is 10, and `1e3`
  is 1.
- **Each `-` turns the sign over, wherever it is:** `-5`, `5-`, `x-5`
  and `0x-1` are negative, `--5` and `-0x-1` positive, and `0x1-2` is
  -0x12.
- **Any other character ends the number:** `+5`, `- 5`, `0x 10`, `'5`
  and `"5` are 0, `0xABCDEFGH` is 0xABCDEF and `10h` 10. Spaces and
  tabs before the value don't count, and nor do quotes around it:
  GetPrivateProfileStringA gives `"0x10"` and `'0x10'` as `0x10`.
- **The number wraps at 32 bits:** `0x100000000` is 0, `0x123456789`
  is 0x23456789 and `4294967297` is 1.
- **A value with no number in it gives 0:** each value, `0x` and `-`
  included, gives the same with both defaults. The probe has no key
  with an empty value.
- **GetProfileIntA reads WIN.INI's values the same way.**

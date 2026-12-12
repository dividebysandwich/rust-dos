# Wine's VarFormat tests on Windows 98 SE

The conformance corpus has Wine 1.2.3's `oleaut32/tests/varformat.c`
(`tests/conformance/wine/oleaut32/varformat.c`). This probe runs that
file on Windows 98 SE, so that its expectations count as evidence of
what OLEAUT32 2.40's VarFormat, VarFormatNumber and
VarTokenizeFormatString do, and the emulator's passes are checked
against Windows rather than against Wine.

`build.sh` builds `VARFMT.EXE` with the conformance tests' framework
and runtime, as `tests/win32/conformance_tests.rs` builds the test, with
no C library. Run it from the repository's root:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-varformat-win98/build.sh
```

`RUN.BAT` runs it in the guest and writes its output to `C:\PRB\VF.TXT`.
It ran on the Windows 98 SE image of `tools/guest_probe.py` in 86Box,
with the image's OLEAUT32 2.40 and the English (United States) locale:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-varformat-win98/VARFMT.EXE=C:\PRB\VARFMT.EXE' \
    --put 'fixtures/probe-varformat-win98/RUN.BAT=C:\PRB\RUN.BAT' \
    --run 'C:\PRB\RUN.BAT' --log 'C:\PRB\VF.TXT' --done done \
    --work WORK --out vf.txt
```

## Results

`results-win98se-86box.txt` is the output: 529 tests, no failures. So
every expectation of `test_VarFormatNumber` and `test_VarFormat` holds
on Windows 98 SE as written: the digits, separators and rounding of
numbers, the tokens of named formats such as "Currency" and "Percent",
dates and times in formats such as "dd mm yyyy hh:mm:ss" and "ttttt",
strings with '@', '&', '<' and '>', and the text of a value whose type
the format doesn't take. `test_VarWeekdayName` is skipped, as it needs
GetLocaleInfoW, which Windows 98 doesn't have.

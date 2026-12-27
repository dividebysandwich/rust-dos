# Wine's SafeArray tests on Windows 98 SE

The conformance corpus has Wine 1.2.3's `oleaut32/tests/safearray.c`
(`tests/conformance/wine/oleaut32/safearray.c`). This probe runs that
file on Windows 98 SE, so that its expectations count as evidence of
what OLEAUT32 2.40 does, and the emulator's passes are checked against
Windows rather than against Wine.

`build.sh` builds `SAFEARR.EXE` with the conformance tests' framework
and runtime, as `tests/win32/conformance_tests.rs` builds the test, with
no C library. Run it from the repository's root:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-safearray-win98/build.sh
```

`RUN.BAT` runs it in the guest and writes its output to `C:\PRB\SA.TXT`.
It ran on the Windows 98 SE image of `tools/guest_probe.py` in 86Box,
with the image's OLEAUT32 2.40 (`OaBuildVersion` 002810B3):

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-safearray-win98/SAFEARR.EXE=C:\PRB\SAFEARR.EXE' \
    --put 'fixtures/probe-safearray-win98/RUN.BAT=C:\PRB\RUN.BAT' \
    --run 'C:\PRB\RUN.BAT' --log 'C:\PRB\SA.TXT' --done done \
    --work WORK --out sa.txt
```

## Results

`results-win98se-86box.txt` is the output: 10966 tests, no failures.
So every expectation in the file holds on Windows 98 SE as written,
among them that SafeArrayCreate makes no arrays of VT_I8 or VT_UI8, and
the element sizes of VT_R8 and VT_DECIMAL arrays. The line about
VT_INT_PTR is the file's own note that this version doesn't have the
type.

# Wine's Variant tests on Windows 98 SE

The conformance corpus has Wine 1.2.3's `oleaut32/tests/vartest.c`
(`tests/conformance/wine/oleaut32/vartest.c`). This probe runs that
file on Windows 98 SE, so that its expectations count as evidence of
what OLEAUT32 2.40's Variant operators do (VarAdd, VarSub, VarMul,
VarDiv, VarIdiv, VarMod, VarPow, VarAnd, VarOr, VarXor, VarEqv, VarImp,
VarAbs, VarFix, VarInt, VarNeg, VarNot, VarRound, VarCmp, VarCat), and
the emulator's passes are checked against Windows rather than against
Wine.

`build.sh` builds `VARTEST.EXE` as `tests/win32/conformance_tests.rs`
builds the test. Run it from the repository's root:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-vartest-win98/build.sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-vartest-win98/VARTEST.EXE=C:\PRB\VARTEST.EXE' \
    --put 'fixtures/probe-vartest-win98/RUN.BAT=C:\PRB\RUN.BAT' \
    --run 'C:\PRB\RUN.BAT' --log 'C:\PRB\VT.TXT' --done done \
    --work WORK --out results-win98se-86box.txt
```

## Results

`results-win98se-86box.txt`: 1025142 tests, one failure, and the I8
and UI8 tests skipped, as OLEAUT32 2.40 has no 64-bit integer type.
The failure, at line 7467, is the test's own: it sets only the low half
of two VT_R8 operands with V_I4, so their high halves are whatever the
stack held, and Windows 98 SE gives DISP_E_OVERFLOW for the value that
makes where Wine's test expects DISP_E_DIVBYZERO for 1.0 / 0.0.

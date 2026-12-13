# OLEAUT32's font objects and object VARIANTs on Windows 98 SE

`tests/conformance/wine/oleaut32/fontdisp.c` is rust-dos's own test,
written with Wine's test framework, of what Visual Basic 6's runtime
asks of OLEAUT32 when a form or control takes a font:
IConnectionPoint::EnumConnections and its IEnumConnections, with which
the runtime finds the sink it advised before it unadvises it,
IFontDisp::Invoke putting a font's name from another font object, and
VariantChangeType of a VT_DISPATCH, which takes the object's value
(DISPID_VALUE). This probe runs that file on Windows 98 SE, so its
expectations are what OLEAUT32 2.40 does.

`build.sh` builds `FONTDISP.EXE` as `tests/win32/conformance_tests.rs`
builds the test. Run it from the repository's root:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-fontdisp-win98/build.sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-fontdisp-win98/FONTDISP.EXE=C:\PRB\FONTDISP.EXE' \
    --put 'fixtures/probe-fontdisp-win98/RUN.BAT=C:\PRB\RUN.BAT' \
    --run 'C:\PRB\RUN.BAT' --log 'C:\PRB\FD.TXT' --done done \
    --work WORK --out results-win98se-86box.txt
```

## Results

`results-win98se-86box.txt`: 58 tests, no failures. Among what they
show:

- EnumConnections gives an enumerator with no sinks too, where Wine
  returns OLE_E_NOCONNECTION.
- The enumerator holds a reference to each sink, and Next adds one
  for the caller.
- Next returns S_OK however many connections were left, 0 of them
  included, and E_INVALIDARG with no count pointer. Skip returns S_OK
  past the end, and leaves the enumerator at the end.
- VariantChangeType of a VT_DISPATCH (or a reference to one) calls
  the object's Invoke for DISPID_VALUE with DISPATCH_PROPERTYGET and no
  arguments, and changes what it gives. A null object and a failed
  Invoke are DISP_E_TYPEMISMATCH, with the destination left as it was.
- A font object put as a font's name gives the name its own name is.

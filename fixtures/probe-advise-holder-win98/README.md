# OLE32's advise holder on Windows 98 SE

`tests/conformance/wine/ole32/advhold.c` is rust-dos's own test,
written with Wine's test framework, of the object CreateOleAdviseHolder
makes, which MFC's COleControl keeps its control's advise sinks in.
Demise's `demiseanim.ocx` asks for one when the game's town loads. This
probe runs that file on Windows 98 SE, so its expectations are what
Windows 98 SE's OLE32 does.

`build.sh` builds `ADVHOLD.EXE` as `tests/win32/conformance_tests.rs`
builds the test. Run it from the repository's root:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-advise-holder-win98/build.sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-advise-holder-win98/ADVHOLD.EXE=C:\PRB\ADVHOLD.EXE' \
    --put 'fixtures/probe-advise-holder-win98/RUN.BAT=C:\PRB\RUN.BAT' \
    --run 'C:\PRB\RUN.BAT' --log 'C:\PRB\AH.TXT' --done done \
    --work WORK --out results-win98se-86box.txt
```

## Results

`results-win98se-86box.txt`: 57 tests, no failures. Among what they
show:

- Advise's cookies count from 1, a cookie freed by Unadvise is given
  again, and 25 sinks get 1 to 25.
- The holder takes a reference to each sink, Unadvise gives it back,
  and the holder's last Release gives back all it holds.
- SendOnSave, SendOnClose and SendOnRename call each sink once, the
  moniker passed on as given.
- Unadvise of a cookie that names no sink, 0 included, is
  OLE_E_NOCONNECTION.
- EnumAdvise is E_NOTIMPL, with a null enumerator.

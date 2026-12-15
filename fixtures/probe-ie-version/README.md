# Internet Explorer's key on Windows 98 SE

This probe was for #4193: Das Geheimnis der Ringe's quiz (QUIZ.EXE)
opens `HKLM\Software\Microsoft\Internet Explorer`, reads its `Version`
and, without it, asks for Internet Explorer 4 or later and quits.

`iever.c` logs, one line a call:

- RegOpenKeyExA on the key, with its result;
- RegQueryValueExA of `Version`, with its result, type, size and data;
- each value RegEnumValueA gives, in its order, with its name, type,
  size and data, until the call fails;
- each subkey RegEnumKeyExA gives, by name, until the call fails.

Strings are logged as text and as hex, terminator included, and DWORDs
as hex. The log is `IEVER.TXT` beside the program, ending with `done`.
No test reads the results; the test
`windows_98_has_internet_explorers_version_and_95_hasnt` in
`src/win32/registry.rs` checks the same values of the built-in Windows.

`build.sh` builds `IEVER.EXE` with MinGW's 32-bit compiler, without the
C runtime. Its subsystem version is then set to 4.0 with `subsys.py` of
`probe-kernel32-win98`.

## The runs

`tools/guest_probe.py --kind windows` ran the probe in 86Box, on the
standard machine of `docs/guest-probes.md`, on a fresh English Windows
98 SE installation with nothing else installed:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-ie-version/IEVER.EXE='C:\PRB\IEVER.EXE' \
    --run 'C:\PRB\IEVER.EXE' --log 'C:\PRB\IEVER.TXT' --done done \
    --out fixtures/probe-ie-version/results-win98se-86box.txt
```

The result is `results-win98se-86box.txt`. The key has six values: the
strings `ChannelLocale` ("0000"), `Build` ("52614.3500") and `Version`
("5.00.2614.3500"), an empty default value, the DWORD
`IntegratedBrowser` (1) and the string `MkEnabled` ("Yes"), in that
order, and 18 subkeys with Internet Explorer's own settings.

`results-rust-dos.txt` is the same probe on the built-in Windows 98 SE
of rust-dos, built from the branch of #4193. It has the six values, the
same, in the same order, and no subkeys. On main, RegOpenKeyExA fails
with 2 (ERROR_FILE_NOT_FOUND).

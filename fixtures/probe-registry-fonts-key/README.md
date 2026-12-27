# HKLM\Software\Microsoft\Windows\CurrentVersion\Fonts probe

Probes whether `HKLM\Software\Microsoft\Windows\CurrentVersion\Fonts` exists
on a fresh Windows 98 SE installation, whether
`RegOpenKeyExA(..., KEY_READ | KEY_SET_VALUE)` succeeds, and which values it
contains by default.

## Key results on Windows 98 SE (86Box, build 2222)

`results-win98se-86box.txt`:

- `RegOpenKeyExA(HKLM\Software\Microsoft\Windows\CurrentVersion\Fonts, KEY_READ|KEY_SET_VALUE)`
  returns `0` (`ERROR_SUCCESS`).
- The key contains `27` `REG_SZ` values for pre-installed TrueType fonts
  (including Arial, Courier New, Times New Roman, Tahoma, Verdana, Marlett,
  WingDings, Symbol, Webdings, Lucida Console, Impact, Comic Sans MS, and
  Arial Black).

PR #4668 seeds the key empty so installers opening it with
`RegOpenKeyExA(..., KEY_SET_VALUE)` succeed without changing
`font::load_installed` / `outlines::from_drive` behaviour for missing or
user-supplied Windows font files.

## Running

Build `FNTREG.EXE` with Open Watcom (`build.sh`, with `WATCOM` set), then run:

```sh
rust-dos-lock shared --name guest-probe-fntreg -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put FNTREG.EXE='C:\FNTREG.EXE' \
    --run 'C:\FNTREG.EXE' --log 'C:\FONTSREG.TXT' --done done \
    --out fixtures/probe-registry-fonts-key/results-win98se-86box.txt
```

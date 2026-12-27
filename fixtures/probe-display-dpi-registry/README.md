# The display's DPI and the desktop's WindowMetrics on Windows 98 SE

This probe was for #3755. Rowan's Battle of Britain lays out some of
its dialogs by scaling each control by 96 / `DPILogicalX`, read with
`RegQueryValueExA` from `HKEY_CURRENT_CONFIG\Display\Settings`, and
reads `ScrollWidth` and `ScrollHeight` from
`HKEY_CURRENT_USER\Control Panel\desktop\WindowMetrics` the same way,
without checking the result. The built-in registry had neither value,
so the game's Replay dialog came out 0 by 0 pixels. The probe asks
Windows 98 SE what the two keys hold.

`dpireg.c` writes to `C:\PRB\PRB.TXT`:

- every value of `HKEY_CURRENT_CONFIG\Display\Settings`, of
  `HKEY_LOCAL_MACHINE\Config\0001\Display\Settings` (the key that
  HKEY_CURRENT_CONFIG is) and of HKEY_CURRENT_USER's `WindowMetrics`,
  with `RegEnumValueA`: its name, type and data, binary data as hex
  bytes;
- `DPILogicalX`, `DPILogicalY`, `ScrollWidth` and `ScrollHeight` read
  with `RegQueryValueExA` into a buffer of 9 bytes, from a key opened
  with `KEY_ALL_ACCESS`: the result, the type and the size;
- `GetDeviceCaps`' `LOGPIXELSX` and `LOGPIXELSY` for the screen, and
  `GetSystemMetrics`' `SM_CXVSCROLL` and `SM_CYHSCROLL`, to compare;
- `done` at the end.

`build.sh` builds `DPIREG.EXE` with MinGW-w64's i686 compiler, without
the C library, with subsystem and OS version 4.0.

## The run

`results-win98se-86box.txt` is its log from Windows 98 SE in 86Box,
with CRLF turned into LF. `tools/guest_probe.py` runs it again, on the
standard machine of [guest-probes.md](../../docs/guest-probes.md), and
on a rust-dos build at the same time:

```
rust-dos-lock shared --name guest-probe-dpireg -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-display-dpi-registry/DPIREG.EXE='C:\PRB\DPIREG.EXE' \
    --run 'C:\PRB\DPIREG.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --rust-dos path/to/rust-dos.exe
```

The six fonts' bytes after the terminating zero of the face name are
whatever was in memory when Windows saved the value, so they can differ
on another installation. `BitsPerPixel` and `Resolution` are the mode
the machine's desktop ran in.

## Results

- **The DPI values are strings.** `DPILogicalX`, `DPILogicalY`,
  `DPIPhysicalX` and `DPIPhysicalY` are `REG_SZ` "96", beside the font
  files `fonts.fon`, `fixedfon.fon` and `oemfonts.fon`. Read as the
  game reads them, `DPILogicalX` gives 0, `REG_SZ` and a size of 3.
  `GetDeviceCaps` gives 96 for both.
- **HKEY_CURRENT_CONFIG is `HKLM\Config\0001`:** both keys list the
  same values in the same order.
- **WindowMetrics holds sizes in twips, negative,** as strings:
  `ScrollWidth` and `ScrollHeight` are "-240", 16 pixels at 96 DPI,
  which is what `GetSystemMetrics` gives for `SM_CXVSCROLL` and
  `SM_CYHSCROLL`. The border, caption, small caption, menu and icon
  spacing are there too.
- **The fonts are 50-byte binary values,** 16-bit LOGFONTs with the
  face name "MS Sans Serif".

The built-in registry's seed (`src/win32/registry.rs`) now has these
values, with the fonts' bytes after the face name set to 0.

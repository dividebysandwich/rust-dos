# KERNEL32.EnumCalendarInfoA on Windows 98 SE

This probe was written for #4391, Chessmaster 8000 (`Chessmaster.exe`), which
calls `KERNEL32.EnumCalendarInfoA` during startup to enumerate month and
abbreviated month names (`CAL_SMONTHNAME1..12` and `CAL_SABBREVMONTHNAME1..12`)
with `LOCALE_USER_DEFAULT` (`0x0400`) and `ENUM_ALL_CALENDARS` (`0xFFFFFFFF`).

`ecinfo.c` calls `EnumCalendarInfoA` on Windows 98 SE across `CALTYPE` values
`0x01..=0x31`, calendar IDs (`ENUM_ALL_CALENDARS`, `1`, `2`, `0`, `99`), German
locale `0x0407`, high-bit flags (`0x80000000`, `0x40000000`, `0x20000000`,
`0x100`), early callback termination, and invalid-argument error precedence.

`build.cmd` builds `ecinfo.exe` with MSVC x86 without the C runtime and patches
its subsystem version to 4.0.

## The run

Windows 98 SE (`GetVersion = C0000A04`) ran in 86Box 6.0 on the standard
`tools/guest_probe.py` machine (`ax6bc`, Pentium II 350 MHz, 128 MB). The log
is `results-win98se-86box.txt` (CRLF normalized to LF).

```
rust-dos-lock shared --name guest-probe-ecinfo -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-enum-calendar-info/ecinfo.exe='C:\ECINFO\ECINFO.EXE' \
    --run 'C:\ECINFO\ECINFO.EXE' --log 'C:\ECINFO\ECINFO.TXT' --done done \
    --out fixtures/probe-enum-calendar-info/results-win98se-86box.txt
```

## Results

- `CAL_ICALINTVALUE` (`0x01`) enumerates `"1"`.
- `CAL_SCALNAME` (`0x02`) enumerates `"Gregorian Calendar"` for `en-US` (localized for `de-DE`).
- `CAL_IYEAROFFSETRANGE` (`0x03`), `CAL_SERASTRING` (`0x04`), `CAL_SMONTHNAME13` (`0x21`), and `CAL_SABBREVMONTHNAME13` (`0x2E`) succeed (`ret=1`, `err=0`) with 0 callback invocations.
- `CAL_SSHORTDATE` (`0x05`) and `CAL_SLONGDATE` (`0x06`) enumerate the locale's short and long date formats.
- `CAL_SDAYNAME1..7` (`0x07..0x0D`), `CAL_SABBREVDAYNAME1..7` (`0x0E..0x14`), `CAL_SMONTHNAME1..12` (`0x15..0x20`), and `CAL_SABBREVMONTHNAME1..12` (`0x22..0x2D`) enumerate the corresponding day/month names.
- `CAL_SYEARMONTH` (`0x2F`) enumerates `"MMMM, yyyy"` for `en-US` (`"MMMM yyyy"` for `de-DE`).
- `CAL_ITWODIGITYEARMAX` (`0x30`), `0x31`, `0x00`, and any high-bit flags (`CAL_NOUSEROVERRIDE`, `CAL_USE_CP_ACP`, `CAL_RETURN_NUMBER`, `0x100`) fail with `ret=0`, `ERROR_INVALID_FLAGS` (`1004`).
- Only `ENUM_ALL_CALENDARS` (`0xFFFFFFFF`) and `CAL_GREGORIAN` (`1`) succeed for `en-US`; `0`, `2` (`CAL_GREGORIAN_US`), and `99` fail with `ret=0`, `ERROR_INVALID_PARAMETER` (`87`).
- Invalid callback (`NULL`), invalid `LCID`, and invalid `Calendar` are checked before `CalType` and fail with `ERROR_INVALID_PARAMETER` (`87`).
- Returning `FALSE` from the callback stops enumeration early and `EnumCalendarInfoA` returns `TRUE` (`1`).

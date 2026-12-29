# Win16 Automation date conversion

`date16.c` calls the real OLE2DISP VarDateFromStr, VariantChangeType and
VariantChangeTypeEx using ANSI input and the Win16 VARIANT layout.
It records the HRESULT and all eight bytes of the date. A failed
VarDateFromStr leaves the sentinel date in place. The fixture includes
the AFL Finals Fever setup date, locale order, Gregorian limits, named
months, time flags, compact AM/PM and invalid date separators. The
`default` rows use
VariantChangeType with the system's English (United States) user locale.
The `noovr` rows use VariantChangeTypeEx with VARIANT_NOUSEROVERRIDE.

Build it with Open Watcom's Win16 compiler from this directory.

```text
wcl -q -bt=windows -l=windows -ml -fe=DATE16.EXE date16.c
```

Run it with `tools/guest_probe.py` on a private copy of an installed
Windows 98 SE disk with English (United States) regional settings.
Use the standard Windows machine in 86Box 6.0
build 9001. Set the guest clock to a date in 2026 for rows that omit
the year. Put DATE16.EXE at the root and run `C:\DATE16.EXE`.
The output is `C:\AFLLDATE.TXT` and its last line is `done`.
`windows98se-86box.txt` is the output used by the Win16 integration
test. It contains only the supplied inputs and the probe's return
values. The output was converted from Windows-1252 to UTF-8 so the
probe's French month name is readable.

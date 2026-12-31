# Dates and their texts in the 32-bit OLEAUT32.DLL

`date32.c` gives OLEAUT32's VarDateFromStr and VariantChangeTypeEx the 91
texts of `tests/win16/data/ole-date/date16.c`, which asks the 16-bit
OLE2DISP.DLL, and writes its results in the same form. It then asks which
locales VarDateFromStr takes, for a date's text in some locales, and what
VarFormat makes of a text with a date's format.

`dots16.c` asks OLE2DISP for the texts with points and commas.

`build.sh` builds DATE32.EXE and DOTS16.EXE. `tools/guest_probe.py` runs
each, with the guest's clock in 2026 for the texts without a year:

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
    --put fixtures/probe-oleaut32-date/DATE32.EXE='C:\DATE32\DATE32.EXE' \
    --run 'C:\DATE32\DATE32.EXE' --log 'C:\DATE32\DATE32.TXT' --done done
```

`results-win98se-86box.txt` and `dots16-win98se-86box.txt` are from
Windows 98 SE, English (United States), in 86Box, the first converted from
Windows-1252 to UTF-8.

OLEAUT32 gives what OLE2DISP gives, but for these:

- **A year below 100** is 2000 to 2029 up to 29, and 1930 to 1999 from 30.
  OLE2DISP makes all of them 2000 to 2099.
- **A locale that isn't there** is 80004005h, whatever the text. OLE2DISP
  gives 80000008h. Thai (041Eh), which isn't there either, gives 80020005h
  ("locale 041E"). rust-dos gives 80004005h for it.
  That Windows has no Japanese, so the rows of 0411h fail here. OLE2DISP
  knows it on the same machine.
- **No text** (NULL) is 80020005h.

A date's text from VariantChangeTypeEx and VarBstrFromDate is in the
locale's formats ("written"). A number as a text, such as "35074", is no
date to VarDateFromStr, but VarFormat takes it as one. A text ends at its
first zero.

**Points** ("number") part a time in a locale whose dates don't have them:
"1.5" is 1:05 in English and 1 May in German, and "10.01.1996" is no date
in English. A comma parts a date in both. OLE2DISP does the same.

Where rust-dos differs: its short dates have four-digit years in most
locales, as after Windows 98's year 2000 update (`tools/locales.txt`), and
it has no formats of its own for English (Australia, Canada), Spanish
(Mexico), French (Canada) and Hindi.

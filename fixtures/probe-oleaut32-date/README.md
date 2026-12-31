# Dates and their texts in the 32-bit OLEAUT32.DLL

`date32.c` gives OLEAUT32's VarDateFromStr and VariantChangeTypeEx the 97
texts of `tests/win16/data/ole-date/date16.c`, which asks the 16-bit
OLE2DISP.DLL, and writes its results in the same form. It then asks which
locales VarDateFromStr takes, for a date's text in some locales, and what
VarFormat makes of a text with a date's format.

`build.sh` builds DATE32.EXE. `tools/guest_probe.py` runs it, with the
guest's clock in 2026 for the texts without a year:

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
    --put fixtures/probe-oleaut32-date/DATE32.EXE='C:\DATE32\DATE32.EXE' \
    --run 'C:\DATE32\DATE32.EXE' --log 'C:\DATE32\DATE32.TXT' --done done
```

`results-win98se-86box.txt` is from Windows 98 SE, English (United
States), in 86Box, converted from Windows-1252 to UTF-8.

OLEAUT32 gives what OLE2DISP gives, but for these:

- **A year below 100** is 2000 to 2029 up to 29, and 1930 to 1999 from 30.
  OLE2DISP makes all of them 2000 to 2099.
- **A locale that isn't there** is 80004005h. OLE2DISP gives 80000008h.
  That Windows has no Japanese, so the rows of 0411h fail here. OLE2DISP
  knows it on the same machine.
- **No text** (NULL) is 80020005h.

A date's text from VariantChangeTypeEx is in the locale's formats. A
number as a text, such as "35074", is no date to VarDateFromStr, but
VarFormat takes it as one.

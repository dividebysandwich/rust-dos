# SysReAllocString and SysReAllocStringLen without a text

What these calls of OLEAUT32.DLL, and of the 16-bit OLE2DISP.DLL, leave
in a string when the program gives no text (NULL), a text inside the
string itself, or has no string yet.

`bstr32.c` and `bstr16.c` make the same calls. `build.sh` builds
BSTR32.EXE and BSTR16.EXE from them. `tools/guest_probe.py` runs each:

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
    --put fixtures/probe-bstr-realloc/BSTR32.EXE='C:\BSTR\BSTR32.EXE' \
    --run 'C:\BSTR\BSTR32.EXE' --log 'C:\BSTR\BSTR32.TXT' --done done
```

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, with the DLLs
it installs. Both DLLs give the same.

- **SysReAllocStringLen without a text** keeps the string's own, as far as
  the new length goes, and ends it with a 0. The Visual Basic 5 runtime
  relies on it: it reads an environment variable into a longer string and
  shortens that.
- **SysReAllocString without a text** leaves NULL. The probe doesn't show
  whether it frees the string. rust-dos does.
- Both give 1.

A line has the call, its result, the string's length, its first characters
and the character after its end. "and more" stands for characters past the
old string's, which are whatever the memory held on Windows and aren't
shown. The emulator has zeros there.

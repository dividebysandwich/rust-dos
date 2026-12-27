# OleRegGetMiscStatus on Windows 98 SE

`miscst.c` asks Windows 98 SE's OLE32 for the OLEMISC bits of a class of
its own, with the keys under `HKEY_CLASSES_ROOT\CLSID\{class}` set one
after another: none, the class key alone, a `MiscStatus` key with no
value, with "131473", with a subkey `1` with no value and with "5",
"0x10", " 12abc", "abc" and "4294967297", and with a REG_DWORD value.
It deletes the keys at the end. Build it with `build.sh` and run it with
`tools/guest_probe.py` on the Windows 98 SE image:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-ole-misc-status/MISCST.EXE=C:\PRB\MISCST.EXE' \
    --run 'C:\PRB\MISCST.EXE' --log 'C:\PRB\MISCST.TXT' --done done \
    --work WORK --out miscst.txt
```

## Results

`results-win98se-86box.txt`, from 86Box:

- A class that isn't registered gives REGDB_E_CLASSNOTREG, and the
  status is set to 0.
- A class with no `MiscStatus` key, or one with no value, gives S_OK
  and 0.
- `MiscStatus`'s value is the status for every aspect, unless a subkey
  named by the aspect in decimal is there: then that subkey's value is
  the status, 0 when it has none.
- A value is read as C's `strtol` reads text in base 10: " 12abc" is 12,
  "0x10" and "abc" are 0, "4294967297" is 7FFFFFFF. A REG_DWORD value
  of 77 gives 0.

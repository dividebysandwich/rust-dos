# StdPicture and StdFont from CoCreateInstance on Windows 98 SE

This probe was for #3722. The install menu on Montezuma's Return's
Sold Out Software CD is a Visual Basic 5 program whose buttons are the
controls of an OCX. VB keeps the pictures of a form's controls as saved
StdPicture objects, the CLSID before the picture, and loads each with
`OleLoadFromStream`, which makes the object with `CoCreateInstance`. The
emulator had the picture and font objects (`OleLoadPicture`,
`OleCreatePictureIndirect`, `OleCreateFontIndirect` made them), but
`CoCreateInstance` couldn't make either class, so the menu showed an
error box for each control and no buttons.

`stdobj.c` asks Windows:

- what the registry holds for both CLSIDs: the default value, the
  `InprocServer32` and `ProgID` keys, and the ProgIDs' `CLSID`;
- what `CoCreateInstance` gives for each class, asked for `IUnknown`,
  the class's own interface, its dispatch interface and
  `IPersistStream`, with `CLSCTX_INPROC_SERVER`; for each class also
  with `CLSCTX_LOCAL_SERVER`, and for the picture with
  `CLSCTX_INPROC_HANDLER` and with 15h, the context rust-dos's
  `OleLoadFromStream` gives;
- what `CoGetClassObject` gives for each, and the picture factory's
  `CreateInstance`;
- what a new picture holds (type, size, handle, attributes, class ID),
  and what it holds after `IPersistStream::Load` of a stream in VB's
  form, the CLSID, an "lt" header and a 2 by 1 BMP file, read past by
  `ReadClassStm` first; and a second `Load` into the same object;
- what `OleLoadFromStream` makes of that stream, and of one with an "lt"
  header of length 0, and where it leaves the stream;
- what a new font holds (name, size, bold, italic, weight, character
  set, whether it has an HFONT);
- what `OleLoadFromStream` makes of a font that `OleCreateFontIndirect`
  made (Arial, 12 points, bold, italic) and `OleSaveToStream` saved.

It writes the lines to `C:\PRB\PRB.TXT` and ends with `done`.

`STDOBJ.EXE` was built with `build.sh` (MinGW-w64's i686 compiler in
WSL Ubuntu), without the C library. It ran once on the standard Windows
98 SE machine of `tools/guest_probe.py` in 86Box 6.0 (an AOpen AX6BC
with a Pentium II at 350 MHz, 128 MB, an S3 ViRGE):

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-std-objects/STDOBJ.EXE='C:\PRB\STDOBJ.EXE' \
    --run 'C:\PRB\STDOBJ.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-std-objects/results-win98se-86box.txt
```

The log is `results-win98se-86box.txt`. It has no handles or addresses:
only whether a handle is zero.

## Results

- **Registry:** both CLSIDs have `InprocServer32` = `oleaut32.dll` and a
  `ProgID` (`StdPicture`, `StdFont`); their default values are
  `CLSID_StdPict` and `CLSID_StdFont`.
- **CoCreateInstance** makes both classes with `CLSCTX_INPROC_SERVER`,
  for every interface asked, and the picture with 15h. It gives
  `REGDB_E_CLASSNOTREG` (80040154h) for both with `CLSCTX_LOCAL_SERVER`
  alone, and for the picture with `CLSCTX_INPROC_HANDLER` alone. The
  probe didn't ask for the font with `CLSCTX_INPROC_HANDLER` or 15h.
  `CoGetClassObject` gives both class objects.
- **A new picture** has no type yet (`PICTYPE_UNINITIALIZED`, -1), a
  size of 0 by 0, no handle and no attributes; its class ID is
  StdPicture's.
- **Load and OleLoadFromStream** give a bitmap (type 1) of 53 by 26
  HIMETRIC units (2 by 1 pixels at 96 DPI) with a handle, and leave the
  stream after the file (86 bytes: the CLSID, the header and the 62
  bytes of the file). A second `Load` into the same object succeeds. A
  header of length 0 gives a picture of type `PICTYPE_NONE` (0).
- **A new font** is MS Serif, 8.25 points (82500 in a CY), weight 400,
  not bold or italic, character set 0, with an HFONT.
- **A saved font** loads back as it was saved, and the stream is left
  after it (32 bytes: the CLSID and 16 bytes of the font).

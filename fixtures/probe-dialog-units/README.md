# Version-dependent fonts in Windows 98 SE dialogs

These two programs use standard DS_SETFONT dialog templates. The NE
program asks DialogBoxIndirect for a child 158 by 25 dialog units,
queries its client rectangle and maps a four by eight unit rectangle.
With 8-point Helv it draws an original heading in the child's DC in
24-pixel bold italic Times New Roman with DrawText flags 0x150, like
Invention Studio's installer. The PE program maps the child size with
CreateDialogIndirectParamA. It also checks extended templates.

The lf fields from WM_GETFONT and GetObject are height, weight, charset,
output and clip precisions, quality, pitch and family (one byte), and
italic. The NE program also records the mapped face, average width and
extent of the 52 upper and lower case ASCII letters.

For both executable formats, changing the requested Windows version
from 3.10 to 4.0 changed the standard template's weight from 700 to 400.
With 8-point Helv, the horizontal base unit fell from seven to six
pixels, leaving 237 pixels for the heading instead of 277. The heading
needed 252 pixels and wrapped only in the 4.0 program. The PE probe
also records the selected face and text metrics below each logical
font. Its extended templates requested weights 0, 300, 700 and 900.
For fonts created by the dialog manager, the 3.10 program got the
requested weights and the 4.0 program got 400. In the 4.0 program,
8-point Helv and MS Sans Serif ignored italic even on the first
request. These names and MS Shell Dlg returned the DEFAULT_GUI_FONT
handle at 8 points. At 9 and 12 points Helv kept italic, as did Arial
at 8 and 12. The field stock compares the handle with DEFAULT_GUI_FONT
and SYSTEM_FONT. Other means neither matched. A missing face, and MS
Serif and System with a Cyrillic request, returned SYSTEM_FONT. The
Western requests for those two faces returned separate fonts.

The reference uses code page 1252. Helv and MS Sans Serif returned
charset 0 even when asked for Cyrillic. Arial kept explicit charsets
204, 238 and 128 in the logical font. Its Japanese request (128)
selected Western glyphs. No localized copy of Windows was tested.
For a system font or a default charset request the built-in dialog
manager follows the configured system locale. The measurements here
concern dialog fonts and units, not GDI's synthesis of additional
font weights.

## Repeating the check

In a separate build directory, copy the three source files here. For
the NE program use Open Watcom with WATCOM set and the headers from
its h and h/win folders. For PE use a Visual Studio 2019 x86 developer
prompt. Run each command group below in the corresponding prompt.

```
wcl -q -bt=windows -l=windows -zW -fe=head16.exe head16.c
python version.py head16.exe 3

cl /nologo /Od /GS- measure.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:measure.exe
python ../fixtures/probe-kernel32-win98/subsys.py measure.exe
python version.py measure.exe 3
```

Adjust the path to subsys.py to point into the repository. Then run
this command from the root with each executable, naming the
output ne3.txt and pe3.txt respectively. The standard machine and image
are described in [guest-probes.md](../../docs/guest-probes.md).

```sh
rust-dos-lock shared --name dialog-units -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/head16.exe=C:\TYPE\MEASURE.EXE' \
    --run 'C:\TYPE\MEASURE.EXE' --log 'C:\TYPE\RESULT.TXT' --done done \
    --out fixtures/probe-dialog-units/ne3.txt
```

Run version.py again with 4 in place of 3 for each executable and
repeat, writing ne4.txt and pe4.txt. Only change the headers of these
two probe executables.

# The controls of the file dialogs

`save.c` (`SAVE.EXE`) opens the Open and the Save As dialog, with
`OFN_EXPLORER` and without, and logs each control: its id, class and text,
its place in the dialog, whether it shows, and how wide its text is in its
font.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-file-dialog-labels/save.exe='C:\SAVE.EXE' \
        --run 'C:\SAVE.EXE' --log 'C:\SAVE.LOG' --done done \
        --timeout 400 --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0.

## What it found

- The labels "File name:" and "Save as type:" are 72 pixels wide, enough
  for either on one line. The built-in Windows had 63 for the second,
  which cut it to "Save as".
- The Save As dialog has the box "Open as read-only" too, unless
  `OFN_HIDEREADONLY` is given.

The built-in Windows has some other controls in places up to 20 pixels off
(#5029): the label "Look in" is 65 pixels wide where Windows has 41, the
combo box of the folders starts at 74 instead of 54 and is 9 pixels
narrower, and "Open as read-only" is 150 pixels wide instead of 111.

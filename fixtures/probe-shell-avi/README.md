# The clips in SHELL32's and SETUPAPI's resources

SHELL32.DLL and SETUPAPI.DLL have "AVI" resources that programs show in
an animation control while they look for a file or copy one. Delphi's
TAnimate names them as its CommonAVI and raises "Cannot open AVI." when
ACM_OPEN returns 0, which ended the start of Kompyutershchik 1.51.

- `shavi.c` opens each of them in a transparent animation control of its
  own and logs ACM_OPEN's result, the control's size afterwards and
  ACM_PLAY's result. It tries two ids that no resource has too. With
  `show` as its argument the window stays open for a minute.
  `build.sh` builds it with Open Watcom.
- `clips.py` prints the headers of the "AVI" resources of the DLLs it is
  given: the size, the bits a pixel, the number of frames and a frame's
  time.

## Windows 98 SE

`results-win98se-86box.txt` is `SHAVI.EXE`'s log from Windows 98 SE in
86Box (`tools/guest_probe.py` with a Voodoo3). `headers-win98se.txt` is
what `clips.py` prints for the two DLLs of that installation.

- ACM_OPEN returns 1 for ids 150, 151, 152 and 160 to 164 of SHELL32 and
  30 and 31 of SETUPAPI, and the control takes the clip's size.
- For an id without a resource it returns 0, the control keeps its size,
  and ACM_PLAY returns 0.

The clips' pictures are Windows' own and aren't here. The built-in
Windows draws others of the same size, number of frames and time.

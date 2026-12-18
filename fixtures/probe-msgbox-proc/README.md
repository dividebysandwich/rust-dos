# Win16 MessageBox DWL_DLGPROC

This probe opens a `MessageBox` and, from a timer callback while the
dialog is visible, reads `GetWindowLong(box, DWL_DLGPROC)`. When
present, it calls the returned procedure directly with `WM_CTLCOLOR`
for the OK button, checks that the dialog stays visible, and ends the
dialog with `EndDialog(box, 42)`.

Build with Open Watcom:

```sh
wcl -bt=windows -l=windows -zW mbproc.c
```

Run on Windows 98 SE in 86Box; output is recorded in
`results-win98se-86box.txt`: `DWL_DLGPROC` is non-NULL (`proc=1`),
calling it with `WM_CTLCOLOR` returns 0 (`color=0`), the box stays
visible (`visible=1`), and `EndDialog(box, 42)` causes `MessageBox` to
return `42`.

# Whether a rich edit wraps its lines on Windows 98 SE

This probe was for #3228. Outpost 2 shows its mission briefings in a
RICHEDIT control 230 pixels wide, with WS_HSCROLL and without
ES_AUTOHSCROLL. The built-in Windows drew each paragraph on one line, cut
at the box's edge, with a horizontal scroll bar. The probe asks Windows
98 SE's Rich Edit 1.0 (RICHED32.DLL) what it does with that style and
the styles around it.

`wrapprb.c` loads RICHED32.DLL and, for six styles, makes a RICHEDIT
control 230 pixels wide and 120 high (WS_EX_CLIENTEDGE) in a window,
puts one long line in it with WM_SETTEXT, and logs to
`C:\WRAPPRB\WRAPPRB.TXT` the style asked for, the style GetWindowLong
gives, the client width and EM_GETLINECOUNT. The first style is Outpost
2's: WS_CHILD, WS_VISIBLE, WS_VSCROLL, WS_HSCROLL, ES_MULTILINE,
ES_READONLY, ES_SAVESEL and ES_SUNKEN.

`build.sh` builds `WRAPPRB.EXE` with MinGW-w64 (in WSL), without the C
runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image. The program ran from the `run=` line of `WIN.INI`. Its log is
`results-win98se-86box.txt`, with CRLF turned into LF.

The same program ran on the built-in Windows 98 SE (`win32=true`,
`win32_version=98se`) of rust-dos at main 3fe3f1e2f:
`results-builtin-main.txt`.

## Results

- **Wrapping**: every multi-line control without ES_AUTOHSCROLL wraps
  the line (4 lines), WS_HSCROLL or not. With ES_AUTOHSCROLL it stays
  one line.
- **WS_HSCROLL** goes from the style of a control without
  ES_AUTOHSCROLL, and stays with it.
- **WS_VSCROLL** goes from every style while the text fits, as none of
  them has ES_DISABLENOSCROLL. The client area is then 226 pixels wide,
  with no scroll bar.

The built-in Windows took WS_HSCROLL as ES_AUTOHSCROLL, as Windows'
EDIT class does, so the first and last styles gave one line, and it
kept both scroll bars in the styles (a client 210 pixels wide). With
this change it wraps those lines too and gives the same styles as
Windows 98 SE. Its line counts differ (5 where Windows has 4), as its
font isn't Windows'.

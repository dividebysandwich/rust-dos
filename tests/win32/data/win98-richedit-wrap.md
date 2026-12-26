# Whether a rich edit wraps its lines on Windows 98 SE

This probe was for #3228. Outpost 2 shows its mission briefings in a
RICHEDIT control 230 pixels wide, with WS_HSCROLL and without
ES_AUTOHSCROLL. The built-in Windows drew each paragraph on one line, cut
at the box's edge, with a horizontal scroll bar. The probe asks Windows
98 SE's Rich Edit 1.0 (RICHED32.DLL) what it does with that style and
the styles around it.

`win98-richedit-wrap.c` loads RICHED32.DLL and, for six styles, makes
a RICHEDIT control 230 pixels wide and 120 high (WS_EX_CLIENTEDGE) in a
window, puts one long line in it with WM_SETTEXT, and logs to
`C:\WRAPPRB\WRAPPRB.TXT` the style asked for, the style GetWindowLong
gives, the client width and EM_GETLINECOUNT. The first style is Outpost
2's: WS_CHILD, WS_VISIBLE, WS_VSCROLL, WS_HSCROLL, ES_MULTILINE,
ES_READONLY, ES_SAVESEL and ES_SUNKEN.

`win98-richedit-wrap.sh` builds `WRAPPRB.EXE` with MinGW-w64 (in WSL),
without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image. The program ran from the `run=` line of `WIN.INI`. Its log is
`win98-richedit-wrap.txt`, with CRLF turned into LF.

The same program ran on the built-in Windows 98 SE (`builtin_windows=true`,
`windows_version=98se`) of rust-dos at main 3fe3f1e2f:
`win98-richedit-wrap-builtin-main.txt`.

## Results

- **Wrapping**: every multi-line control without ES_AUTOHSCROLL wraps
  the line (4 lines), WS_HSCROLL or not. With ES_AUTOHSCROLL it stays
  one line.
- **WS_HSCROLL** goes from the style of a control without
  ES_AUTOHSCROLL. A control with ES_AUTOHSCROLL keeps it, as its one
  line is wider than the control.
- **WS_VSCROLL** goes from every style while the text fits. None of
  them has ES_DISABLENOSCROLL. The client area is then 226 pixels wide,
  with no scroll bar.

The probe asks only Rich Edit 1.0. No style of it has
ES_DISABLENOSCROLL, and it doesn't ask RICHED20.DLL's classes: #3231
asks for both.

The built-in Windows at main 3fe3f1e2f took WS_HSCROLL as
ES_AUTOHSCROLL, as Windows' EDIT class does, so the first and last
styles gave one line, and it kept both scroll bars in the styles (a
client 210 pixels wide). Since #3229 it wraps those lines too and gives
the same styles as Windows 98 SE, which
`a_rich_edit_wraps_unless_it_has_es_autohscroll` in
`tests/win32/win32_edit_tests.rs` checks. The test asks only that
those lines wrap, as the built-in font isn't Windows' and the counts
can differ.

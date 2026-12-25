# When an edit control scrolls to its caret

`scroll.c` makes edit controls with one and several lines, with and without
ES_AUTOVSCROLL, ES_AUTOHSCROLL, scroll bars and ES_READONLY, each with and
without the focus. It writes a log of 9 lines into each, as an installer
does: EM_SETSEL to the end, then EM_REPLACESEL. Then it sets a long text and
sends EM_SETSEL, EM_REPLACESEL, EM_SCROLLCARET and WM_CHAR, and logs what is
in view after each. The control's font is the system's fixed one, and one
with several lines shows 5 or 6 of them.

`results-win98se-86box.txt` is Windows 98 SE's log, from 86Box on the
standard machine of [guest-probes.md](../../docs/guest-probes.md). The probe
is a Win32 program, built with `wcl386 -bt=nt -l=nt_win scroll.c`, and
writes to `C:\SCROLL.TXT`.

- EM_SETSEL leaves the view of a control with several lines as it is,
  whatever its styles. With ES_AUTOHSCROLL, one with a single line scrolls to
  the selection's end.
- EM_REPLACESEL, typing, an arrow key and EM_SCROLLCARET scroll to the caret.
  So a log always shows its end.
- A control with several lines and neither ES_AUTOVSCROLL nor WS_VSCROLL
  never scrolls. WS_VSCROLL alone works as ES_AUTOVSCROLL does. One with a
  single line and no ES_AUTOHSCROLL never scrolls either. Neither takes
  text from EM_REPLACESEL or the keyboard that doesn't fit, though
  WM_SETTEXT sets any.
- ES_READONLY stops typing but not EM_REPLACESEL.
- The focus makes no difference.

rust-dos's log has the same for a control with several lines and either of
the two vertical styles, apart from the EN_VSCROLLs of WM_SETTEXT. These
differ (#5220):

- A control without the style that lets it scroll does scroll to the caret.
- WM_SETTEXT sends the parent two EN_VSCROLLs.
- With one line and ES_AUTOHSCROLL, EM_SETSEL can stop 2 characters further
  on.

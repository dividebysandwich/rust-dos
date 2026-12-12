# The date and time picker on Windows 98 SE

This probe was for #4094. Cabela's Big Game Hunter 4 has a Delphi
TDateTimePicker on a form, which makes a SysDateTimePick32 window and
sets its date with DTM_SETSYSTEMTIME. Delphi raises EDateTimeError
when that message returns 0, and the built-in COMCTL32 had no such
class, so the window wasn't made and the game stopped at start. The
probe asks Windows 98 SE's COMCTL32 (5.80) what the picker and its
drop-down calendar answer to the messages a TDateTimePicker sends, and
what they tell the parent.

`dtprb.c` makes a top-level window of its own class, whose window
procedure logs every WM_NOTIFY (with DTN_DATETIMECHANGE's flag and
date), WM_COMMAND, WM_CTLCOLOR* and WM_PARENTNOTIFY that comes from
the picker, and in it a picker (WS_CHILD | WS_VISIBLE | WS_TABSTOP, id
100, 186 by 21). It logs:

- COMCTL32's version, the picker's styles and client size, its date
  and its window text when it is made;
- DTM_GETMCCOLOR for the six colours, DTM_SETMCCOLOR's answers, one
  for an index past the last, DTM_GETMONTHCAL and DTM_GETMCFONT;
- DTM_SETSYSTEMTIME with valid dates, a 29 February of a year that has
  none, month 13, years 1600, 1752 and 9999, hour 24, GDT_NONE without
  DTS_SHOWNONE, and an unknown flag, with DTM_GETSYSTEMTIME and the
  text after each;
- DTM_GETRANGE before and after DTM_SETRANGE, and dates set outside
  and inside the range;
- DTM_SETFORMAT with a picture and with NULL, WM_SETTEXT and
  WM_GETDLGCODE;
- three drop-downs by F4, with a timer that looks at the calendar while
  it is down (its class, MCM_GETCURSEL, MCM_GETCOLOR, its place, size,
  styles, parent and owner, and the focus, capture and active window)
  and then posts Escape; Right and Return; or a click on a day, found
  with MCM_HITTEST;
- keys posted as the keyboard sends them (Up, Left, Right, Down, digits,
  Home, End, Page Up), with the date after each;
- a picker with DTS_SHOWNONE given GDT_NONE, and pickers with the long
  date, the time and the up-down styles.

`build.cmd` builds `DTPRB.EXE` with Visual Studio 2019's compiler (14.29)
in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py` ran it on the standard Windows 98 SE machine of
[guest-probes.md](../../docs/guest-probes.md) (86Box 6.0), and on a
rust-dos build of the pull request's branch with its built-in Windows
98 SE:

```
rust-dos-lock shared --name guest-probe-dtprb -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-datetime-picker/dtprb.exe='C:\DTPRB\DTPRB.EXE' \
    --run 'C:\DTPRB\DTPRB.EXE' --log 'C:\DTPRB\DTPRB.TXT' --done done \
    --out fixtures/probe-datetime-picker/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-datetime-picker/results-rust-dos-branch.txt
```

`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-branch.txt` the branch's. The dates the pickers start
with are the machines' clocks when they ran.

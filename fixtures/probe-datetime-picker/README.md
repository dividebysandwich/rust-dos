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
- four drop-downs by F4, with a timer that looks at the calendar while
  it is down (its class, MCM_GETCURSEL, MCM_GETCOLOR, its place, size,
  styles, parent and owner, and the focus, capture and active window)
  and then posts Escape; posts Right and Return; posts WM_LBUTTONDOWN
  and WM_LBUTTONUP on day 20, found with MCM_HITTEST; or clicks day 20
  with the mouse (SetCursorPos and mouse_event), which goes through
  Windows' mouse input and hit testing as a player's click does;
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

## Results

What Windows 98 SE's COMCTL32 5.80 did, which the built-in picker now
does:

- The picker is 182 by 17 inside its client edge and answers
  WM_GETDLGCODE with 0x81. WM_SETTEXT gives -1.
- DTM_SETSYSTEMTIME gives 0 for a date that doesn't exist (29 February
  1999, month 13, hour 24), for GDT_NONE without DTS_SHOWNONE and for
  an unknown flag, and leaves the date. It gives 1 for year 1600, but
  keeps the date: the earliest it takes is 14 September 1752. A date
  outside a range set by DTM_SETRANGE also gives 1 and isn't kept.
- With no range set, DTM_GETRANGE gives GDTR_MIN and 1752-09-14.
  DTM_SETRANGE moves the date into the new range and sends the parent
  nothing.
- Days of the week before 1753 are the Julian calendar's: 1752-09-14
  comes back as a Monday. The date DTM_SETRANGE moved, 2000-12-31, came
  back as a Sunday, which is right, but the range's end the probe gave
  held 0 (Sunday) too, so the log doesn't show whether Windows works it
  out or takes the end's. The built-in picker works it out.
- No field is selected until Left or Right selects one, and Up does
  nothing until then. Each key that changes the date sends
  DTN_DATETIMECHANGE; typed digits of a year are clamped to the range.
- F4 drops a modal SysMonthCal32 popup, 190 by 153, 4 pixels in from
  the picker's left and 1 up from its bottom, owned by the dialog. The
  focus stays on the picker and the dialog stays active. Escape sends
  DTN_CLOSEUP. Right and Return pick the next day: DTN_DATETIMECHANGE,
  then DTN_CLOSEUP.
- A mouse click on a day takes the focus to the calendar (NM_KILLFOCUS),
  sends DTN_DATETIMECHANGE twice and then DTN_CLOSEUP. The picker gets
  the focus back only when the program gives it.

The logs differ in three places. The built-in COMCTL32 reports version
4.70, as it did before this change (#4110). The clocks differ. And a
click posted to the calendar (WM_LBUTTONDOWN and WM_LBUTTONUP with
PostMessage) closes Windows 98 SE's calendar with DTN_CLOSEUP and no
date, where the built-in one picks the day as a mouse click does, so
the built-in picker also lacks the focus afterwards and gets an extra
NM_SETFOCUS when the probe gives it back. A player's click is the
mouse's, which picks the day on both with the same notifications (the
round after, from the same date), so the posted case is left as it is.

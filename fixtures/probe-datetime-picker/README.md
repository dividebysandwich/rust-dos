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

Part 2, after "== part 2" in the logs, covers what part 1 left open:

- DTM_SETMCCOLOR's answer with colours that differ from the ones there,
  DTM_SETMCFONT and DTM_GETMCFONT, DTM_SETFORMATW;
- DTM_SETSYSTEMTIME with 2000-02-29, 1000 ms, minute 60 and second 60;
  days of the week around 1752 and in 1600 and 1700, 1700-02-29, and
  the end of September 1752, under a DTM_SETRANGE minimum of 1600;
  GDTR_MAX alone, and a range whose minimum holds a wrong day of the
  week and moves a date with a time of day;
- on a new picker: Left as the first key, Right from the last field,
  Home and End with nothing typed, on the month, the day and the year,
  and Down on the year at 1752;
- drop-downs: MCM_GETCURSEL with a time of day; a click posted to day
  20 with the cursor first put on the day (round 4) or away from the
  calendar (round 5); a mouse click with the focus logged after it
  (round 7); a picker inside a child window (a panel), and its
  calendar's owner; and last, the calendar destroyed by the program
  while it is down (round 6), after which the probe ends itself, since
  F4 doesn't come back.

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
- DTM_SETSYSTEMTIME gives 0 for a time that doesn't exist (29 February
  1999, month 13, hour 24, minute 60, second 60, 1000 ms, 1752-09-20),
  for GDT_NONE without DTS_SHOWNONE and for an unknown flag, and leaves
  the date. It gives 1 for a valid date before the range, such as 1600
  or 1752-09-13, but doesn't keep it: the earliest it takes is 14
  September 1752 unless DTM_SETRANGE sets a minimum, which can be
  earlier (with 1600-01-01, it keeps 1700-01-01). A date past a range's
  maximum also gives 1 and isn't kept.
- The calendar is the Julian one before October 1752 and the Gregorian
  one from 1752-10-01. 1700-02-29 is a date, and September 1752 has 19
  days. The days of the week follow: Monday for 1752-09-14, Tuesday for
  1752-09-15, Sunday for 1752-10-01. 1700-02-29 shows as "//", with
  empty fields.
- With no range set, DTM_GETRANGE gives GDTR_MIN and 1752-09-14; after
  GDTR_MAX alone it gives GDTR_MAX and an empty minimum. DTM_SETRANGE
  moves the date into the new range, to the end's date with its own
  time and the day of the week worked out, and sends the parent
  nothing.
- DTM_SETMCCOLOR gives the colour it replaced. DTM_SETMCFONT gives 0
  and DTM_GETMCFONT the font then. DTM_SETFORMATW (0x1032) gives 1 and
  sets the picture.
- No field is selected until Left or Right selects one: Left the last,
  the year, and Right the first, the month; they go round. Up does
  nothing until then. Home and End take the field to its first or last
  value, the year to the range's ends. Each such key sends
  DTN_DATETIMECHANGE once, also when the date stays the same, as Down
  on the year at 1752 does; typed digits of a year are clamped to the
  range. While the year is selected the short date shows four digits,
  and after a drop-down two again.
- F4 drops a modal SysMonthCal32 popup, 190 by 153, 4 pixels in from
  the picker's left and 1 up from its bottom, owned by the dialog, also
  when the picker is on a panel. The focus stays on the picker and the
  dialog stays active. MCM_GETCURSEL gives the picker's date with its
  time. Escape sends DTN_CLOSEUP. Right and Return pick the next day:
  DTN_DATETIMECHANGE, then DTN_CLOSEUP.
- A mouse click on a day takes the focus to the calendar (NM_KILLFOCUS),
  sends DTN_DATETIMECHANGE twice and then DTN_CLOSEUP. The picker gets
  the focus back only when the program gives it. A click posted to the
  calendar picks the day the same way when the cursor is on the
  calendar, without the focus change, and closes the calendar with no
  date when the cursor is elsewhere.
- A calendar the program destroys is gone (DestroyWindow gives 1), but
  the picker still gives its handle and F4 doesn't return.

The logs differ in these places:

- The built-in COMCTL32 reports version 4.70, as it did before this
  change (#4110).
- The clocks differ, and so do the times the pickers start with.
- A click posted to the calendar takes the focus from the picker on
  rust-dos (NM_KILLFOCUS, then NM_SETFOCUS when the probe gives it back,
  in rounds 2, 4 and 5), where Windows 98 SE leaves it there. The
  built-in USER32 activates a window for a posted button message as it
  does for the mouse's (#4130). The dates and the other notifications
  are the same.
- In round 6 Windows 98 SE's F4 never returns once the program has
  destroyed the calendar. The built-in picker ends the drop-down with
  DTN_CLOSEUP, since a program that does this hangs on Windows.
- In the panel's last drop-down Windows 98 SE's MCM_GETCURSEL gave a
  later time of day than the picker held; rust-dos gives the picker's.

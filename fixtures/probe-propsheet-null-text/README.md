# A property sheet and a text that can't be read

`nulltext.c` sends PSM_SETFINISHTEXT to a wizard and PSM_SETTITLE to a sheet
with tabs, with a text, with none and with addresses that can't be read. Each
case runs in a process of its own, so a fault in one is logged and doesn't
end the others.

`results-win98se-86box.txt` is Windows 98 SE's log, from 86Box on the
standard machine of [guest-probes.md](../../docs/guest-probes.md). The probe
is built with `wcl386 -bt=nt -l=nt_win nulltext.c comctl32.lib` and writes to
`C:\NULLTEXT.TXT`.

- No case faults.
- With a null text, 00000010 or 7FFF0000, PSM_SETFINISHTEXT leaves the text
  of Finish. It still shows and enables Finish, and hides Next unless the
  wizard has PSH_WIZARDHASFINISH. An empty text empties the button.
- PSM_SETTITLE leaves the title for a null text, with PSH_PROPTITLE too, and
  for 7FFF0000. A number below 10000h is the id of a string: if the program
  has no such string, the title is empty.

The probe wasn't the program in front on Windows 98 SE, so its log has no
focus. In rust-dos it has one, and a hidden Finish button is disabled there.

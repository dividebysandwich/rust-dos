# A property sheet and a text that can't be read

`nulltext.c` sends PSM_SETFINISHTEXT to a wizard and PSM_SETTITLE to a sheet
with tabs and to a wizard, with a text, with none and with addresses that
can't be read. Each case runs in a process of its own, so a fault in one is
logged and doesn't end the others.

`results-win98se-86box.txt` is Windows 98 SE's log, from 86Box on the
standard machine of [guest-probes.md](../../docs/guest-probes.md). The probe
is built with `wcl386 -bt=nt -l=nt_win nulltext.c comctl32.lib` and writes to
`C:\NULLTEXT.TXT`.

- No case faults.
- With a null text, 00000010 or 7FFF0000, PSM_SETFINISHTEXT leaves the text
  of Finish. As with a text, it shows Finish and makes it the default button,
  hides Back, and hides Next unless the wizard has PSH_WIZARDHASFINISH. An
  empty text empties the button.
- PSM_SETTITLE leaves the title for a null text and for 7FFF0000, with
  PSH_PROPTITLE too, on both kinds of sheet. A number below 10000h is the id
  of a string. If the program has no such string, it counts as an empty one:
  the title is empty, or with PSH_PROPTITLE has only the words that Windows
  adds.

The probe wasn't the program in front on Windows 98 SE, so its log says
nothing about the focus. rust-dos differs in two things that this probe
shows: the words that PSH_PROPTITLE adds are its own, in another order, and a
wizard's hidden Finish button is disabled, where Windows leaves it enabled
(#5220).

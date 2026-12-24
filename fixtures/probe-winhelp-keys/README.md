# Keys in the help viewer

A program that calls WinHelp and then takes messages with PeekMessage:
which keys come to its loop while the help is in front? BreakThru! gives
each message to TranslateAccelerator with Alt+F4 in its table, and on
rust-dos Alt+F4 in the help closed the game (#5262).

## The program

`helpkeys.c` is a Win32 program. It opens a window, clicks it, and makes
an accelerator table of F5 and Alt+F4. Then it presses F5 in its own
window, opens the help file `C:\PRB\ANY.HLP`, and presses F5 and Alt+F4
in the help. For each it writes to `C:\PRB\HELPKEYS.TXT` how many keyboard
messages the loop took for its own window and for others, how many
accelerators TranslateAccelerator found, the WM_COMMANDs that came, and
whether the help is still open.

`build.cmd` builds it with the Visual Studio 2019 Build Tools. Any help
file of WinHelp's (not HTML Help's) will do as `ANY.HLP`. The runs used
BreakThru!'s, which isn't here.

```sh
python tools/guest_probe.py --kind windows \
  --put fixtures/probe-winhelp-keys/helpkeys.exe='C:\PRB\HELPKEYS.EXE' \
  --put YOUR.HLP='C:\PRB\ANY.HLP' --run 'C:\PRB\HELPKEYS.EXE' \
  --log 'C:\PRB\HELPKEYS.TXT' --done done
```

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and #5262's fix: `results-rust-dos-main.txt` and
  `results-rust-dos-branch.txt`.

## What it shows

- On Windows 98 SE the help's window belongs to another process. F5
  pressed in it brings the program no key message. Alt+F4 closes the help,
  and in that step one key message comes to the program, on rust-dos two.
  Neither key is an accelerator. The log doesn't say which message it was.
- On rust-dos the viewer belongs to the program's thread, so its keys do
  come out of PeekMessage. TranslateAccelerator took both on main, and the
  help stayed open. With the fix it takes neither, and Alt+F4 closes the
  help.
- A program that looks at the keys itself before it dispatches them still
  sees the help's on rust-dos.

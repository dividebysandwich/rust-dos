# mciExecute, and the texts of MCI's errors

mciExecute sends a command string to MCI and shows an error to the user
itself. What does it show, and what does it return? Dare to Dream (1993),
a Visual Basic program, plays its music with it, and its first part
stopped on rust-dos, whose MMSYSTEM hadn't the function. What texts does
mciGetErrorString give (#3567)?

## The programs

`mciexe32.c` calls WINMM.DLL and `mciexe16.c`, which it starts, calls
MMSYSTEM.DLL. Both write to `C:\PRB\MCIEXEC.TXT`, through `common.h`:

- for each of the commands, the message box that came (its caption,
  style, owner, controls and icon), whether a timer of the program runs
  meanwhile, and what mciExecute returned. A thread of the 32-bit program
  looks for the box and closes it;
- mciGetErrorString's text for each error from 0 to 513, but for those
  that have none, for some errors with a high word, and what a buffer of
  12 bytes and one of 0 get;
- the texts of waveOutGetErrorText, waveInGetErrorText,
  midiOutGetErrorText and midiInGetErrorText for the errors below 200.

`build.cmd` builds the first with the Visual Studio 2019 Build Tools,
`build.sh` the second with Open Watcom. Run `mciexe32.exe`.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos** with mciExecute: `results-rust-dos-branch.txt`.

## What it shows

- A command that works shows nothing, and mciExecute returns 1.
- One that fails shows a message box with an OK button and the stop sign
  (IDI_HAND), and mciExecute returns 0 once it is closed. The program's
  timers run meanwhile. The box has no owner. Its caption is the
  command's second word, the device's, without the quotes around it, or
  "Error" if its quote isn't closed. Its text is mciGetErrorString's.
- MMSYSTEM's function does the same as WINMM's. Its ordinal is 712.
- The texts of errors 1 and up start with `MMSYSTEM` and the number.
  Errors from 512 on give 278's text, those with a high word too.
- mciGetErrorString returns 1 for a buffer of 0 bytes and leaves it alone.

Not measured: a play that works. mciExecute of `play` with a wave file
never returned on this machine in 86Box. That a play with `wait` returns 1
once it has ended follows from the other commands that work, and from the
function's reference in the Windows SDK ("Multimedia Reference",
mciExecute), which says TRUE if successful.

## What rust-dos does differently

- The texts of the wave and MIDI functions are others, without the
  number (#5317).
- The command parser finds other errors in some wrong commands: 259 for
  `status waveaudio nothing` (290 on Windows), 275 for a missing file
  whose quoted name has a space (263), 294 for a quote that isn't closed
  (263) and 261 for `nonsense` (292). `status waveaudio mode` works on a
  wave device without a file, which Windows refuses with 274. mciExecute
  shows what the parser gives.
- Every message box's OK button has the id 1 there, and 2 on Windows. The
  styles of the box differ too, for any MessageBox.
- Windows writes 12 characters and a zero into the buffer of 12 bytes, a
  byte past its end. rust-dos stays inside it.

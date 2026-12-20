# Skipper & Skito: 1,2,3 (German CD)

## Release and setup

The German CD "Skipper & Skito 1,2,3" (volume `MM123D`, its files dated
November 2001), as shipped. No patch was found on the disc or among the
publisher's files, and its `READMED.TXT` names none. `files.json` has
the XXH3-128 of `mmmath.exe`, of the screensaver `Mm123.scr`, of
`MMMath.ini` (which names the print job), and of the CUE sheet and its
`.bin`.

- `--arg game=DIR` is C:, as the disc's setup left it: the CD's
  `LAUNCHER.EXE` on the built-in Windows 98 SE with `win98.conf`'s
  machine, an empty folder as C:, the default folder
  `C:\Program Files\Skipper & Skito 1,2,3`, the "Normal" install,
  DirectX 6.1 and the desktop shortcut kept ticked, "Fertigstellen",
  then "Beenden" in the launcher. The run puts an overlay on it, so the
  folder doesn't change. The setup copies the screensaver to
  `WINDOWS\SYSTEM\Mm123.scr`.
- `--arg disc=FILE` is the CD's CUE sheet, with `MM123D.bin` beside it,
  as D:. The game reads its pictures and sounds from it.

## Scene: print

    python fixtures/run.py fixtures/skipper-and-skito-123/print.plan.json \
        --setup win98 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MMMATH.EXE` from `[autoexec]`. A click on the
  rabbit's portrait at 30 s cuts the greeting short, a click at 35 s
  falls on "Neues Spiel", and one at 60 s opens the name dialog.
  It types `Tom` at 65 s and starts the game at 67 s. At 80 s it opens
  the worksheets (Arbeitsblätter), at 88 s presses the printer button,
  picks "rust-dos Printer" at 92 s and prints at 93 s. At 105 s it goes
  back, opens the 123-klopädie at 110 s on "Was ist Mathematik?",
  presses its printer button at 118 s, picks the printer at 122 s and
  prints at 123 s. It goes back at 135 s, clicks the X at 140 s and
  "JA" at 146 s, which ends the game. At 152 s it types
  `C:\WINDOWS\SYSTEM\MM123.SCR /s` at the DOS prompt, and at 175 s a
  space ends the screensaver.
- **Setup:** `win98.conf`: the built-in Windows 98 SE at 800x600 and
  16 bits, a Voodoo3 drawn in software (checked at every stop),
  `pentium_ii`, 64 MB, and `[printer] output=pdf`, so each print job
  becomes a PDF in the run's `capture` folder. 150000 cycles, from
  2001-12-01 12:00:00.
- **What it reaches:** GDI32's enhanced metafiles: each print calls
  `GetEnhMetaFileA`, `GetEnhMetaFileHeader` and `PlayEnhMetaFile` into
  the printer's DC, and the screensaver makes its pictures with
  `SetEnhMetaFileBits` and plays them into its window (#4241).
- **Limits:** the stops are at fixed times, not waits. The greeting
  takes clicks only once it has been cut short, so the early clicks
  have to come as the plan sends them. Each PDF's name has the host's
  date and time, so compare the files by their contents.

## Scene: klopaedie

    python fixtures/run.py fixtures/skipper-and-skito-123/klopaedie.plan.json \
        --setup win98 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

The same start as `print` to the home screen at 80 s, where it opens
the 123-klopädie instead, presses its printer button at 88 s, picks
"rust-dos Printer" at 92 s and prints at 93 s. It goes back at 105 s,
clicks the X at 110 s and "JA" at 116 s. On a build without enhanced
metafiles the worksheet's print ends `print` first, so this scene shows
the page's print alone.

## Results

On Windows, deterministic, main at `0cce3714b` against #4509 at
`e084b1348`:

- `print`: the stops up to 93 s are the same on both builds (time,
  instruction count, picture). On main the print ends the game:
  `MMMATH.EXE needs GDI32.DLL's function GetEnhMetaFileA (called from
  00444BBD)`, exit code FF, `Printing "Skipper & Skito 1,2,3" aborted
  after 0 pages`, and no PDF; the screensaver then stops at once with
  `MM123.SCR needs GDI32.DLL's function SetEnhMetaFileBits (called
  from 004014AA)`, exit code FF. On #4509 both pages print, each with
  `PlayEnhMetaFile` = 1 into the printer's DC, into two one-page PDFs
  (letter), whose XXH3-128 are `8ffede613152fc1d047773854abc8c34`
  (the worksheet) and `c989f739d5463d12b63433b54c579ca7` (the
  123-klopädie page). `MMMATH.EXE` ends with exit code 0, and the
  screensaver plays 6 metafiles from `SetEnhMetaFileBits` until the
  space ends it with exit code 0.
- `klopaedie`: the same up to the print at 93 s. On main the print
  ends the game with `GetEnhMetaFileA (called from 0040DCFD)`, exit
  code FF and no PDF. On #4509 it prints the page into the same PDF as
  `print` does (`c989f739d5463d12b63433b54c579ca7`), and the game ends
  with exit code 0.

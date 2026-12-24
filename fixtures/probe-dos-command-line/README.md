# The command line of a Windows program started from COMMAND.COM

`"My Tool (1).exe" /x`, typed at rust-dos's prompt, gave the program
`D:\MY TOOL (1).EXE /x` for GetCommandLineA, and its C runtime took
`Tool (1).EXE /x` for the arguments (#5290). `doscmd.c` shows what
Windows 98 SE gives a program there.

The program copies itself to `C:\PRB\CHILD.EXE`,
`C:\PRB\My Tool (1).exe`, `C:\PRB\LongProgramName.exe` and a folder
`C:\PRB\A B`, writes a batch file that starts the copies by names with
and without quotes, paths and extensions, and runs it with
`COMMAND.COM /C`. Each copy logs its GetCommandLineA and
GetModuleFileNameA in brackets. It does this twice, with copies of
`doscmd.exe`, for the GUI subsystem, and of `doscon.exe`, for a console.

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`:

- The line starts with the program's full path in 8.3 names, however it
  was typed.
- A GUI program gets that path in quotes, and a console program without
  them, blanks or none.
- What was typed after the name follows as it is, the blanks before the
  arguments included. With nothing after the name there is one blank.
- GetModuleFileNameA gives the path in long names, in upper case.

The last line, `ONPATH`, starts nothing: it is only found through a
folder of the `PATH` with a blank in its name.

## What rust-dos does

`results-rust-dos-main.txt` is from main (8425db521), which can't start
`C:\COMMAND.COM` from a Windows program, so `lines.bat` ran the same
lines at its prompt. `results-rust-dos-branch.txt` is the same with these
rules. Two differences stay, neither of them in what starts a program's
command line: several blanks before the arguments become one, since
rust-dos's DOS writes the command tail that way for every program
(`Cpu::set_command_tail`), and `ONPATH` is found.

## Running it

`build.cmd` builds both programs with MinGW-w64. From the repository's
root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dos-command-line/doscmd.exe='C:\PRB\DOSCMD.EXE' \
    --put fixtures/probe-dos-command-line/doscon.exe='C:\PRB\DOSCON.EXE' \
    --run 'C:\PRB\DOSCMD.EXE' --log 'C:\PRB\DOSCMD.TXT' --done done \
    --out fixtures/probe-dos-command-line/results-win98se-86box.txt
```

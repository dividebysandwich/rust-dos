# The command line of a Windows program started from DOS

`"My Tool (1).exe" /x`, typed at rust-dos's prompt, gave the program
`D:\MY TOOL (1).EXE /x` for GetCommandLineA, and its C runtime took
`TOOL (1).EXE /x` for the arguments (#5290). `doscmd.c` shows what
Windows 98 SE gives a program there.

The program copies itself to `C:\PRB\CHILD.EXE`,
`C:\PRB\My Tool (1).exe`, `C:\PRB\LongProgramName.exe` and a folder
`C:\PRB\A B`, writes a batch file that starts the copies by names with
and without quotes, paths and extensions, and runs it with
`COMMAND.COM /C`. Each copy logs its GetCommandLineA and
GetModuleFileNameA in brackets. It does this twice, with copies of
`doscmd.exe`, for the GUI subsystem, and of `doscon.exe`, for a console.

Two DOS programs come after them. `TAIL.COM` logs the command tail at
PSP:0080h. `DEXEC.COM` starts four of the copies with INT 21h AX=4B00h:

| Line | The name for EXEC | The command tail |
|---|---|---|
| `DEXEC A` | `C:\PRB\CHILD.EXE` | three blanks, `-a`, two, `b`, one |
| `DEXEC B` | `C:\PRB\MYTOOL~1.EXE` | ` -a` |
| `DEXEC C` | `child.exe` | none |
| `DEXEC D` | `C:\PRB\AB~1\CHILD.EXE` | ` -a` |

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`:

- From COMMAND.COM, the line starts with the program's full path in 8.3
  names, however it was typed.
- A GUI program gets that path in quotes, and a console program without
  them, blanks or none.
- From EXEC, it starts with the name that EXEC was given, in the case it
  was given. A GUI program gets the folder before a bare name.
- The command tail follows as it is. With an empty one there is a blank.
- The command tail that COMMAND.COM gives any program is all that was
  typed after the name, with the blanks before and after the arguments,
  and `/x` right after the name without one.
- GetModuleFileNameA gives the path in long names, in upper case, also
  for a program started by its 8.3 one.

`ONPATH` starts nothing: it is only found through a folder of the `PATH`
with a blank in its name.

## Running it

`build.cmd` builds the programs with MinGW-w64 and FASM. From the
repository's root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dos-command-line/doscmd.exe='C:\PRB\DOSCMD.EXE' \
    --put fixtures/probe-dos-command-line/doscon.exe='C:\PRB\DOSCON.EXE' \
    --put fixtures/probe-dos-command-line/tail.com='C:\PRB\TAIL.COM' \
    --put fixtures/probe-dos-command-line/dexec.com='C:\PRB\DEXEC.COM' \
    --run 'C:\PRB\DOSCMD.EXE' --log 'C:\PRB\DOSCMD.TXT' --done done \
    --out fixtures/probe-dos-command-line/results-win98se-86box.txt
```

rust-dos has no `C:\COMMAND.COM` for a Windows program to start, so there
`lines.bat` runs the same lines at the prompt, with the copies made
first. `results-rust-dos-main.txt` is from main (8425db521).

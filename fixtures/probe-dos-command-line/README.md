# The command line of a program started from DOS

`"My Tool (1).exe" /x`, typed at rust-dos's prompt, gave the program
`D:\MY TOOL (1).EXE /x` for GetCommandLineA, and its C runtime took
`TOOL (1).EXE /x` for the arguments (#5290). This probe shows what
Windows 98 SE gives a program there.

`doscmd.exe` copies itself under several names, long ones and some in the
folders `C:\PRB\A B` and `C:\PRB\Long Folder` among them, writes a batch file with the lines in
`doscmd.c`, and runs it with `COMMAND.COM /C`. Each copy logs its
GetCommandLineA and GetModuleFileNameA in brackets. It does this twice,
with copies of `doscmd.exe`, for the GUI subsystem, and of `doscon.exe`,
for a console. With `modules` for its argument a copy also logs its
subsystem, the path of a DLL beside it (`xlib.dll`) and the name Toolhelp
has for it.

Three more programs log what they get, or start others:

- `TAIL.COM`: the command tail at PSP:0080h, and the program's path after
  its environment.
- `W16.EXE`, a Windows 3.1 program: WinMain's command line, the command
  tail in its PSP and its GetModuleFileName.
- `DEXEC.COM`: starts a program with INT 21h AX=4B00h. Its arguments are
  the name for EXEC, a `!` and the command tail, as they are, but for a
  CR in place of `~` and an LF in place of `@`.

The label of each line in the log has `}`, `{`, `!` and `^` for `>`, `<`,
`|` and a tab, and no `%`.

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

**The command tail** that COMMAND.COM gives a DOS program is all that
follows the name on the line, as it was typed: blanks before and after
the arguments, a line's end of blanks alone (also from a batch file's
empty `%1 %2 %3`), and `/x`, `=a`, `,a`, `;a` or a tab right after the
name. A redirection is taken out of the line and the blanks around it
stay. CALL, IF, FOR, LH, a pipe and `COMMAND.COM /C` change nothing. A CR
ends the command after /C, and an LF doesn't.

**A Win32 program's command line** is a name and that command tail, with
a blank before it if it doesn't start with one:

- From COMMAND.COM, the name is the full path in 8.3 names, however it
  was typed.
- From EXEC, a console program gets the name that EXEC was given, as it
  is. A GUI program gets the full path of it, in the case it was given
  and from the current directory's long name, as the disk has it.
- A GUI program gets it in quotes, and a console program without them. A
  console program whose short name has a letter beyond ASCII (`CAFÉ.EXE`)
  gets them too.

**The path** after the environment of a DOS program that COMMAND.COM
starts is the one in 8.3 names.
GetModuleFileNameA gives a Win32 program the one in long names, in upper
case, also when it was started by its 8.3 one. A DLL beside it has the
long folder too, and so has Toolhelp's name for the process.

**A Windows 3.1 program** gets the arguments in WinMain without the
blanks before them, and with those after them. GetModuleFileName gives it
the path in 8.3 names.

## What rust-dos does otherwise

- `ONPATH`, in a folder of the `PATH` with a blank in its name, starts.
  Windows 98 SE finds it only by the folder's 8.3 name.
- `DEXEC C:child.exe` starts the GUI program too. On Windows 98 SE only
  the console one starts.
- A Windows 3.1 program's command tail in its PSP starts with a blank.
  Windows 98 SE leaves out the first one.
- `ECHO` drops the blanks at the end of its line, which the labels in the
  log keep on Windows 98 SE.
- The path after the environment of a DOS program that EXEC starts is the
  full one. Windows 98 SE has the name that EXEC was given there.
- A program gets 126 characters of a longer line and a count of 126.
  Windows 98 SE gives the same characters, and counts the CR after them.
- The prompt doesn't find `"Café.exe"` in a host folder, so nothing shows
  the quotes of such a console program.

The probe says nothing of names with characters outside the system's code
page: its COPY made no file by the name with Greek letters. rust-dos
keeps the 8.3 path for GetModuleFileNameA where the long one has such a
character.

## Running it

`build.cmd` builds the programs with MinGW-w64, FASM and OpenWatcom. From
the repository's root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dos-command-line/doscmd.exe='C:\PRB\DOSCMD.EXE' \
    --put fixtures/probe-dos-command-line/doscon.exe='C:\PRB\DOSCON.EXE' \
    --put fixtures/probe-dos-command-line/tail.com='C:\PRB\TAIL.COM' \
    --put fixtures/probe-dos-command-line/dexec.com='C:\PRB\DEXEC.COM' \
    --put fixtures/probe-dos-command-line/w16.exe='C:\PRB\W16.EXE' \
    --put fixtures/probe-dos-command-line/xlib.dll='C:\PRB\XLIB.DLL' \
    --run 'C:\PRB\DOSCMD.EXE' --log 'C:\PRB\DOSCMD.TXT' --done done \
    --timeout 1500 \
    --out fixtures/probe-dos-command-line/results-win98se-86box.txt
```

rust-dos has no `C:\COMMAND.COM` for a Windows program to start, so there
`lines.bat` runs the same lines at the prompt, with the copies made
first. `results-rust-dos-main.txt` is from main (8425db521).

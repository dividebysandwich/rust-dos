# The command line of a program started from DOS

`"My Tool (1).exe" /x`, typed at rust-dos's prompt, gave the program
`D:\MY TOOL (1).EXE /x` for GetCommandLineA, and its C runtime took
`TOOL (1).EXE /x` for the arguments (#5290). This probe shows what
Windows 98 SE gives a program there.

`doscmd.exe` copies itself under several names, long ones and some in the
folders `C:\PRB\A B` and `C:\PRB\Long Folder` among them, writes a batch
file with the lines in `doscmd.c`, and runs it with `COMMAND.COM /C`. Each
copy logs its GetCommandLineA and GetModuleFileNameA in brackets. It does
this twice, with copies of `doscmd.exe`, for the GUI subsystem, and of
`doscon.exe`, for a console. With `modules` for its argument a copy also
logs its subsystem, the path of a DLL beside it (`xlib.dll`) and the name
Toolhelp has for it.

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
stay. CALL, IF, FOR, LH, a pipe and `COMMAND.COM /C` change nothing.
COMMAND.COM's own command tail ends at a CR: in the command after /C, and
before a /C, which it then doesn't see. An LF doesn't end it. A switch
can follow `/E:512` without a blank (`/E:512/C`).

**A Win32 program's command line** is a name and that command tail, with
a blank before it if it doesn't start with one:

- From COMMAND.COM, the name is the full path in 8.3 names, however it
  was typed.
- From EXEC, a console program gets the name that EXEC was given, as it
  is. A GUI program gets the full path of it, in the case it was given
  and from the current directory's long name, as the disk has it.
- A GUI program gets it in quotes, and a console program without them,
  also for `A&B.EXE` and `T(1).EXE`. A console program gets them too if
  the name before its arguments has a character beyond ASCII (`CAFÉ.EXE`,
  `ÉT\CHILD.EXE`, `5°.EXE`). For EXEC that is the name it was given:
  `child.exe`, started from the folder `ÉT`, gets none. Arguments beyond
  ASCII (`CHILD é É`) bring no quotes.
- Characters beyond ASCII are in the ANSI code page, in the name and in
  the arguments. DOS has them in the OEM one.

From COMMAND.COM, a line longer than a command tail reaches a Win32
program whole.

**The path** after the environment of a DOS program that COMMAND.COM
starts is the one in 8.3 names. GetModuleFileNameA gives a Win32 program
the one in long names, also when it was started by its 8.3 one, with the
letters of ASCII in upper case. A DLL beside it has the long folder too,
and so has Toolhelp's name for the process.

**A Windows 3.1 program** gets the arguments in WinMain without the
blanks before them, and with those after them. GetModuleFileName gives it
the path in 8.3 names, from COMMAND.COM and from EXEC.

## What rust-dos does otherwise

- `ONPATH`, in a folder of the `PATH` with a blank in its name, starts.
  Windows 98 SE finds it only by the folder's 8.3 name.
- `DEXEC C:child.exe` starts the GUI program too. On Windows 98 SE only
  the console one starts.
- `DEXEC C:\PRB\A B\CHILD.EXE` starts the program. EXEC of Windows 98 SE
  finds the folder only by its 8.3 name.
- A Windows 3.1 program's command tail in its PSP starts with a blank.
  Windows 98 SE leaves out the first one.
- `ECHO` drops the blanks at the end of its line, which the labels in the
  log keep on Windows 98 SE.
- The path after the environment of a DOS program that EXEC starts is the
  full one. Windows 98 SE has the name that EXEC was given there.
- A program gets 126 characters of a longer line and a count of 126.
  Windows 98 SE gives the same characters, and counts the CR after them.
  A Win32 program gets those 126 too, and not the whole line (#5345).
- In a host folder, the 8.3 names are ASCII only (`CAF~1.EXE`), so the
  lines with such characters in a name start nothing there. On a disk
  image COMMAND.COM starts `CAFÉ.EXE` and `ÉT\CHILD.EXE`. It doesn't find
  `Café.exe`, and EXEC finds none of these names. The path after a DOS
  program's environment has such characters in UTF-8 (#5348).
- A Win32 program gets characters beyond ASCII, in its 8.3 path and in its
  arguments, as DOS has them, in the OEM code page (#5346).
- A COMMAND.COM without a command doesn't read its lines from a file that
  its input was redirected to (#5347), and waits for a key. `lines.bat`
  leaves out the lines where a build could stop at that: those with
  `/E:512/C` and with a CR before the /C.

The probe says nothing of names with characters outside the system's code
page: its COPY made no file by the name with Greek letters. What rust-dos
does there is its own choice: where the long path has such a character,
GetModuleFileNameA gives the 8.3 one, and so does the command line of a
GUI program that EXEC starts by a relative name (#5346). No line starts a
DOS program from a path beyond ASCII, so the bytes that Windows puts after
its environment there aren't known.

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
first. `results-rust-dos-main.txt` is from main (1bc75ef89), and
`results-rust-dos-branch.txt` from the change of #5321.

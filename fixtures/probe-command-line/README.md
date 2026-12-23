# The command line a program gets from CreateProcess and WinExec

LEGO Creator: Knights' Kingdom's setup starts the DirectX Media package
with CreateProcessA, no program name and a command line that starts with
a blank, `" dxmedia -NQ -id:legocreator"`. The package reads its options
from GetCommandLineA, behind the first blank. `cmdline.c` shows what
Windows 98 SE gives a program for such lines.

The program copies itself to `C:\PRB\CHILD.EXE` and
`C:\PRB\A B\CHILD.EXE`, starts the copies with CreateProcessA and
WinExec, and each copy logs its GetCommandLineA in brackets, a tab as
`\t`. The lines have blanks and tabs before, inside and after them, the
name with and without quotes, folder and extension, and a folder with a
blank in its name. More cases name the program in CreateProcessA's
first argument, with a command line, an empty one and none, by its full
path and by a relative one. In others a program `C:\PRB\A.EXE` has the
name that the path `C:\PRB\A B\CHILD.EXE` starts with. More cases open a
file with ShellExecuteExA whose type has a command with and without a
leading blank. The last ones have a line that is empty or blanks only, a
quote inside the name, and a batch file, `C:\PRB\B.BAT`, that logs its
arguments.

## What Windows 98 SE does

`results-win98se-86box.txt` is the log from Windows 98 SE in 86Box, on
the standard machine of `docs/guest-probes.md`. Where the program's name
comes from the command line:

- The blanks and tabs before the name are gone from the line that the
  program gets. Those after the name and at the end stay.
- After leading blanks a name in quotes isn't found, and nor is a path
  with a blank in it (error 2). Without leading blanks both start, and
  the path without quotes gets them in the program's line.

With the program in the first argument, the program gets the command
line as it is, leading blanks included, and the empty one stays empty.
With no command line it gets the program's full path, also for a relative
name, in quotes when the path has a blank.

A path without quotes ends at its first blank if that much is a
program: `C:\PRB\A B\CHILD.EXE` starts `C:\PRB\A.EXE`.

WinExec gives the same lines and finds the same programs as
CreateProcessA.

ShellExecuteExA of a file whose registered command starts with a blank
starts the program when its name has no quotes, and shows a "Program Not
Found" dialog when it has, SEE_MASK_FLAG_NO_UI or not. The probe cancels
the dialog, and the call fails with error 1223. After the blank, the
name ends at the next one there too: `C:\PRB\A.EXE` starts for
` C:\PRB\A B\CHILD.EXE %1`.

A line that is empty or blanks only fails with error 161 from
CreateProcessA, and WinExec returns 0 for either. A batch file starts
with the same arguments with and without a leading blank. `CHILD"x" -a b`
starts CHILD with the line `"CHILD"x"" -a b`, and nothing with a blank in
front.

## What rust-dos does

`results-rust-dos-main.txt` is from rust-dos 407b0836c. The leading blanks
stayed in the program's line, the quoted names and the path with a blank
started after them, a path with a blank had no quotes where there was no
command line, and a line of blanks failed with error 2.
`results-rust-dos-branch.txt` is from the built-in Windows with these
rules. It is Windows 98 SE's log but in two places (#5059): ShellExecuteExA
with a quoted name after a blank fails with error 5 at once, where Windows
98 SE shows a dialog and then gives error 1223, and `CHILD"x" -a b` isn't
found, as on main.

## Running it

`build.cmd` builds it from this directory in an x86 Visual Studio tools
prompt. From the repository's root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-command-line/cmdline.exe='C:\PRB\CMDLINE.EXE' \
    --run 'C:\PRB\CMDLINE.EXE' --log 'C:\PRB\CMDLINE.TXT' --done done \
    --out fixtures/probe-command-line/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-command-line/results-rust-dos-branch.txt
```

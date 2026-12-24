# Where Windows 98 SE looks for a program it is given by name

The CD of Sydney 2000 has a `SETUP.EXE` in its root that changes to the
folder `DISK1` and calls CreateProcessA with `setup.exe` as
lpApplicationName, for the `SETUP.EXE` in there. `appname.c` shows where
Windows 98 SE looks for such a name, and what the calls that go with it
do.

The probe copies itself to these folders and runs `CALLS.EXE`, which
makes the calls with `C:\APN\CUR` as its current directory. Every copy
logs the path it was started from, its command line and its current
directory.

| Folder | What it is | Programs in it |
|---|---|---|
| `C:\APN\RUN` | the calling program's own | BOTH, INRUN, RUNSUB\INRUN, INRUN.BAT |
| `C:\APN\CUR` | the current directory | BOTH, INCUR, CURSYS, SUB\INSUB, OTHER.XYZ, PLAIN (no extension), TWO.COM, TWO.EXE and TWO.BAT, BAT.BAT |
| `C:\APN\OTHER` | the directory some calls are given | BOTH, DIR |
| `C:\APN\INPATH` | the first folder of PATH | INPATH, WINPATH |
| `C:\WINDOWS` | | INWIN, SYSWIN, WINPATH |
| `C:\WINDOWS\SYSTEM` | | INSYS, SYSWIN, CURSYS |

## What Windows 98 SE does

`results-win98se-86box.txt` is the log from Windows 98 SE in 86Box, on
the standard machine of `docs/guest-probes.md`, and
`results-lines-win98se-86box.txt` that of `lines.c`, which has more cases
for batch files, `_spawnl` and a directory that isn't there.

CreateProcessA with lpApplicationName completes the name from the
current directory and looks nowhere else. It adds no `.EXE`. A name with
a drive and no path (`C:INCUR.EXE`), in quotes or with a blank in front
isn't found, and nor is an empty one: error 2. A directory gives error 5,
and a file without an extension 1157. Any other extension starts.
lpCurrentDirectory doesn't change where the program is looked for.

A batch file as lpApplicationName (`lines.c`) runs what the command line
names, with its extension: `BAT.BAT` with the line `ONLY.BAT a` runs
ONLY.BAT. `BAT a`, `argv0 a b` and a blank line give error 2. Without a
command line, BAT.BAT itself runs.

With the name in the command line, CreateProcessA looks in the calling
program's directory, the current one, the system directory, the Windows
directory and PATH's, and adds `.EXE`. A relative path such as
`RUNSUB\INRUN.EXE` is looked for in each of them too. WinExec does the
same.

ShellExecuteExA and FindExecutableA look in the directory they are given,
or the current one without it, and then in the system directory, the
Windows directory and PATH's. They don't look in the calling program's,
nor in the current one when they are given another, even one that isn't
there.

MSVCRT.DLL's `_spawnv` looks in the current directory alone. A name
without an extension gets `.COM` before `.EXE`. `_spawnvp` goes on to
PATH's directories. Neither looks in the calling program's directory, nor
in the system or Windows directory unless PATH has it, and Windows 98
SE's own PATH has `C:\WINDOWS` (`fixtures/probe-win98-environment`).

`_spawnl` of `ONLY` finds ONLY.BAT, and starts it if argv[0] is
`ONLY.BAT`. With `ONLY` there it fails, as CreateProcessA does. A `.CMD`
file never starts. Microsoft's C runtime library reference ("_spawn,
_wspawn Functions") says that PATH isn't searched for a name with a drive
or a slash.

## Where rust-dos differs

- A blank at the end of lpApplicationName stays in the command line that
  Windows makes from it (`"C:\APN\CUR\INCUR.EXE "`). rust-dos drops it.
- The built-in DOS starts with PATH=C:\;Z:\, without the Windows folder.
  `_spawnvp` looks there after PATH's directories, whatever PATH is.
- A batch file with a line that names another batch file that isn't there
  (`NONE.BAT a`): Windows' CreateProcessA succeeds and nothing runs.
  rust-dos gives error 2.
- ShellExecuteExA with a directory that isn't there starts a program that
  it finds elsewhere in `C:\`. rust-dos starts it in the current
  directory.

## Running it

`build.cmd` builds it with OpenWatcom from this directory, with `WATCOM`
set and its `binnt64` and `binnt` on PATH. From the repository's root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-application-name/appname.exe='C:\PRB.EXE' \
    --run 'C:\PRB.EXE' --log 'C:\APPNAME.TXT' --done done \
    --out fixtures/probe-application-name/results-win98se-86box.txt
```

`build.cmd` builds `lines.exe` too. It runs as `C:\PRB.EXE` in the same
way, with `--log 'C:\MORE.TXT'`.

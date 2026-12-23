# What `win game` starts from a batch file

What WIN.COM of Windows for Workgroups 3.11 does with a program's name on
its command line. Hell Cab (1993) starts that way: its installer makes a
batch file with `win hellcab`.

`run_win.py` puts folders with a GAME.COM, GAME.EXE (`game.c`) or GAME.BAT,
or two of them, on a copy of the machine's disk, and a batch file that
calls WIN with the name in each. Each GAME writes its path to the log, and `wx.c`
ends Windows once the program has run. `results-wfw311.txt` is the log from
86Box:

- **The order** is .COM, .EXE and .BAT. Each kind is looked for in the
  current folder and then along PATH before the next kind, so a GAME.COM in
  a folder of PATH comes before the GAME.EXE of the current folder, and a
  GAME.EXE there before the GAME.BAT of the current folder.
- **The rest of the line** is the program's command line.
- **A name with an extension** is that file, in the current folder or along
  PATH, whatever other files with its base name there are.
- **A name with a folder** is looked for there. Its base name is looked for
  along PATH too, before the next extension: `win sub\game` starts a
  GAME.COM in a folder of PATH and not SUB\GAME.EXE.
- **A DOS program or a batch file** runs in Windows, in a DOS box.
- **The batch file goes on** when Windows ends. ERRORLEVEL is the code that
  Windows was ended with (`wx.c` gives 5), whatever the program ended with.

rust-dos looks for the program in the same order, but for a name with a
folder, which it looks for only there. It runs the program without a desktop
around it, so ERRORLEVEL afterwards is the program's own code. Where there
is no such file, rust-dos prints "Bad command or file name." and the batch
file goes on. It does the same when a GAME.BAT calls `win game` and that
would start it again. What Windows does then wasn't measured, nor a .PIF
file.

The test `win_in_a_batch_file_finds_a_program_as_win_com_does` has the main
cases.

## Running it

`build.sh` needs OpenWatcom. `$machine` is a Windows for Workgroups 3.11
machine as `fixtures/probe-gdi-blit/README.md` describes. The copy, of the
whole disk, is in `work/` here: delete it afterwards.

```sh
TOOLS=$root/tools RUST_DOS_86BOX=$box rust-dos-lock shared --name win-program \
  -- python run_win.py "$machine" results-wfw311.txt
```

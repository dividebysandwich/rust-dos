# Windows programs that a DOS program starts, on Windows 98 SE

This probe was for #1609. A Windows program can start a DOS program or a
batch file, and that starts Windows programs in turn, as an installer's
batch file does that runs console tools one after the other. The probe
asks Windows 98 SE when the start returns, which exit code the DOS
program and the first Windows program get, and what the started program
is given: its command line, current directory, environment and standard
handles.

`wsx.c` (`WSX.EXE`) starts the DOS program of each case with
CreateProcessA, waits for its process for up to 30 s and logs the wait's
result and the exit code. All the programs add their lines to
`C:\WS\WS.TXT`, so the log has them in the order they happened:

- `chd.c`, a Win32 program, is built for the console (`CHC.EXE`) and for
  windows (`CHG.EXE`). It logs what it was given, writes `out-<case>` to
  its standard output, waits and ends with the exit code its command
  line gives. `/r` has it read its standard input, `/x` start a DOS
  program and wait for it, and `/d` change its current directory.
- `chw.c` (`CHW.EXE`) is a Windows 3.1 one.
- `tk.c` (`TK.EXE`), a DOS program, logs a line for a batch file, and
  looks for a text on the text screen.
- `dex.c` (`DEX.EXE`), a DOS program, starts a program with INT 21h
  AX=4B00h and logs whether that took a second and what AH=4Dh gives.

| Cases | What starts the program |
|-------|-------------------------|
| b1, b2, b3 | a batch file, a console, a windowed and a Win16 program |
| b4 | a batch file, with `>`, `>>`, `<` and a pipe |
| b5 | a batch file, with START and START /W |
| b6 | a batch file, exit codes over 255 |
| b7, b8 | a batch file whose last program it is |
| c1, c2 | COMMAND.COM /C |
| d1 to d5 | EXEC; in d4 with an environment and a file of its own |
| n1 | a batch file, whose console program starts another batch file |
| t1, t2 | COMMAND.COM /C, whose process TerminateProcess then ends |
| h1, h2 | a DOS box started with STARTF_USESTDHANDLES |
| e1 to e3 | the exit code of a DOS box whose DOS program ends with 9 |
| f1 to f5 | as b8, d1 and c1, with the titles of the windows left |
| g1 | a batch file, which runs another in a COMMAND.COM of its own |
| g2, g3 | COMMAND.COM /C, a program without arguments |

The second part (e1 to f5) runs when the program's name is `WSX2.EXE`,
and the third (g1 to g3) when it is `WSX3.EXE`, since WIN.INI's `run=`,
which starts the probe, takes no arguments.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy of
an installed disk image, and rust-dos ran the same programs on its
built-in Windows 98 SE. `build.sh` builds them with MinGW-w64 GCC and
OpenWatcom. Then, for each of the three parts, with `--put` for every
`.EXE` and `.BAT` file and `IN.TXT` to `C:\WS`, and for `IN.TXT` to
`C:\WS\SUB` too:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put CHC.EXE='C:\WS\CHC.EXE' ... \
    --run 'C:\WS\WSX.EXE' --log 'C:\WS\WS.TXT' --done done \
    --timeout 1500 --out results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE --rust-dos-out results-rust-dos-main.txt
```

The second part's results have `-end` in their names, and the third's
`-shell`. The rust-dos ones are of main at 265f399a9, where each program's DOS stub ran, and of the
branch.

## What Windows 98 SE does

- **A console program:** the batch file's next line runs, and EXEC
  returns, after the program has ended. ERRORLEVEL and AH=4Dh give the low
  byte of its exit code (1234h gives 34h, 100h gives 0), with 0 in AH.
- **A program with windows**, a Win32 or a Windows 3.1 one: the start
  returns at once, with 0 as ERRORLEVEL and from AH=4Dh, also when
  ERRORLEVEL was 9 before. The program goes on after the DOS box has
  ended.
- **START** gives 0 at once for either kind. START /W waits for either and
  gives its exit code.
- Each program has the DOS program's current directory, its environment
  (or the one of EXEC's parameter block) and its command tail. The command
  line starts with the full short path, in quotes for a program with
  windows. Without arguments it ends in a blank (g2, g3). A change of the current directory in a console program doesn't
  reach the batch file (f5).
- A COMMAND.COM that a batch file starts has an environment of its own,
  a copy of the starter's. The programs it runs get what SET changed
  there, and the batch file that started it doesn't (g1).
- **Standard handles:** a console program has the console's, and the file
  that the command line gave for one of them. A program with windows has
  only the files, and INVALID_HANDLE_VALUE for the others. The DOS
  program and the Windows program share the file's position (b4a, d4).
  STARTUPINFO's flags are 0 for a console program, 100h
  (STARTF_USESTDHANDLES) with a file, and 401h with SW_SHOWNORMAL for one
  with windows.
- What a console program writes to the console is on the DOS box's text
  screen, among the DOS program's own text. What one with windows writes
  isn't.
- **A console program can start a batch file and wait for it (n1).** It
  runs in the same DOS box, and can start console programs too.
- **TerminateProcess** of the DOS box's process ends the console program
  it waits for as well (t1 never logs its end). A program with windows
  goes on (t2; its DOS box had ended by itself, so the exit code is 0).
- **The exit code of a DOS box** started as COMMAND.COM /C or as a batch
  file is 0, whatever its last program ended with (c1, e1, e2). That of a
  DOS program is its own (d4, e3).
- A DOS box started as a batch file or a DOS program, not as COMMAND.COM
  /C, stays open as "Finished - ..." when a console program wrote to its
  screen, and its process doesn't end until its window is closed (b4, b6,
  b8, d1, d5, n1, f1, f2, f4, f5). With no text of a console program on
  the screen it closes by itself.
- The files that STARTF_USESTDHANDLES gives a DOS box are the standard
  handles of its DOS programs and of its console programs (h1, h2).

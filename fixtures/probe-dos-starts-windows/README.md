# Windows programs that a DOS program starts, on Windows 98 SE

This probe was for #1609. A Windows program can start a DOS program or a
batch file, and that starts Windows programs in turn, as an installer's
batch file does that runs console tools one after the other. The probe
asks Windows 98 SE when the start returns, which exit code the DOS
program and the first Windows program get, and what the started program
is given: its command line, current directory, environment and standard
handles.

`wsx.c` (`WSX.EXE`) starts the DOS program of each case with
CreateProcessA, waits for its process for up to 60 s and logs the wait's
result and the exit code. All the programs add their lines to
`C:\WS\WS.TXT`, so the log has them in the order they happened:

- `chd.c`, a Win32 program, is built for the console (`CHC.EXE`) and for
  windows (`CHG.EXE`). It logs what it was given, writes `out-<case>` to
  its standard output, waits and ends with the exit code its command
  line gives. `/r` has it read its standard input, `/x` start another
  program and wait for it, `/d` change its current directory, and `/v`
  set the variable PRBVAR. `build.sh` makes four programs out of its
  files that can't be right: `NODLL.EXE` and `NODLLG.EXE` need a DLL
  that isn't there, `ALPHA.EXE` is for another processor, and `BAD.EXE`
  is marked as a library.
- `chw.c` (`CHW.EXE`) is a Windows 3.1 one. `/x` has it start another
  program with WinExec.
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
| t3 | as t1, with a program with windows running too |
| s1 | a batch file with a variable that WSX names in small letters |
| w1 | a batch file that a Win16 program started |
| w2 | a batch file, a Win16 program that starts another |
| x1, x2 | a batch file, `BAD.EXE` and `NODLL.EXE` |
| s2, s3 | a batch file, with PRBVAR from WSX's own environment and from the one it gives CreateProcessA |
| s4 | WSX itself, a program with windows, with that environment |
| p1 | EXEC, from a DOS program that WSX gave that environment |
| v1, v2 | a batch file that sets windir |
| x3 to x5 | EXEC, of `NODLL.EXE`, `NODLLG.EXE` and `ALPHA.EXE` |
| q1 | a batch file, a console and a windowed program that start a batch file |
| q2 to q4 | a Win16 program with that environment, which starts a Win32 one, a Win16 one and a batch file |
| q5 | a batch file, Win16 programs that start a Win32 one and a batch file |
| q6 | as q1's console program, which sets PRBVAR first |

WIN.INI's `run=`, which starts the probe, takes no arguments, so the name
of `WSX.EXE`'s copy says which of the seven parts runs: `WSX2.EXE` for e1
to f5, `WSX3.EXE` for g1 to g3, `WSX4.EXE` for t3 to x1, `WSX5.EXE` for s2
to x2, `WSX6.EXE` for p1 to x5 and `WSX7.EXE` for v2 to q6.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy of
an installed disk image, and rust-dos ran the same programs on its
built-in Windows 98 SE. `build.sh` builds them with MinGW-w64 GCC and
OpenWatcom. Then, for each part, with `--put` for every
`.EXE` and `.BAT` file and `IN.TXT` to `C:\WS`, and for `IN.TXT` to
`C:\WS\SUB` too:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put CHC.EXE='C:\WS\CHC.EXE' ... \
    --run 'C:\WS\WSX.EXE' --log 'C:\WS\WS.TXT' --done done \
    --timeout 1500 --out results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE --rust-dos-out results-rust-dos-main.txt
```

The results of the parts after the first have `-end`, `-shell`, `-box`,
`-environment`, `-errors` and `-tasks` in their names. The rust-dos ones
are of the branch of #5762 at f8a91c35b and, for the first three parts, of
main at 265f399a9, where each program's DOS stub ran.

The branch gives what Windows 98 SE gives, but for:

- START, which it doesn't have (b5, #5765);
- the file of STARTF_USESTDHANDLES, which it doesn't use (h1, h2, #5766);
- the DOS boxes that stay open as "Finished", which end (#4218);
- the first line of a program with windows, which can come after the next
  lines of the batch file, or before them;
- the blank line that MORE writes first (b4c);
- `BAD.EXE`, which it doesn't start (x1). Windows 98 SE runs it, and its
  DOS box then never ends;
- the dialog box about a program that can't start (x4, x5): it writes the
  reason to the DOS screen.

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
  windows. Without arguments it ends in a blank (g2, g3). A change of
  the current directory in a console program doesn't reach the batch file
  (f5).
- **A new DOS box has the system's environment**, whatever the program
  that starts it has or gives CreateProcessA (s1 to s3, p1, q4, q5, and q1
  for the program with windows). Only a console program that runs in a DOS
  box gives the batch file it starts its own variables (q1, q6), as that
  runs in the same box.
- A Win32 program that a Win16 program starts has the Win16 program's
  environment (q2, q5). A Win16 one has the system's (w2, q3).
- `%NAME%` gives the first variable of that name in any case. Windows names
  its `windir` in small letters, and `SET windir=` adds a `WINDIR` after
  it, so `%windir%` stays Windows' folder (v1, v2).
- **A program that can't start** gives 8 when it is a console program that
  needs a DLL that isn't there, FFh when it is one with windows, and 1
  when it is for another processor (x2 to x5). EXEC itself doesn't fail.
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

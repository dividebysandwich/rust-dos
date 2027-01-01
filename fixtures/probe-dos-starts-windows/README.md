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
  set the variable PRBVAR. Its comment has the others. `build.sh` makes
  programs out of its files that aren't right: `NODLL.EXE` needs a DLL
  that isn't there, `NOFUNC.EXE` a function that the DLL lacks,
  `ALPHA.EXE` is for another processor, `HALF.EXE` is cut to 4 KB, and
  `BAD.EXE` is marked as a library. With a `G` after their names they are
  `CHG.EXE`'s, and `HALFW.EXE` is `CHW.EXE`'s. `ALPHA5.EXE` is `ALPHA.EXE`
  with a DOS stub that ends with 5, and `QPIF.PIF` is a PIF of `QS.BAT`.
- `chw.c` (`CHW.EXE`) is a Windows 3.1 one. `/x` has it start another
  program with WinExec, and `/+` with LoadModule, INT 21h AX=4B00h or
  WinExec, with no environment (0), one of its own (1), one whose selector
  it has freed (2) or an empty one (3). `SELFP16.EXE` is
  `fixtures/probe-win16-self-loading`'s, which loads its own segments.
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
| i1, i2, i4 | a batch file, a program with windows that sleeps for 3 s first, one that makes none, and one that does both |
| i3, i7 | a batch file and EXEC, a Win16 program that keeps the processor for 3 s |
| i5, i6 | EXEC, the programs of i1 and i2 |
| m1, m2 | a batch file whose program with windows starts another, with the first one waiting for a file or for a console program |
| o1 to o3 | a batch file and EXEC, COMMAND.COM /C of a program, a batch file, EXIT and a name that isn't there; o3 in Windows 98 SE's DOS, without Windows |
| j1 to j3 | SET of 26 variables of 96 bytes in a batch file, in a COMMAND.COM /C there and in one with /E:4096 |
| z1 to z4 | a batch file, `> NUL` and `< NUL` |
| k1 to k5 | a console program that WSX starts, which starts a batch file or, in k2, a DOS program; k3 with CREATE_NEW_CONSOLE, k4 with DETACHED_PROCESS, k5 with an environment |
| k6 to k9 | the same from a batch file's console program; k9 starts two at once |
| r1 | two DOS boxes, the first ended with TerminateProcess |
| r3 | as t1, with the console program's batch file running |
| u1 to u4 | LoadModule (u1, u2) and INT 21h AX=4B00h (u3, u4) in a Win16 program, without and with an environment of their own |
| e4, e5 | EXEC, a console program that ends with TerminateProcess and one that crashes |
| x6 to x11 | EXEC, `ALPHAG.EXE`, `NOFUNC.EXE`, `NOFUNCG.EXE`, `HALF.EXE`, `HALFG.EXE` and `HALFW.EXE` |
| z5, z6 | a batch file, `> NUL`, looking at the screen, and a program with windows |
| z4, z7, z8 | a batch file, `> NUL` for a program with windows, and `< NUL` with keys typed |
| d6 to d9, da, db | a batch file, `> PRN`, `> LPT1`, `> COM1`, `> CON`, `> AUX` and `< CON` |
| o4 | EXEC, COMMAND.COM whose EXIT follows a program that failed: with /C, typed, and with /K |
| u5, u6 | LoadModule and AX=4B00h, a Win16 and a Win32 program that take their time |
| u7 to u9 | LoadModule, AX=4B00h and WinExec, with a program that gets no message for 5 s (n), one that sleeps before its window (s) and a console one (c) |
| y1 to y6 | LoadModule and AX=4B00h, a DOS program and a batch file |
| l0 to l3, i1, i2 and y7 to yd | LoadModule and AX=4B00h with each kind of environment |
| k10 to k13 | a batch file started with ShellExecuteA, after AllocConsole, after FreeConsole and after both |
| k15 to k17, k20 | with `_P_DETACH`, `_P_NOWAIT` and SEE_MASK_NO_CONSOLE; k20 opens NUL |
| k14, k18, k19 | a PIF, from a console program with CreateProcessA and with ShellExecuteA, and from WSX |
| k21 | a console program that starts two DOS programs at once |
| x12 to x26 | EXEC, the programs that aren't right again, and how many rows of the screen have text; x13 to x15 `BAD.EXE` |
| a1 to a4 | two DOS boxes at once; a4 ends one with TerminateProcess |
| r4 to r9 | TerminateProcess of a DOS program or batch file that a console program started (r4, r5, r8), and of the box while one runs (r6, r7, r9) |
| h3 to h9, ha | standard handles that are files and pipes; h9 without bInheritHandles, ha a handle that can't be inherited |
| hb | a DOS program that a console program starts, whose output goes to a file |
| st1 to st6 | a batch file, START: /W, /MIN, /MAX, a batch file, a program that isn't there, an unknown switch, and nothing to start |
| st7 | a batch file, START and START /W of a Windows 3.1 program, and the screen after START of a console program |
| c1 to c9 (the last parts but one) | DOS programs whose starter's output is a file: from SetStdHandle (c1 to c3, c2 without bInheritHandles) or the command line (c4 to c9), with CREATE_NEW_CONSOLE (c4), DETACHED_PROCESS (c5), ShellExecuteA (c6) and START (c7), and START of a console program (c9) |
| nc1 to nc5 | a batch file, the console functions on the console, `> NUL`, `< NUL`, a file and `> PRN` |
| yl, ym and YB | LoadModule and AX=4B00h with an empty environment and with none, and a batch file with AX=4B00h and WinExec |
| u11, u12 | WinExec of a program with a window, and WinExec, LoadModule and AX=4B00h of one that never waits for input |
| r10, r11 | r5 again, and the exit code right after TerminateProcess of a box in which a DOS program runs |
| p1 to p5 (the last part) | a DOS program with pipes and files as its standard handles: AX=4400h, what AH=02h, 06h and 09h write, a read that waits, one at the pipe's end, and the console input functions |
| i1, i2 (the last part) | a batch file, the console input functions with `< IA.TXT` and at the end of a file |
| HP1 to HP3, H5 | batch files whose output is a pipe |

WIN.INI's `run=`, which starts the probe, takes no arguments, so the name
of `WSX.EXE`'s copy says which of the eighteen parts runs: `WSX2.EXE` for e1
to f5, `WSX3.EXE` for g1 to g3, `WSX4.EXE` for t3 to x1, `WSX5.EXE` for s2
to x2, `WSX6.EXE` for p1 to x5, `WSX7.EXE` for v2 to q6, `WSX8.EXE` for i1
to r3, `WSX9.EXE` for u1 to x11, `WSX10.EXE` for z5 to x12, `WSX11.EXE` for
k12 to yd, `WSX12.EXE` for a1 to x15, `WSX13.EXE` for t9 to db, `WSX14.EXE`
for r8 to r9, `WSX15.EXE` for the PIF, `WSX16.EXE` for k21 and st6,
`WSX17.EXE` for c1 to r11 and `WSX18.EXE` for the pipes. o3 is a run of
`O3.BAT` with `--kind dos`, on a copy of the image that starts in Windows
98 SE's DOS.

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

The parts from the tenth on need `--put` for `O4.TXT`, `IA.TXT`, `Z.TXT`,
`QPIF.PIF` and `C:\PRB\IN.TXT` too. The results of the parts after the first
have `-end`, `-shell`, `-box`, `-environment`, `-errors`, `-tasks`,
`-boxes`, `-ends`, `-consoles`, `-modules`, `-handles`, `-devices`,
`-killed`, `-pif`, `-start`, `-starters` and `-pipes` in their names, and
those of o3 `-dos`. In those of h5, "(COMMAND.COM's message)" stands for a
text of Windows'. The rust-dos ones are of the branch of #5762 at 91b3eb04d,
`-starters` of that of #5783 at 7fc94bc2d, and, for the first three parts, of
main at 265f399a9, where each program's DOS stub ran.

The branch gives what Windows 98 SE gives, but for:

- the DOS boxes that stay open as "Finished", which end (#4218);
- three states in which Windows 98 SE hangs, and the branch goes on: a DOS
  box that TerminateProcess ended while a batch file of its console program
  waited for a console program (r3, r7), a PIF that a console program starts
  with CreateProcessA (k14), and a batch file that sent a program's output to
  COM1, where nothing was attached (d8, da). Nor does its COMMAND.COM fail
  with a pipe as its standard output (h7, H5);
- the order of lines that two programs write at the same time, such as the
  first line of a program with windows and the next lines of the batch file,
  or those of two DOS boxes (a1 to a4, m2);
- how long an EXEC took, where that is near a second;
- the blank line that MORE writes first (b4c), and one of two blanks before
  the `>` of an ECHO line (s2, s3, v1);
- the dialog boxes about a program that can't start (x4, x5, x8 to x10, x13
  to x15, x22 to x25) or crashes (e5): it writes the reason to the DOS
  screen, so the screen has other rows of text (x21 to x25). In t9 the
  screen still has the text from before Windows started;
- `NOFUNC.EXE` and `NOFUNCG.EXE` (x7, x8, x23), which start, as any program
  does that needs a function the built-in Windows lacks, and end when they
  call it;
- WriteConsoleInputA, which it doesn't have: `CHC.EXE` ends there (z7, z8,
  db), and with a key typed the read goes on as in z3;
- a Win16 program that keeps the processor, which its DOS box doesn't wait
  for (i3, i7), and WinExec or AX=4B00h of a DOS program, which returns after
  the DOS program has run (w1, y3, y4);
- the variables of an environment block that the program has freed, which
  Windows 98 SE still found there (ya, yd). The branch gives the system's;
- a batch file that AX=4B00h starts with an environment that its block names,
  which wrote nothing in Windows 98 SE (y6), and runs here as it does there
  without one (YB);
- the room for variables, which grows without /E (j1, j2);
- `BAD.EXE` in a batch file (x1), which goes on after it here;
- STARTUPINFO's flags of i1, 1 there and 401h here, as both give the other
  programs with windows that a DOS program started, and the time that r9
  took;
- the end of a file: AH=08h, which didn't come back there (i2), takes a key
  here;
- START's console program, which writes to the DOS box's screen here and not
  there (st7b), as it has no console of its own;
- PATH, which has Windows' folders alone there (CP.OUT). Here it is the one
  of rust-dos, and COMMAND.COM looks in Windows' folders after it;
- AX=4400h's word for a pipe as the standard error, 80A0h there and that of
  the standard output here (p1, HP2).

Not probed, and our choice here: PAUSE, CHOICE, DATE, TIME, DIR /P, SORT,
FIND and MORE in a COMMAND.COM whose standard input is a file or pipe read
that. Of a pipe the filters take what is there, without waiting for more,
and PAUSE takes a key if there is nothing. COMMAND.COM's lines end with the
file, at a ^Z and at once with NUL, and what a line has past 127 characters
is dropped. A program that gets a console of its own keeps an output that is
NUL. AH=0Bh finds no character at a pipe's end, as at a file's (i2).
ReadFile finds the end of a pipe whose DOS program has ended: the probe asks
PeekNamedPipe, which succeeds for the empty pipe on both, ended or not (p1,
HP1 to HP3, H5: "hasn't ended"). START keeps the blank before a redirection
for every kind of program, and c9 shows it for a console program.

DOS boxes run at once here only while they are in text mode and real mode,
and the first one leaves 256 KB of conventional memory, since they share the
first megabyte. No case tests one that doesn't.

## What Windows 98 SE does

- **A console program:** the batch file's next line runs, and EXEC
  returns, after the program has ended. ERRORLEVEL and AH=4Dh give the low
  byte of its exit code (1234h gives 34h, 100h gives 0), with 0 in AH.
- **A program with windows**, a Win32 or a Windows 3.1 one: the start
  returns at once, with 0 as ERRORLEVEL and from AH=4Dh, also when
  ERRORLEVEL was 9 before. The start takes less than a second and waits
  neither for the program's window nor for its first message (i1, i2, i4
  to i6), and the program's first lines mostly come before the DOS
  program's next ones. A Win16 program that keeps the processor holds the
  DOS box until it lets go of it (i3, i7). The program goes on after the
  DOS box has ended.
- **START** gives 0 at once for either kind. START /W waits for either and
  gives its exit code. /MIN gives the program SW_SHOWMINNOACTIVE and /MAX
  SW_SHOWMAXIMIZED. A program that isn't there, a switch START doesn't know
  and no program at all give 255 (st1 to st4, st6). A batch file or DOS
  program gets the system's environment from START, a Windows program
  START's own (st2, st5).
- Each program has the DOS program's current directory, its environment
  (or the one of EXEC's parameter block) and its command tail. The command
  line starts with the full short path, in quotes for a program with
  windows. Without arguments it ends in a blank (g2, g3). A change of
  the current directory in a console program doesn't reach the batch file
  (f5).
- **A new DOS box has the system's environment**, whatever the program
  that starts it has or gives CreateProcessA (s1 to s3, p1, q4, q5, and q1
  for the program with windows). The DOS program of a console program runs
  in that one's console and has the environment that CreateProcessA gives,
  or else the console program's own (q1, q6, k1, k2, k5, k6, k9), unless
  it is started with CREATE_NEW_CONSOLE or DETACHED_PROCESS (k3, k4, k7,
  k8).
- ShellExecuteA and `_P_DETACH` give a batch file the system's environment
  (k10, k15). With SEE_MASK_NO_CONSOLE and `_P_NOWAIT` it runs in the
  caller's console, with the caller's (k16, k17). A console that the program
  got from AllocConsole counts as one (k11, k13), and after FreeConsole
  alone there is none (k12). A PIF gets the system's (k18, k19).
- A console runs one DOS program at a time: a second one that the same
  console program starts begins when the first has ended (k21).
- A Win32 program that a Win16 program starts has the Win16 program's
  environment, also when LoadModule or EXEC names another (q2, q5, u1 to
  u4). A Win16 one has the one that they name (u2, u4), and the system's
  where they name none and from WinExec (w2, q3, u1, u3). An empty block
  gives no variables (y7). A program that loads its own segments gets the
  starter's in place of one that they name (l1 to l3, i1).
- **LoadModule, AX=4B00h and WinExec** of a program with windows return once
  it waits for input or has ended (u7 to u9), and of a console program at
  once. LoadModule of a DOS program or batch file gives 22 and starts
  nothing, while AX=4B00h starts it, with the system's environment (y1 to
  y4, YB).
- `%NAME%` gives the first variable of that name in any case. Windows names
  its `windir` in small letters, and `SET windir=` adds a `WINDIR` after
  it, so `%windir%` stays Windows' folder (v1, v2).
- **A program that can't start** gives 8 when it is a console program and
  FFh when it is one with windows, a Win16 one too (x2 to x4, x7 to x11, x21
  to x26). EXEC itself doesn't fail. A file for another processor runs its
  DOS stub (x12, x19), which gives 1 in the others (x5, x6, x18, x20).
- `BAD.EXE`, marked as a library, runs and ends with its own exit code. A
  dialog box comes at its end (x13 to x15). In x1 its batch file didn't go
  on.
- A console program that ends with TerminateProcess gives the low byte of
  that code, and one that crashes gives FFh, with 0 in AH (e4, e5).
- **Two DOS boxes run at once** (a1 to a4, m1, m2, r1).
- **NUL, PRN, LPT1 and COM1 look like the console** to a console program:
  its handles for them are a console's, with no STARTF_USESTDHANDLES. What it
  writes there isn't on the screen (z5, d6 to d8), but what it writes to
  `> CON` is (d9). One that reads `< NUL` gets the keys typed (z3, z7, z8).
  GetConsoleMode fails for NUL that the program opened itself (k20). A
  program with windows has no handle there (z2, z4, z6).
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
  goes on (t2; its DOS box had ended by itself, so the exit code is 0; and
  t3). So do the programs of another DOS box (r1, a4). A DOS program or batch
  file that the console program started can't be stopped: TerminateProcess
  gives its process the exit code at once, but it runs to its end, and only
  then does the box's batch file go on (r4, r5, r8) or, if the box was
  terminated, does the box's process end (r6, r9). A box whose inner batch
  file waited for a console program never ended (r3, r7).
- **The exit code of a DOS box** started as COMMAND.COM /C or as a batch
  file is 0, whatever its last program ended with (c1, e1, e2). That of a
  DOS program is its own (d4, e3). COMMAND.COM /C from a DOS program or a
  batch file gives 0 as well, without Windows too (o1 to o3), and so does
  one that ends with EXIT after a program that failed, with /C, with /K and
  with its lines from a file (o4).
- A DOS box started as a batch file or a DOS program, not as COMMAND.COM
  /C, stays open as "Finished - ..." when a console program wrote to its
  screen, and its process doesn't end until its window is closed (b4, b6,
  b8, d1, d5, n1, f1, f2, f4, f5). With no text on the screen it closes by
  itself (t9, x16 to x26).
- The files and pipes that STARTF_USESTDHANDLES gives a DOS box are the
  standard handles of its DOS programs, its console programs and a batch
  file's built-in commands (h1 to h8), the standard error apart (h4, h5),
  also without bInheritHandles and with a handle that can't be inherited (h9,
  ha). A DOS program that a program starts writes to that one's own output
  file (hb, c1 to c3, c8), unless it starts with CREATE_NEW_CONSOLE,
  DETACHED_PROCESS, ShellExecuteA or START (c4 to c7).
- **A pipe** gets what a DOS program writes with any of INT 21h's functions.
  A read waits while it is empty, and at its end, with no writer left, fails
  with 5 (p1 to p4). AX=4400h gives 80E2h for one to write to and 80A1h for
  one to read.
- **AH=01h, 06h to 08h, 0Ah and 0Bh** read the file or pipe that is the
  standard input, and echo to the standard output. A line ends at its CR, and
  the LF after it is the next character (p5, i1).
- **The console functions** take a console program's NUL and PRN as the
  console (nc1 to nc3, nc5), and fail with 6 for a file (nc4).
- WinExec, LoadModule and AX=4B00h of a program with windows return after
  about 10 s when it never waits for input (u12).
- The exit code that TerminateProcess gives a DOS box is there at once, while
  its process isn't signaled until the DOS program in it has ended (r11).

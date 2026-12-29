# Brickbuster shutdown

## Windows 98 SE in 86Box

The original 1995 Win16 BUSTER.EXE (79,872 bytes) keeps its
original task and module registered after the window closes.
The observer checks the task's handle with ToolHelp and
compares its module with the one recorded at launch.

The reference runs Windows 98 SE on the standard AX6BC,
Pentium II 350 and S3 ViRGE preset in 86Box 6.0 (build 9001).
For a repeat, build bxquit.c with Open Watcom and copy the
original Brickbuster game folder's files into C:\BRICK on a
disposable Windows 98 SE guest image. The observer changes to
that directory before it starts BUSTER.EXE. It posts the
system menu's Close command and records its results in
C:\BXQUIT.TXT.

```sh
wcl -q -bt=windows -l=windows -zW bxquit.c toolhelp.lib
rust-dos-lock shared --name brickbuster-native -- \
    python tools/guest_probe.py --kind windows --image IMAGE \
    --put 'bxquit.exe=C:\BXQUIT.EXE' --run 'C:\BXQUIT.EXE' \
    --log 'C:\BXQUIT.TXT' --done done --out OUTPUT
```

Add one --put for each of the original game files unless they
are already installed at C:\BRICK on the guest image. The
result rows report booleans for the window and original task
and module, and a count for module usage.

## Supplementary Windows for Workgroups 3.11 run

The original 1995 Win16 BUSTER.EXE (79,872 bytes) keeps its task
registered after Alt+F4 closes its window. Program Manager can
continue while the task remains alive. ToolHelp sees the
windowless task in both observations after closing the game.

## Repeat the observation

Build the Win16 observer using Open Watcom with its h and h/win
directories on INCLUDE.

```sh
wcl -q -bt=windows -l=windows -zW qwatch.c toolhelp.lib
```

1. On a disposable copy of the packaged Windows for Workgroups
   3.11, put the observer at C:\QWATCH.EXE. Use the original game
   files installed in C:\CD. When using Rust-DOS to boot the
   packaged Windows, set builtin_windows and game_fixes to
   false.
2. Change to C:\CD in DOS and run WIN BUSTER.EXE. At the game
   window, press Ctrl+Esc and switch to Program Manager.
3. In Program Manager, use File > Run to run
   C:\QWATCH.EXE before. Switch back to Brickbuster using
   Ctrl+Esc, then close its window with Alt+F4.
4. Back in Program Manager, run C:\QWATCH.EXE after and then
   C:\QWATCH.EXE later. The observer appends to C:\QWATCH.TXT.

The results table records window presence as 0 or 1. Task and
module handles vary across runs. Compare them within the same
Windows session. The reference ran the packaged Windows for
Workgroups 3.11 on Rust-DOS main
81bf65ae380b0da4e449744b9d5c615f87526e9d with built-in Windows and
game fixes disabled.

# Brickbuster shutdown on Windows for Workgroups 3.11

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

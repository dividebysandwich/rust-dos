# Silent Thunder: A-10 Tank Killer II

Use the original English CD release with SHELL.EXE 1.0. Install the
full game from the CD to the default SIERRA/A10_II directory. The
installer's optional CD speed test can divide by zero with an unlimited
CD drive (#1389). With a quad-speed drive the test passed and the full
install completed. The scene starts the installed game and keeps the
original CD mounted. Set `$installed` to the installed C drive folder,
`$disc` to the CUE sheet alongside its BIN, `$exe` to the emulator and
`$work` to an existing private work folder.

```powershell
rust-dos-lock shared --name thunder-menu -- python fixtures/run.py fixtures/silent-thunder/menu.plan.json --setup voodoo3 --arg "installed=$installed" --arg "disc=$disc" --exe $exe --work $work --name menu --no-state-cache
```

The plan sends Escape during the intro on a 640 by 480 Windows 98 SE
desktop with 256 colors. At 7500 ms the player should see the main
menu. On 8885b5842, USER32 places the window at x=65531 instead of -5
and the desktop remains visible (#4818). The two picture hashes on
that build were `138b6acad60cf69ba077199c559085a0` at 4000 ms and
`4c0eed925609967691d7cde8cc2f7ec2` at 7500 ms. The latter was at
524139076 instructions. The program was still active and the log
showed GDI32.BitBlt calls from 004287BD.

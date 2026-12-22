# LEGO Island configuration without the bundled MFC42

Use a private copy of the default English installation. The setup
program supplied CONFIG.EXE 1.0.0.1. Leave out MFC42.DLL from this
copy and check that none is available elsewhere on its C: drive.
Keep the other installed files, including MSVCRT.DLL. Start with
Music enabled in the installation. The scene uses no CD and no
patch. It exercises only the configuration program.

In PowerShell set `$drive` to this C: folder, `$exe` to the emulator,
`$runs` to an existing work folder and `$name` to a new run name.
From the checkout run

```powershell
rust-dos-lock shared --name lego-music -- python fixtures/run.py fixtures/lego-island-portable/music.plan.json --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --no-state-cache
```

The plan starts from power-on with the built-in Windows 98 SE
desktop at 800 by 600, Pentium II, 128 MB and Voodoo3. It clicks
Music, then OK. The startup commands run CONFIG.EXE again, and the
last click cancels the second dialog. Compare the four stops with
`python fixtures/compare.py RUN_A RUN_B`. Check the first and third
Win32 answers for a built-in MFC42, both exits for code zero and
the Music checkbox for the change from checked to clear. The
installed folder stays unchanged because the plan uses an overlay.

The existing `fixtures/lego-island` plan checks precedence with the
bundled runtime present.

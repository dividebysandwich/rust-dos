# Comanche Gold

Use the English CD of version 1.00.00. From D: run C3G\SETUP.EXE,
select Large Install and use the default directory. Take the entire
C: folder before the first launch. A previous run can change the
saved video mode. Keep the CD mounted read-only.

The startup plan runs WC3.EXE in its default full-screen mode. It
takes two pictures without input. The desktop starts at 800 by 600
in the built-in Windows 98 SE with a Pentium II, 128 MB and Voodoo3.
The game also has a windowed option, /w, which does not exercise this
failure.

In PowerShell set $drive to that C: folder, $disc to the ISO, $exe to
the emulator and $runs to an existing private work folder. Use a fresh
$name for each build.

```powershell
rust-dos-lock shared --name comanche -- python fixtures/run.py fixtures/comanche-gold/startup.plan.json --setup voodoo3 --exe $exe --work $runs --name $name --arg "installed=$drive" --arg "disc=$disc" --no-state-cache
```

Compare with `python fixtures/compare.py RUN_A RUN_B`. Check the
Win32 activity, the program name and the log as well as the pictures.

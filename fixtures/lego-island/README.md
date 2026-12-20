# LEGO Island configuration

The English CD release of LEGO Island includes CONFIG.EXE 1.0.0.1
and MFC42.DLL 4.2.6068 in the application folder. No patch was applied.
Use the default installation under `Program Files/LEGO Island`, with
that DLL in place. The plan waits for the configuration dialog and
clicks Cancel. It checks the original runtime still loads when
there is also a built-in fallback. It does not start the game.

Set `$drive` to the installed C: folder, `$disc` to the ISO, `$exe` to
the emulator and `$runs` to an existing work folder. Use a new run
name each time. From the repository root in PowerShell, run

```powershell
rust-dos-lock shared --name lego-config -- python fixtures/run.py fixtures/lego-island/config.plan.json --setup voodoo3 --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name config --no-state-cache
```

The plan uses the built-in Windows 98 SE desktop at 800 by 600,
Voodoo3, 30000 cycles. At the dialog stop the saved `/api/win32`
answer lists MFC42.DLL with `builtin` false. The program exits
with code 0. The table shows the frame hashes on main a0fb2a6972 from
`fixtures/compare.py --table`.

| Stop (ms) | Picture |
|---|---|
| opened+300 | `b5a2a218e9dd809fd2c222912375548a` |
| opened+1300 | `fa01ebe5c9321260f18ca7880463ec20` |

# LEGO Island

## Configuration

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
with code 0. The table shows the current frame hashes from
`fixtures/compare.py --table`. The open dialog uses the explicit
small icon measured in `fixtures/probe-caption-icon`. Only its icon
changed from the earlier scene.

| Stop (ms) | Picture |
|---|---|
| opened+300 | `57faaac8b84ef8e271e1fed04ef5d3c8` |
| opened+1300 | `fa01ebe5c9321260f18ca7880463ec20` |

## Game startup

The startup plan runs the original launcher from the same installation.
It uses the same machine at 150000 cycles. The disc and the two
executables, MFC42, MSVCRT and LEGO1 are checked by hash. Keep the
default installation and registry settings. Other installed files and
the registry are not checked.

```powershell
rust-dos-lock shared --name lego-startup -- python fixtures/run.py fixtures/lego-island/startup.plan.json --setup game-voodoo3 --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name startup --no-state-cache
```

Check the D3DRM calls in `emulator.log` as well as the pictures. The
game queries for the second root interface, retains it and creates
two frames with no parent. The next call is CreateDeviceFromD3D.
This scene does not establish that the game is playable.

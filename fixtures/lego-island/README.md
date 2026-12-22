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
The plan's three pictures come before the first film.

## Information Center

`center.plan.json` skips the films with the space bar, waits in the
Information Center while the Infomaniac talks, and clicks the Infomaniac.
The game asks Pick which model is under the pointer. The answer decides
whether the figure comes to the front, which the last picture shows.

```powershell
rust-dos-lock shared --name lego-center -- python fixtures/run.py fixtures/lego-island/center.plan.json --setup game-voodoo3 --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name center --no-state-cache
```

It uses the installation and the machine of the game startup, with the
software renderer. Two runs give the same pictures, instruction counts and
answers. A build without CreateTextureFromSurface returns to the prompt
before the first stop, and `emulator.log` names the call.

| Stop (ms) | Shows | Picture |
|---|---|---|
| 7000 | nothing yet | `992e576bf471eef226c1657a6637df18` |
| 10000 | a film | `fac3252e1ae0545f0e6c957f83469b5c` |
| 13000 | the Infomaniac in front | `b114a0eb88b196a535e08758d55eb54d` |
| 16000 | the figure beside the desk | `b43a7054655f9b4c4802a31523cd3722` |
| 24000 | the same, talking | `e0f5baf2fcb0e92df41f282ff3f38920` |
| 25000 | the same, just before the click | `b43a7054655f9b4c4802a31523cd3722` |
| 28000 | the figure in front after it | `e0637d81c963b99e0bd508802e8af90e` |

## Saved player

`saved-player.plan.json` runs the game twice, one start after the other.
In the first, the plan skips the films with the space bar, opens the
registration book and signs in the made-up player BOB. Escape and a
click on the green brick quit the game, and the space bar and Escape
skip the credits and the second start's films. In the second start the
plan opens the book, cuts the speech short with the space bar and clicks
the saved name as soon as it is there.

```powershell
rust-dos-lock shared --name lego-player -- python fixtures/run.py fixtures/lego-island/saved-player.plan.json --setup twice-voodoo3 --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name player --no-state-cache
```

It uses the software renderer and 40000 cycles. The installation must
hold no saved player, which `saved-player.files.json` checks. Without
the game fix `lego-island-read-twice`, LEGO1.DLL deletes a film's read
twice and the game ends with a page fault after the last click. With it,
the book closes and the player is back in the Information Center.

The crash depends on the time of the last click to a few tenths of a
second, so a change to the game's timing can make the scene miss it. A
copy of the setup with `game_fixes=false` shows whether the scene still
gets there.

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
the registry are not checked. A build from before the game fix
`lego-island-read-twice` refuses the setup's `game_fixes` line, so run
it from a copy without that line.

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
before the first stop, and `emulator.log` names the call. Such an old
build also needs the copy of the setup without its `game_fixes` line.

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

`saved-player.plan.json` runs version 1.0 of the game twice, one start
after the other. In the first, the plan skips the films with the space
bar, opens the registration book and signs in the made-up player BOB.
Escape and a click on the green brick quit the game, and the space bar
and Escape skip the credits and the second start's films. In the second
start the plan opens the book, cuts the speech short with the space bar
and clicks the place of the saved name's check mark as the book opens.

```powershell
rust-dos-lock shared --name lego-player -- python fixtures/run.py fixtures/lego-island/saved-player.plan.json --setup twice-voodoo3 --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name player --no-state-cache
```

It uses the software renderer and 40000 cycles.
`saved-player.files.json` checks the programs, their libraries,
`REGISTRY.REG` as the game's own installer and configuration program
left it, set up for the Voodoo3, and that no player is saved yet.

Without the game fix `lego-island-read-twice`, LEGO1.DLL deletes a
film's read twice, and the game ends with a page fault after the last
click: the stops from `loaded` on show the DOS prompt. With it, the book
closes and the player is in the Information Center. A build from before
the fix refuses the setup's `game_fixes` line, so run it from a copy
without that line.

The second start's stops count from its change to 640x480. The crash
depends on the time of the last click to a few tenths of a second, so a
change to the game's timing can make the scene miss it. A copy of the
setup with `game_fixes=none` shows whether the scene still gets there.

Pictures with the fix, on the build of 91be1616:

| Stop | Shows | Picture |
|---|---|---|
| 32500 | the first start's Information Center | `b43a7054655f9b4c4802a31523cd3722` |
| 45500 | the book with BOB typed in | `cd241ce8c6acb3df137335746bafb537` |
| 51500 | BOB signed in | `27eace0ec0dccdc150b0588afe512600` |
| second+36000 | the second start's Information Center | `b43a7054655f9b4c4802a31523cd3722` |
| second+41000 | the book, just before the click | `79adef315ca4aeb684439aab0db8cf79` |
| second+44000 | the book closing | `17ea1fbd34078e8852862b683459b0d6` |
| second+48000 | the saved player loaded | `7d3105dfeab8df0e2bc79766bbeb0f89` |
| second+52000 | the same, after the speech | `92f2b19cb9cdffa2fa554ce474179bd9` |

## Walk

`walk.plan.json` signs in the made-up player BOB in version 1.0 of the
game, picks Mama, leaves the Information Center through its door and
walks and turns on the island. It is the scene for Direct3D Retained
Mode: each frame has hundreds of groups, most of them out of the view or
behind the player.

```powershell
rust-dos-lock shared --name lego-walk -- python fixtures/run.py fixtures/lego-island/walk.plan.json --setup game-voodoo3 --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name walk --no-state-cache
```

The setup `game-toadforce` plays it on the ToadForce, which transforms
the vertices itself. Both use the software renderer at 150000 cycles.
`walk.files.json` checks the programs, their libraries, `REGISTRY.REG` as
the "Saved player" scene has it, and that no player is saved yet. A
build from before the game fix `lego-island-read-twice` refuses the
setups' `game_fixes` line, so run it from a copy without that line.

The keys that skip the films and the click that opens the book come at
fixed times, since the Information Center's picture before the click
differs between the cards. The plan then waits for the open book, whose
picture is the same on both, and all later input counts from it. The 3D
screens after it differ between the cards too, so look at the pictures
when a build changes the game's timing.

Pictures, the same on the builds of 91be1616 and of main at 407b0836:

| Stop (ms) | Shows | Voodoo3 | ToadForce |
|---|---|---|---|
| 34000 | the Information Center | `b43a7054655f9b4c4802a31523cd3722` | `d1eb18ca80431d508e963f7ccb19b8e7` |
| book+3750 | the book with the name's first letters | `fa92b702c884deed5773ab159e5af2ae` | `fa92b702c884deed5773ab159e5af2ae` |
| book+17150 | BOB signed in, Mama dropped on the map's "i" sign | `94662c365c4523a061b275b363367981` | `f5c16217fd6d6b6c816f676437051607` |
| book+23150 | the map without Mama, before the click on the arrow | `46334938e428d45eba47f2e72c3dcf42` | `b1707c1ce7f1b87f21e2c2779fe9ba34` |
| book+28150 | the floor's elevator | `bdd334bb4f2f9f75503b060ed2e2be1f` | `c5a0374a4bd162c332df43ed0406ead1` |
| book+33150 | the door to the island | `27bfc64185d37674d1faa19dfb5e9726` | `69b1a65c971ff1f5ef238900ce980d85` |
| book+40150 | outside the door, before the walk | `bd95592fa82fedf5e196d293c3a433ac` | `f9859f5584317eba1e0161d605b7203e` |
| book+43650 | the view over the island, after walking forward | `64432ec1be368a36fdf054c5adda415b` | `61828edc2dea539bc686066a7be5f22b` |
| book+45650 | the Information Center's side, after a turn to the right | `dabba2583eb64a234e4408eee56a7670` | `96b6b98297ae88a2b03d1d0cf71a8e8d` |
| book+49650 | the edge of the terrace, after walking on | `4f08cb5ddc63cce59e506ca6db990451` | `b14fba5150c3935510016ad1cd995ef6` |

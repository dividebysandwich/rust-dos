# Combat Flight Simulator without an installed MFC42

Use the original English WWII Europe Series CD, COMBATFS.EXE version
1.0.5020, without a patch. Install it to the default directory. Keep
the installed files and registry in a private copy of C: but leave
out MFC42.DLL version 4.21.7022. Check that the copy has no other
MFC42.DLL. Set $installed to this drive and $disc to the original ISO.
The plan writes only to an overlay and mounts the disc read-only.

    python fixtures/run.py fixtures/combat-flight-simulator-portable/startup.plan.json --setup voodoo3 --arg "installed=$installed" --arg "disc=$disc" --exe $exe --work $work --name startup

Read emulator.log for the last MFC42 call and the missing ordinal.
The startup plan stops at 2000 ms. To see the next step, run the same
command with intro.plan.json and a fresh run name. It presses Esc at
2000 ms and checks again at 4000 ms. Neither plan checks gameplay.

On main cb790c3a2, missing MFC42 ordinal 1134 appears on the DOS
screen and in the log.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000050 | 3063 | `31ebad6aede1a2c16e178d846a9f179f` | `545882d8df515788c1455f0d1cfe13b1` |

On c903f2ba2 the call to AfxEnableControlContainer succeeds and the
game updates its window. The log reports missing MFC42 ordinal 1651.
Switching back to text mode leaves only the DOS prompt on screen.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000050 | 8917 | `80926009001134634ff69b095938697b` | `8ce2621b690606e44d72cf914f9c5579` |

With intro.plan.json on main a1ceb6a57, the game has returned to DOS
by 2000 ms with missing ordinal 1651.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000050 | 8917 | `80926009001134634ff69b095938697b` | `8ce2621b690606e44d72cf914f9c5579` |
| 4000 | 4000000050 | 11420 | `80926009001134634ff69b095938697b` | `8ce2621b690606e44d72cf914f9c5579` |

On 207e03df4, CWnd::Attach succeeds. The game shows the opening
movie at 2000 ms. After Esc, it returns to DOS with missing ordinal
414 before the second stop.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000050 | 19663 | `0f9aca34b3d864b8e849c55d9fbc86cf` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 4000 | 4000000050 | 50864 | `80926009001134634ff69b095938697b` | `8ce2621b690606e44d72cf914f9c5579` |

## Free Flight

free-flight.plan.json starts from power-on and plays the way through the
game: Esc at the opening film, Free Flight, Fly Now, E to start the
engine, 0 for full throttle, a take-off, a turn to the right, Esc and Yes
to end the flight, Home, Exit and Yes. The last stop is the prompt, and
emulator.log ends the game with exit code 00.

Look at the pictures. The page before the flight has Day, Haze and None
under the time and weather, and Interlaken in the airfield box, which the
game draws itself. The ground is in view at 65000 ms and gone at
72000 ms, and the altimeter and the compass have moved at 76000 ms.

On main 9ffda7a30 the click on Free Flight ends the game with missing
MFC42 ordinal 4425 and exit code FF. With the ordinals:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2700 | 2700000050 | 21397 | `4aa94d16c1fa9b6a6dfc0ff9708f6e40` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 6000 | 6000000016 | 87904072 | `7b3d7204ba5372e7e02bd5d28ad573db` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 10000 | 10000000016 | 206923398 | `d38730707923d92ba18526019981eeac` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 20000 | 20000000016 | 497045313 | `e310ab79cd8d50ed6671cf8cc17fdaa9` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 45000 | 45000000016 | 1210306559 | `37a6db76b1b07c0dc196c0aefe229f0c` | `d4615345ad6a1fe86d973c8fa7336e0c` |
| 50000 | 50000000016 | 1352309549 | `63ffc9f40ca18c9672680ce3ae4f031d` | `d4615345ad6a1fe86d973c8fa7336e0c` |
| 65000 | 65000000016 | 1780405346 | `eb6586783988996e506f83e51d995ccd` | `caa828fded360dfc1a4546aedb7725a3` |
| 72000 | 72000000016 | 1979001503 | `5c6b523c4c0a79890701545b9fccec1e` | `c2b1f5c26e5830b837f8ac44c9389c43` |
| 76000 | 76000000016 | 2092548905 | `08aba3fbc8e3baa1c35248de90d70236` | `c2b1f5c26e5830b837f8ac44c9389c43` |
| 78500 | 78500000016 | 2166920147 | `cf73e9e97ee6ffe87e5c940b9204588e` | `c2b1f5c26e5830b837f8ac44c9389c43` |
| 89000 | 89000000016 | 2479927420 | `1f23ad436e8610edaccaddb0a507a155` | `c2b1f5c26e5830b837f8ac44c9389c43` |
| 92000 | 92000000016 | 2569478635 | `e4023c9ddb247a618e683bc1e8bfdcef` | `c2b1f5c26e5830b837f8ac44c9389c43` |
| 95000 | 95000000016 | 2658996535 | `ab7501bbd799c43c8beff442d91dbae6` | `c2b1f5c26e5830b837f8ac44c9389c43` |
| 98000 | 98000000050 | 2664537960 | `80926009001134634ff69b095938697b` | `dc9fdc40b0ceae66224aae4ca25a2cd5` |

The control is a copy of the same installation with the game's own
MFC42.DLL 4.21.7022 in WINDOWS\SYSTEM. Its pictures are the same up to
50000 ms and again from 89000 ms. The DLL runs another number of
instructions than the built-in functions, so the flight isn't in step:
the pictures from 65000 to 78500 ms show the same flight a moment apart.

## Lists in the settings

settings.plan.json presses Esc at the opening film, opens Settings, then
the list of Image complexity, then Realism, and goes back to the main menu
and on to Quick Combat. The lists' choices are in the resource that
CDialog::OnInitDialog reads (fixtures/probe-mfc42-dialog-init).

Look at the pictures. At 12000 ms Image complexity shows Very Sparse, and
the five choices are below it at 13000 ms. At 17000 ms Flight model realism
shows Easy and Weapon effectiveness Strongest. At 27000 ms Tactical
situation shows Neutral.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2700 | 2700000050 | 21397 | none | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 7000 | 7000000016 | 117903665 | `7b3d7204ba5372e7e02bd5d28ad573db` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 12000 | 12000000016 | 259484730 | `b02280554419bbc15be670823899cd12` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 13000 | 13000000016 | 289479373 | `b7fb610b670fc4b68999fc39acba3f33` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 14000 | 14000000016 | 319478873 | none | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 17000 | 17000000016 | 409014582 | `2bd1dda7357d090dabd07f3e562df67a` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 19000 | 19000000016 | 468600643 | none | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 21000 | 21000000016 | 528157923 | `76d3598742a600c2d300c93b22bd7797` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 27000 | 27000000016 | 707333882 | `118a2522e41bea2d10873478c9e34794` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |

A copy with the game's own MFC42.DLL draws the same six pictures. On main
050141ad0 the four lists are empty:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2700 | 2700000050 | 21397 | none | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 7000 | 7000000016 | 117903649 | `7b3d7204ba5372e7e02bd5d28ad573db` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 12000 | 12000000016 | 259484705 | `90a6489778afe1b52fe315c81f43331a` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 13000 | 13000000016 | 289478513 | `426a5a5658bc229c4f294a5e415ff6f2` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 14000 | 14000000016 | 319454567 | none | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 17000 | 17000000016 | 408990276 | `4605a670185ad0065ca67e15048cd6cd` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 19000 | 19000000016 | 468576337 | none | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 21000 | 21000000016 | 528133617 | `76d3598742a600c2d300c93b22bd7797` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |
| 27000 | 27000000016 | 707309576 | `95e1133ecb5fc3dd4bc0792a29aa40b7` | `1219b8a25177dcf0e29fbe1b8df2b6f8` |

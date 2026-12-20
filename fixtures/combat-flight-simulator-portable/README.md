# Combat Flight Simulator startup without an installed MFC42

Use the original English WWII Europe Series CD, COMBATFS.EXE version
1.0.5020, without a patch. Install it to the default directory. Keep
the installed files and registry in a private copy of C: but leave
out MFC42.DLL version 4.21.7022. Check that the copy has no other
MFC42.DLL. Set $installed to this drive and $disc to the original ISO.
The plan writes only to an overlay and mounts the disc read-only.

    python fixtures/run.py fixtures/combat-flight-simulator-portable/startup.plan.json --setup voodoo3 --arg "installed=$installed" --arg "disc=$disc" --exe $exe --work $work --name startup

Read emulator.log for the last MFC42 call and the missing ordinal.
At 2000 ms the game has already returned to DOS. This checks only
startup, and a completed run does not mean the game is playable.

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

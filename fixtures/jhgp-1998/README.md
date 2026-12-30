# Johnny Herbert's Grand Prix Championship 1998

English Midas CD, label JHGPC98, version unknown, no patch applied.
Install from D:\SETUP.EXE on the built-in Windows 98 SE with the disc
in D: and an empty folder in C:. Choose Full with the default destination
C:\Program Files\MIE. Exit the installer without starting the game.

## Belgium practice

Run from the root of the checkout with the installed drive as GAME and
the original mixed-mode CUE sheet as DISC. The runner uses an overlay
on C: and mounts the disc read-only. The manifest identifies the launch
files, registry, Belgium circuit, shared assets and CUE/BIN pair.

```sh
python fixtures/run.py fixtures/jhgp-1998/belgium-practice.plan.json --setup voodoo3 --exe EXE --work WORK --name NAME --arg game=GAME --arg disc=DISC --no-state-cache --voodoo-workers 0
```

The Voodoo3 uses software rendering on the host. The game uses its
default Direct3D hardware acceleration, 512 by 384 in HiColour. At
100000 cycles the plan waits for the main menu, clicks Start Practice
Session and checks the outcome 38 emulated seconds after the menu.
The expected result is a cockpit and a nonzero triangle count. The
scene needs the execute-buffer limits fix for #5730.

On dfc500884 the wait matched at 20.4 seconds. The menu and loading
picture hashes were `0f2c220abe92338f2f2764b76ea99ecc` and
`5e5c7daf79ea8acf5bfb77aed55e51fa`. The game then faulted before it
could show the cockpit and returned to DOS.

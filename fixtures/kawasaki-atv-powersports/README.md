# Kawasaki ATV PowerSports

Use the retail CD installation whose notes identify version 1.11.
Run Setup on the built-in Windows 98 SE and choose the default
location. Decline optional registration. The installed C: folder
must have the default `Program Files\Encore Software\Kawasaki ATV`
directory. The CD argument is the mixed-mode CUE sheet.

## Direct3D main menu

The plan starts the game from power-on on a Voodoo3, with the
host software renderer, 100000 cycles and a fixed start time.
It waits for the renderer dialog before accepting Direct3D, for an
intro video update before skipping, and for the start of the title
scene before pressing Enter. The menu's CD playback call anchors
both captures, 2500 and 6500 emulated ms later. This event is reached
even on a build that draws the corrupt menu.

Both menu captures were at 8490 and 12490 emulated ms on main
`8bf9b4592` and the fixed runtime `c75a2d219`. Their picture hash was
`5b850c6ddd465f4a88415ec71e13bd0d` on main and
`1b077dfa526b5f18c99d2723362ac890` on the fixed runtime. The fixed
menu shows its photographs, buttons and pointer. On main at 406af278a
both are `be4512e5ae19839f3098db7681752246`, with a photograph of the mine
behind the menu. The fixed runtime's picture wasn't kept, so what differs
from it isn't known. The renderer dialog's hash is from 406af278a too: its
colors are the 16-bit ones of Windows 98 SE (#5096), and OK has the default
button's frame as it has the focus (#5177).

The log confirms that it reached the relevant path with
`Surface_Blt` calls using flag `00000010` and a null DDBLTFX.
Successful calls return `00000000`.

```sh
python fixtures/run.py fixtures/kawasaki-atv-powersports/menu.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name MENU \
    --arg game=INSTALLED_C_FOLDER --arg disc=DISC_CUE
```

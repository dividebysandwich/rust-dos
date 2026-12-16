# Kawasaki ATV PowerSports

Use the retail CD installation whose notes identify version 1.11.
Run Setup on the built-in Windows 98 SE and choose the default
location. Decline optional registration. The installed C: folder
must have the default `Program Files\Encore Software\Kawasaki ATV`
directory. The CD argument is the mixed-mode CUE sheet.

## Direct3D main menu

The plan starts the game from power-on on a Voodoo3, with the
host software renderer, 100000 cycles and a fixed start time.
It accepts the default Direct3D choice at 3000 ms, skips the
opening at 7000 ms and enters the animated title at 12000 ms.
It captures the main menu at 19000 and 23000 ms. On a working
build the photographs, buttons and pointer are visible.

The log confirms that it reached the relevant path with
`Surface_Blt` calls using flag `00000010` and a null DDBLTFX.
Successful calls return `00000000`.

```sh
python fixtures/run.py fixtures/kawasaki-atv-powersports/menu.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name MENU \
    --arg game=INSTALLED_C_FOLDER --arg disc=DISC_CUE
```

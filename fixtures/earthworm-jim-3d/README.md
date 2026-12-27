# Earthworm Jim 3D

## Release and setup

GOG's release (2000, Interplay and VIS Interactive), installed with
GOG's offline installer data and run by the game's own
`EarthwormJim3D.exe`, never GOG's launcher. No patch is applied: none
was found on GOG or among the publisher's files. `files.json` has the
XXH3-128 of `EarthwormJim3D.exe`, of `Funhouse.ttf`, the TrueType font
the game adds for its text, and of its sound libraries, `Mss32.dll`
(Miles) and `audiere.dll`.

- `--arg game=DIR` is C:, a folder with the game's files in `EWJ3D`.
  The run puts an overlay on it.

## Scene: dialogue

    python fixtures/run.py fixtures/earthworm-jim-3d/dialogue.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `EarthwormJim3D.exe` from `[autoexec]`. Each step
  waits for the game's own code (`wait_address`, found by recording
  which code runs on each screen):
  - `menu`: the main menu's loop, met at 3.75 s on main at f4b315311.
    Enter at `menu`+8 s picks Play Game.
  - `intro`: the opening (Jim and the cow in the sky), met 20 ms after
    that Enter. Enter at `intro`+4 s skips it.
  - `pick`: Pick a Game, met at 16.42 s. Enter at `pick`+3 s takes the
    empty first slot, and the opening comic plays.
  - `dialogue`: the code that runs once Jim is in his brain, met at
    56.31 s. Peter Puppy's first line ("EARTHWORM JIM...? IS THAT
    YOU...?") is on the screen from `dialogue`+30 s to the last stop.
  Shots: `menu`+5 s, `intro`+2 s, `pick`+2 s, three of the comic (from
  `pick`+7 s), and nine at `dialogue`+3 s, +15 s and every 15 s to
  +120 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE with an
  800x600 desktop, a Voodoo3 drawn in software (checked at every stop),
  `pentium_ii`, 128 MB.
  `toadforce.conf` (`--setup toadforce`) is the same with a ToadForce
  in its place, drawn in software (checked at every stop). 150000
  cycles, from 2000-11-01 12:00:00.
- **What it reaches:**
  - GDI's TrueType rasterizer with glyphs wider than 64 pixels: the
    game adds `Funhouse.ttf` with AddFontResourceA, and for each letter
    creates the font at 192 pixels to the em, draws the letter with
    DrawTextA into a DirectDraw surface's DC and reads
    GetCharABCWidthsA, then copies the ink into its textures (#4544).
  - Direct3D 6 lighting without a material: the rooms are drawn
    through `IDirect3DDevice3`'s DrawIndexedPrimitive with
    XYZ|NORMAL|RESERVED1|DIFFUSE|TEX2 vertices, lighting on and
    D3DLIGHTSTATE_MATERIAL at 0 (#4548). Its menus and text are
    XYZRHW|DIFFUSE|SPECULAR|TEX1. `video.voodoo.triangles` is 1,945,396
    at `dialogue`+30 s and 7,879,614 at `dialogue`+120 s on main at
    f4b315311.
- **Limits:** The plan doesn't play past the first dialogue. Before
  #4550 and #4552 (main at ffd340017) the dialogue's letters are cut
  (#4544) and the room behind Jim is black (#4548). On the ToadForce
  the waits are met at 4.56, 12.67, 17.22 and 56.84 s.

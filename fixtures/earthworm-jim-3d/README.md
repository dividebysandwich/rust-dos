# Earthworm Jim 3D

## Release and setup

GOG's release (2000, Interplay and VIS Interactive), installed with
GOG's offline installer data and run by the game's own
`EarthwormJim3D.exe`, never GOG's launcher. No patch is applied: none
was found on GOG or among the publisher's files. `files.json` has the
XXH3-128 of `EarthwormJim3D.exe` and of `Funhouse.ttf`, the TrueType
font the game adds for its text.

- `--arg game=DIR` is C:, a folder with the game's files in `EWJ3D`.
  The run puts an overlay on it.
- `voodoo3.reg` and `toadforce.reg` hold the key that the game's setup
  writes, `HKEY_LOCAL_MACHINE\SOFTWARE\Vis Interactive\Earthworm Jim
  3D`, with the game's folder and its language (English). Without it the
  game doesn't start. rust-dos reads a `.reg` beside the configuration
  (CONFIGURATION.md, "Registry keys").

## Scene: dialogue

    python fixtures/run.py fixtures/earthworm-jim-3d/dialogue.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `EarthwormJim3D.exe` from `[autoexec]`. The main
  menu is on the screen at 20 s. Enter at 42, 48 and 54 s starts the
  game from the main menu, and the first dialogue (Peter Puppy in Jim's
  brain: "EARTHWORM JIM...? IS THAT YOU...?") is on the screen at 130 s.
  The plan takes shots at 20, 30, 40, 46, 52 and 58 s and then every 15
  s from 70 to 250 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 128 MB.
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
    XYZRHW|DIFFUSE|SPECULAR|TEX1. `video.voodoo.triangles` is 3,203,376
    at 130 s and 11,113,954 at 250 s on main at ffd340017.
- **Limits:** The plan doesn't play past the first dialogue. On main
  at ffd340017 the dialogue's letters are cut (#4544) and the room
  behind Jim is black (#4548); #4550 and #4552 fix them.

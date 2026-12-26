# Lemmings Revolution (2000)

The CD (one data track, BIN/CUE) as D:, and the game installed from it
by its own setup (the full install, `C:\Program Files\Take 2\Lemmings
Revolution`) as C:, overlaid per run. Built-in Windows 98 SE, Voodoo3,
Pentium II, 128 MB (`voodoo3.conf`). The autoexec starts the game.

    python fixtures/run.py fixtures/lemmings-revolution/<plan> \
        --setup voodoo3 --exe <build>/rust-dos.exe --work <work dir> \
        --name <name> --arg "game=<game>/installed" \
        --arg "disc=<game>/remote/Lemmings - Revolution.cue"

## Scenes

- `continue.plan.json` (deterministic, 150000 cycles): the logos, the
  credits and the opening films play to the main menu at 135 s. The
  plan skips none of them: a tap of Esc ends nothing (#4064). At 140 s
  the pointer goes to Start New Game and clicks it, and at 144 s and
  148 s the "Continue?" question shows with Yes and No.
  - main d9a4b5337: "Continue?" is drawn in (16,0,0) on black and can
    hardly be read (#4051).
  - #4056 at c77c42f47: "Continue?" is bright red. The frames before
    the click are the same as main's.
- `level.plan.json` (deterministic, 150000 cycles): the same start, then
  at 146 s the pointer goes up to Yes and clicks it, and at 160 s, on
  the level map, it goes to the first level and clicks it. The level
  starts at about 170 s, and from 175 s to 250 s the stops show the
  lemmings walking out onto the ledge.
  - main e97125e01: each lemming is drawn inside a dark grey rectangle
    (#4074).
  - #4074's fix: the lemmings stand on the ledge with nothing round
    them. The frames before 175 s are the same as main's.

### On the ToadForce

The `toadforce` setup of `level.plan.json` runs the scene on the ToadForce,
drawn in software: `toadforce.conf` is `voodoo3.conf` with the ToadForce for
the Voodoo3 and a 16-bit desktop (`windows_color_depth=16`), the Voodoo3's.
Its named answers add `/api/win32/ddraw`'s `copies`. It doesn't reach #940's
change: its 8-bit textures are copied on the branch of #940 as on its first
commit (103 copies of 5,813,248 bytes), and the two runs give the same
results.

# LEGO Racers 2 (Windows CD)

## Release and setup

The original Windows CD release. Install from the disc with its own
installer, choosing the default destination
`C:\Program Files\LEGO Media\LEGO Racers 2`. Do not replace the game
executable, install DirectX, or apply a patch. The executable's version
is not confirmed.

- `--arg game=DIR` is the C: folder produced by that installation.
  The runner gives each run its own writable overlay.
- `--arg disc=FILE` is the source CD image, kept read-only as D:.

## Scene: DirectSound startup

    python fixtures/run.py fixtures/lego-racers-2/startup.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

The game starts from power-on without input. The first three stops are
during startup, and the 35-second stop reaches the main menu and its
music on a build that supports the game's DirectSound calls. The game
imports DSOUND.DLL ordinal 11, DirectSoundCreate8, and creates and locks
DirectSound buffers during startup. The scene stops at the menu and
does not check race rendering or music after a race starts.

The built-in Windows 98 SE runs on a Pentium II at 150000 cycles from
2001-08-18 12:00:00. The replay checks the ToadForce OpenGL renderer,
pictures, `shell_idle`, and mixed audio peaks. A matched peak alone does
not establish that the audio samples match.

## Results

Release build at `b683535a6e22a0da7908e8de8e4cc26737b1eec2`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture (XXH3-128) | Audio peak |
|---|---|---|---|---|
| 5000 | 5000000003 | 670348062 | `b51a10493295171c22c46cedc2200d9a` | 0 |
| 15000 | 15000000003 | 2150189523 | `d50a5f5cf306b1bb0bc2d52b61d1eabd` | 0 |
| 25000 | 25000000003 | 3636138356 | `d50a5f5cf306b1bb0bc2d52b61d1eabd` | 0 |
| 35000 | 35000000010 | 3890846027 | `0dde4851abf9070b74d0f0987894e7de` | 11626 |

At the last stop, main at `dc7da15f1a10db9454955f0acd06d514e75d3390`
was idle at the DOS prompt and silent. The branch showed the main
menu and played music at the same emulated time.

## Scene: Sandy Bay Dig-a-Brick

    python fixtures/run.py fixtures/lego-racers-2/arcade.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

The same installation boots built-in Windows 98 SE on a Pentium II
at 150000 cycles with the Voodoo3 software renderer. The plan selects
1 Player, Arcade, Sandy Bay, Dig-a-Brick, one lap, the default racer
and the police car. It stops on the grid before the race starts.

Main build `ee37f3167fcc9e1f571c10854479c63f1470fa19` draws large
flat polygons across the ground at 61000000003 ns, after 4324876174
guest instructions. The clipping fix at
`a02ef512ceaf05e691c40f0a895d9baf67612007` restores the textured
ground and the police car's wheels at the same time and instruction
count. The Win32 trace shows `ProcessVertices` and indexed draws. The
Voodoo3 reports no guard band through Direct3D 8, so the branch clips
processed vertices to the viewport.

| Build | Grid frame (XXH3-128) | Triangles by the grid |
|---|---|---|
| Main | `5aec64d2293d62d608f36d29739b3eb8` | 9266225 |
| Branch | `38b1f8c1f9bc81474231eda4df54d61b` | 7684573 |

### Live OpenGL

    python fixtures/lego-racers-2/replay-gl.py \
        RUST-DOS fixtures/lego-racers-2 NEW_OUTPUT_DIR GAME_DIR DISC

Voodoo3 uses software rasterization in deterministic mode. The live
replay uses the same fixed cycle count and menu choices, spaced
1.5 emulated seconds apart with 200 ms key holds. It captures the
grid every 125 ms of emulated time, allowing for the delay before
the machine pauses. Both runs reported the Voodoo OpenGL renderer.
The samples at 62789433550 ns on main and 62795801396 ns on the
branch show the same starting grid, with the race clock at zero.
Main's flat polygons cover the ground and wheels; the branch restores
them. About 6 ms separate the samples, with small differences around
the arrow and moving trackside objects.

# Caesars Palace 2000 (US CD)

Install the US CD's Typical selection from `D:\LAUNCH.EXE` under built-in
Windows 98 SE at 800 by 600, 16-bit, with the default destination.
Keep DirectX and skip the optional media player and registration.
Use the installed C root before first play and the complete read-only
disc, a CUE and its 18 BIN tracks (one data and 17 audio). The game
executable has CRC32 `9f3451f9`. `files.json` pins both inputs.

From the repository root, use a separate empty output name for each
run and a private work directory outside the checkout:

```sh
for scene in menu demo; do
  rust-dos-lock shared --name "caesars-$scene" -- python fixtures/run.py \
    "fixtures/caesars-palace-2000/$scene.plan.json" --setup voodoo3 \
    --exe "$exe" --work "$work" --name "$build-$scene" --limit 900 \
    --arg "game=$game" --arg "disc=$cue" --no-state-cache
done
python fixtures/compare.py "$work/main-demo" "$work/fix-demo"
python fixtures/compare.py "$work/main-menu" "$work/fix-menu"
```

Both plans select the primary display driver and wait for the game to
draw the title prompt. Its final letter is clipped on main, so the
wait uses the prompt's drawing code in the pinned EXE. The menu plan
presses Return and checks the choices. The demo plan lets the game
deal Blackjack and checks the instruction across the top. Look for
clipped letters in both scenes (#4849). The driver selection is a
control.

## Voodoo3 host OpenGL control

Use the completed menu run for that build, an empty new output name
and the same game and disc. This requires Pillow. From the repository
root:

```sh
rust-dos-lock shared --name caesars-gl -- python \
  fixtures/caesars-palace-2000/opengl.py --exe "$exe" \
  "$work/$build-menu" "$work/$build-gl"
```

OpenGL must draw from initialization, so this starts at power-on at
150000 cycles with the menu configuration, a new overlay and OpenGL
at scale one. It waits for the driver dialog title to match, then
replays the plan's waits and Enter presses for the driver and title.
Look for `opengl`, nonzero triangles, and a complete title prompt
and menu. Compare each shot with the other run's closest one at the
same screen. These runs are outside deterministic mode and do not
advance in step. On ea26cc4ae, OpenGL already shows the full prompt.

## Checking the draw state

Replace `fixtures/run.py` with `fixtures/caesars-palace-2000/trace.py`
above or in the Stratosphere flying plan's command. This adds the
opt-in `--trace-3d` output. In `graphics.trace.counts` under the run
directory, look for a `draw` line with `perspective=0` and `s0 tex=1`.
Check that the stage uses TEXTURE. A state change on its own does
not establish which draw used it. Older builds omit the perspective
value from the draw key.

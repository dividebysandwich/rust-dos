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

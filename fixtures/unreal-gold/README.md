# Unreal Gold

GOG's Unreal Gold (Unreal 2.26 with Return to Na Pali) on the built-in
Windows 98 SE. `files.json` has the XXH3-128 of the program, its engine
DLLs, the Direct3D driver and `Unreal.ini`.

- `--arg game=DIR` is the C: drive, with the game in `UNREAL`, under an
  overlay. Its `UNREAL\System\Unreal.ini` sets `GameRenderDevice` and
  `RenderDevice` to `D3DDrv.D3DRenderDevice`, and
  `FullscreenViewportX` and `FullscreenViewportY` to 1024 and 768. The
  release's own file names `GlideDrv.GlideRenderDevice` at 640x480.

## Scene: flyby-toadforce

    python fixtures/run.py fixtures/unreal-gold/flyby-toadforce.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- `toadforce.conf`: the ToadForce, Pentium III, 128 MB. The autoexec
  starts `UNREAL.EXE`. 150000 cycles from 2001-06-01 12:00:00, a stop
  every 5 s to 30 s, no input.
- What it reaches: the intro flyby through Direct3D on the ToadForce at
  1024x768, drawn in software (checked at every stop), from about 10 s.

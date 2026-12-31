# Kar2ouche In2Arts Opera (English PC release, 2003)

Use the original first CD for `disc` and an installed drive C folder for
`game`. The program version is unknown. To prepare the folder, start
with an empty writable C, the disc mounted read-only as D, and the same
built-in Windows 98 SE settings as `voodoo3.conf`. Run `D:\AUTORUN.EXE`,
choose Install, accept the default Typical installation, and install the
bundled QuickTime 5 when offered. Close the installer. Keep the system
files and registry the installation created. No separate Windows audio
filter is required. The manifests identify the inputs with XXH3-128.

Both plans start from power-on at 100,000 cycles, with a Pentium III,
128 MB, software rendering and an 800 by 600 16-bit desktop. They click
Run in the launcher. The next click dismisses the missing-codec dialog
on main. The module uses a 1,024 by 768 display.

- `instrument-preview` opens Text Audio and Instrumental Resource Files,
  checks the list of samples, then clicks the speaker beside Scale 1.
- `quickstart-narration` opens QuickStart, checks the guide, then plays
  Section 1, Getting Started.

Run each scene with a different name and an existing work folder.
Set `EXE`, `WORK`, `GAME` and `DISC` to the paths above and `SCENE` to
the plan's name without its suffix.

```sh
rust-dos-lock shared --name opera -- python fixtures/run.py \
    "fixtures/kar2ouche-opera/$SCENE.plan.json" --setup voodoo3 \
    --exe "$EXE" --work "$WORK" --name "$SCENE" --no-state-cache \
    --arg "game=$GAME" --arg "disc=$DISC" --limit 480
```

On main `e284410656236c4b49cc9d5b1525d390fcc15b03` both screen checks
pass. The decoder class is unavailable and both scenes have zero audio
peak through the final stop at 49 seconds. The lesson advances silently.
The peak shows whether any sound played, without comparing PCM samples.

On the Windows quick build of
`d5c24d2ac58ab4a97691b01cec7bff3563285b3b`, both screen checks pass.
The codec warning is gone. At 12 seconds the module is already switching
to its larger display, so the click lands in a blank area. The pictures
at the corresponding stops after startup match main. The missing
warning changes the instruction and flip counts and shifts the input
delivery times slightly.

The peak after Scale 1 is 5,120. QuickStart has a peak of 32,256 at
the start of the lesson and 32,768 during playback. Both runs reach
the built-in Layer-3 decoder and start DirectSound playback. These
checks use the same installed folder as main, without a separate
Windows Layer-3 decoder.

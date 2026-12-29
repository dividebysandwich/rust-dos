# AFL Finals Fever team selection

Use the original 1996 CD dump and a disposable copy of the
installed game drive. Import the original vendor classes using
the registration export from the archived Windows installation.
The manifest identifies that prepared registry and all three
disc inputs by hash.

From the repository root, run under a shared run lock with the
two builds in directories named for their revisions:

    python fixtures/probe-win16-read-class-stream/afl/replay-original-disc.py \
        OUTPUT_DIR INSTALLED_DRIVE "AFL Finals Fever.cue" BASE_EXE CANDIDATE_EXE

The base (371e9cd4e) and paired candidate (1a7d616c2) both include
the Automation active-object fix. The paired revision adds
ReadClassStm and includes intervening main changes.
The game runs in built-in Windows 98 SE at 640x480 in 16-bit color.
Each run writes to a separate overlay.

The base waits for the DOS error mentioning ReadClassStm. The
candidate checks the setup, menu and Sydney vs Adelaide team
selection frames against the hashes in teams.plan.json. The two
menu clicks follow successful setup and menu waits. Each run
records the waits it met in evidence.json.

The standard fixture runner declines a CUE image with a SUB
file. This replay uses the same deterministic debugger stop
and input helpers and mounts the original image with its
subchannel file intact.

## Clean installation

Create a blank directory with an empty `WINDOWS/TEMP` subdirectory.
Use it as the second argument in the replay command above and add
`--install`. This starts both runs from blank, separate overlays,
uses built-in Windows 98 SE in 256 colors, and drives the original
installer through the default `C:\AFL` destination. It uses the
same untouched disc image and its subchannel data.

The baseline must reach the first file rejection. The candidate must
reach the bundled Adobe Reader installer after the AFL file copies.
The replay checks the hashes of the installed launcher, main game and
first DLL. It saves the last frame and records the waits each build
met. Discs, resulting drives and captures are local artifacts.

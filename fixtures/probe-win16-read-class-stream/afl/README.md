# AFL Finals Fever team selection

Use the original 1996 CD dump and the C: drive that the clean
installation below leaves in the run's `overlay`, copied out of it.
The installer registers the vendor's classes itself. The manifest
identifies that drive's registry, which comes out the same in each
run, and the three disc inputs by hash.

From the repository root, run under a shared run lock with the
build in a directory named for its revision. More builds can be
given after it, and each is checked in the same way:

    python fixtures/probe-win16-read-class-stream/afl/replay-original-disc.py \
        OUTPUT_DIR INSTALLED_DRIVE "AFL Finals Fever.cue" RUST_DOS_EXE

The game runs in built-in Windows 98 SE at 640x480 in 16-bit color.
Each run writes to a separate overlay.

The run checks the setup, menu and Brisbane vs Adelaide team
selection frames against the hashes in teams.plan.json. The two
menu clicks follow successful setup and menu waits. Each run
records the waits it met in evidence.json.

`coin-toss.plan.json` (`--plan`) goes on from there to the Toss
menu and the match, and checks those frames and the question that
Escape asks. Its last picture, of the match after that, is saved
and not checked.

The frames are those of main at 406af278a. Their text is drawn as
Windows 98 draws it since #5713. The line of text at the top of
the game's pages moves, and the match goes on, so each hash is of
the picture at one moment of this plan. The match is played in
another way on other builds: at the same time on its clock, main at
a707e54e8 shows play in the middle of the field and 406af278a a
goal. A build that misses `live-match` can still play it right, so
look at the picture.

The comparisons with builds from before #5616, #5641 and #5661 are
in this folder's files at 10fee1159. Those builds stopped at the
missing ReadClassStm, at the missing ReleaseStgMedium and at a file
that the installer rejected. Their frames have the text of before
#5713, and the first two comparisons start from a drive with the
registry of an archived Windows installation.

The standard fixture runner declines a CUE image with a SUB
file. This replay uses the same deterministic debugger stop
and input helpers and mounts the original image with its
subchannel file intact.

## Clean installation

Create a blank directory with an empty `WINDOWS/TEMP` subdirectory.
Use it as the second argument in the replay command above and add
`--install`. This starts the run from the blank drive with an
overlay, uses built-in Windows 98 SE in 256 colors, and drives the
original installer through the default `C:\AFL` destination. It uses
the same untouched disc image and its subchannel data.

The run must reach the bundled Adobe Reader installer after the AFL
file copies. The replay checks the hashes of the installed launcher,
main game and first DLL. It saves the last frame and records the
waits that the run met. Discs, resulting drives and captures are
local artifacts.

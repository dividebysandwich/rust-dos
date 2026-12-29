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

The base and candidate both include the Automation active-object
fix. The candidate adds ReadClassStm. The game runs in built-in
Windows 98 SE at 640x480 in 16-bit color, with each run writing
to a separate overlay. At the final stop, the base is back at
DOS and the candidate shows the Sydney vs Adelaide team screen.

The standard fixture runner declines a CUE image with a SUB
file. This replay uses the same deterministic debugger stop
and input helpers and mounts the original image with its
subchannel file intact.

# My Amazing Human Body, Greek Erevnites CD

The release number is unknown. Use the original BODY_EXPLORER disc
image identified in `files.json` and an empty folder for C:. The plan
writes to an overlay and mounts the disc read-only on D:.

## Scene: setup

    python fixtures/run.py fixtures/my-amazing-human-body/setup.plan.json \
        --setup win --exe RUST-DOS --work WORK --name NAME \
        --arg c=EMPTY_FOLDER --arg disc=ISO

At 4 seconds the plan switches to D: and runs SETUP.EXE. It follows
InstallShield's Java preparation through 30 seconds. The built-in
Windows 98 SE uses el-GR, a Pentium II, 64 MiB, a Voodoo3 and 50000
cycles. The clock starts at 1999-09-01 12:00:00.

On 1ad5abebc the missing KERNEL32.CreatePipe ends SETUP.EXE with exit
code FF. On 1aa9c7792 the trace records two successful CreatePipe calls,
a successful CreateProcessA and successful PeekNamedPipe calls on both
pipes. At 5 seconds SETUP.EXE is still running and the frame hash is
`44e0ad7009e087bfecafdd54935865cd`. The Java bootstrapper encounters
the missing ADVAPI32.GetSecurityDescriptorControl (#4251). Both
processes exit with code zero, with no game installed. From 6 through
30 seconds both builds show the DOS prompt, frame hash
`f19a1c1d0ec3841c918e0d701c4dcbb6`.

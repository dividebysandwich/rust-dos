# Abomination: The Nemesis Project

## Release and setup

Europe CD release, unpatched. The disc image is a CUE sheet and eleven
tracks, identified by XXH3-128 in `files.json`. Use an empty folder for
`--arg blank=DIR`, which the runner copies to use as C:. The installer
starts from the read-only CD-ROM at D:.

## Scene: readme

    python fixtures/run.py fixtures/abomination/readme.plan.json \
        --setup installer --exe RUST-DOS --work WORK --name NAME \
        --arg blank=DIR --arg disc=CUE --limit 1200

Built-in Windows 98 SE, S3 Trio, Pentium III, 128 MB, 150000 cycles and
a fixed start time of 1999-05-01 12:00:00. The plan runs `D:\SETUP.EXE`,
keeps the default components and folders, leaves "View the readme file"
checked, then clicks Finish and accepts the DirectX setup dialog.

The last stop (178 s) is after setup has closed. On main
`d8778aae4f55a4df41922748fb909f3c87e1363d`, the installed RTF exists but
the screen returns to the DOS prompt. The installer's searches do not
find `WRITE.EXE`. The DOS picture's XXH3-128 is
`f19a1c1d0ec3841c918e0d701c4dcbb6`. With the viewer available, the
final screen should contain the readable text of the installed RTF.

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
checked, then clicks Finish and clicks the position of the DirectX
setup dialog's OK button.

On main `d8778aae4f55a4df41922748fb909f3c87e1363d`, the installer does
not find `WRITE.EXE`. The DirectX dialog is visible at 173 s and the
last stop at 178 s shows the DOS prompt.

On `32282784fec2bfb12ce67e2ea2ed1d0a79bfc59e`, the installer starts
`WRITE.EXE` with `CreateProcessA`. The WordPad window is already open
at 173 s, so the subsequent click lands inside the document. At 178 s,
the installed RTF's introduction and system requirements are readable.
The first eight stops match.

| Stop | Main picture (XXH3-128) | Viewer build picture (XXH3-128) |
|---|---|---|
| 173 s | `d560f15563a0de9f2207f2f7b375f81d` | `e072d968eddbc8c834b4efb455918eb7` |
| 178 s | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `fbae6f8af301d32cb04d7846da27379b` |

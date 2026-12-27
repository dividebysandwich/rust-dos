# Inventor Labs (1996) CD launcher

This scene needs #4260 for the license prompt. It starts the unpatched
CD's root `INSTALL.EXE` (version unknown) on built-in Windows 98 SE.
It stops before accepting the license or installing anything. It does
not cover the separate setup program or the installed game.

Use an empty folder for `game` and the original CD ISO for `disc`.
The runner copies the folder for C: and mounts the disc read-only on D:.
Use a separate existing work folder. From the repository root, run

```sh
python fixtures/run.py fixtures/inventor-labs/dirdib/launcher.plan.json \
  --setup launcher --exe "$EXE" --work "$WORK" --name launcher \
  --arg "game=$EMPTY" --arg "disc=$ISO"
python fixtures/compare.py --table "$WORK/launcher"
```

The machine has a Pentium II, 64 MB and a Voodoo3 in software with an
800x600x16 desktop. At 50000 cycles, starting at 1998-06-25 12:00:00,
the plan takes one picture after 5000 emulated ms without sending input.

## Checking the packed bitmap path

In `emulator.log` on 4c5d5181086bca0622c02e0ae57502baf0981d5f, look
for the Win16 loads of `DIRDIB.DRV` and three `GDI.CreateDC` calls with
a nonzero fourth argument and a nonzero handle returned directly. On
this build only the DIRDIB path returns a handle directly. Check that
`GDI.TextOut` uses the first handle and the following `GDI32.TextOutA`
returns 1. A driver load alone does not show that drawing succeeded.

On 1ad5abebced46015c9d3a348d9f15167fd4bdf69 the launcher also loads
the driver, but both requests go to `GDI32.CreateDCA` and return zero.
The shell is idle at 640x400 by the stop. With #4260 the launcher is
still running and shows the license prompt at 800x600.

## Results on 4c5d5181

The picture and named answers use XXH3-128. The answers cover the
program, shell idle flag and process depth from `/api/status`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000010 | 248954616 | `32cab29fa4087cf4d2df5578964e2ef4` | `effa15a9692bf7d3eb4b035424c72b1a` | 0 |

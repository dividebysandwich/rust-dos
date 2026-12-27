# Inventor Labs – Transportation (1997)

## Release and setup

Use the 1997 CD without patches. The exact game version is unknown.
Run the disc's `SETUP.EXE` on built-in Windows 98 SE with an empty C:
drive. Accept the default `C:\BUILDERS` directory, install the bundled
QuickTime 2.12 and choose Setup Later for Internet Access. Use that
installation before starting the game. The projector creates the two
XOBGLU thunk libraries on its first run.

- `--arg game=DIR` is that installed C: drive, including the Windows
  directory and registry. The runner puts writes in an overlay.
- `--arg disc=FILE` is the same CD as an ISO, mounted read-only as D:.

`files.json` identifies the CD, projector, libraries, media and setup
files. The configuration starts `C:\BUILDERS\BUILDERS.EXE` from the
root of C:. Starting in the installation directory hides #4264 because
the loader then finds the imported library in the current directory.

## Signpost

    python fixtures/run.py fixtures/inventor-labs-transportation/signpost.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

The machine has a Pentium II, 64 MB and a Voodoo3. Built-in Windows
98 SE runs at 800×600 in 16-bit colour. The plan uses 100000 cycles
and starts at 1998-06-25 12:00:00 with a US keyboard.

The plan waits for Enter Labs, the gallery, the machine shop and the
Controls panel. It clicks the signpost and records the result seven
emulated seconds later. It takes no further action.

## Results on main c054321da7f1d85ddf40f819ab8c291cc77e9ef4

At 111.32 emulated seconds, the signpost has started the local
Internet Access Setup wizard. The log shows two `ThunkConnect32` joins
with `xobglu16.DLL`, `KERNEL32.QT_Thunk` calls, and Win16
`KERNEL.LoadLibrary` loading `INETOBJ.DLL` and its import `LAUNCH16`.
The loader fix from #4265 is included in this build.

The five earlier pictures and all four waits match the run on
`1ad5abebced46015c9d3a348d9f15167fd4bdf69`. That build returned 2
from Win16 `KERNEL.LoadLibrary` and stopped with the missing-handler
error (#4264) instead of starting setup.

The named answers cover the program, presents, frames drawn and Voodoo3
2D direct grants. The last stop has `BUILDERS.EXE`, 17 presents, 2,088
frames drawn and 235 grants. The picture and answer hashes are XXH3-128
from `fixtures/compare.py --table`. The plan's frame waits use the first
96 bits of SHA-256 from `/api/frame/hash`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000000000 | 473519571 | `734c09ae082a24a4bd3bc06e7187fd77` | `baa3f6d23e01755a0c9b4090fb2169a0` |
| menu+1200 | 24536000000 | 2340630052 | `a0f26ffe1eea284f34e5c8783f0d31ce` | `1ae4383013d822df715df1cb3de293f5` |
| gallery+1200 | 28600000010 | 2708809919 | `77ed84dc782153beae63bf54ad75d45f` | `9712d454383980a3f401019f8d7b32ff` |
| wright+1000 | 102970000000 | 9730887658 | `1fa08e80651622319f8338b2fac3e488` | `f491739e72b42b4a2f0cfce57a19b06f` |
| controls+700 | 104320000000 | 9863097743 | `8336aa206353c90d750948603b6d737f` | `5596a302c79a4c5cf39357309c3e500d` |
| controls+7700 | 111320000000 | 10548792926 | `c4d7c5979b638718265730341ac9d94e` | `2022e856b12a6ed7ddd1f9cb336abe4b` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 23336831270 | 2221099154 | 18326 |
| gallery | wait_frame | 27400000000 | 2607688551 | 2760 |
| wright | wait_frame | 101970000000 | 9632671139 | 73260 |
| controls | wait_frame | 103620000000 | 9793249487 | 540 |

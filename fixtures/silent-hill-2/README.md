# Silent Hill 2 (CD, US release)

## Release and setup

The scene runs the setup on the first of the game's three discs, and
nothing has to be installed. The release is the US one on three CDs;
its exact version is unknown. The image's XXH3-128 is in `files.json`.

- `--arg filler=DIR` is a folder with one file, `FILLER.DAT`, of
  1,887,436,800 zero bytes (1.8 GB). It becomes C: in the machine. The
  run copies it, so the copy needs that much room in the work folder.
- `--arg disc1=FILE` is the first disc's CUE sheet, which is D:. The
  scene doesn't swap discs.

## Scene: setup-space

    python fixtures/run.py fixtures/silent-hill-2/setup-space.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg filler=DIR --arg disc1=FILE

- **What it runs:** `SETUP` in the disc's root folder, InstallShield
  6. The plan clicks Next on the welcome page at 10 s, Yes on the
  licence at 15 s and Next on the destination at 20 s. At 25 s it picks
  "Movies on Hard Disk" (2.2 GB), and at 28 s it clicks Next.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, the
  ToadForce (checked at every stop), `pentium_ii`, 128 MB. 200000
  cycles, from 2002-12-01 12:00:00.
- **What it reaches:** the setup asks for the free space of C: with
  GetDiskFreeSpaceExA after the Next at 28 s (the emulator's log has
  the call). With 1.8 GB in the folder, a build that gives the folder
  less than 2.2 GB free shows "There is not enough space to install
  these option(s)" at 35 s, and one that gives it more shows the
  "Select Program Folder" page (#3171).
- **Limits:** the scene installs nothing, and it only shows whether the
  setup takes 2.2 GB. It doesn't play the game.

### Results

Two builds, going by the commit built into each program. Both logs
saved with the builds show every workspace package compiled from one
checkout. Each build ran the scene once, with the runner at main
801ef5376, which sets `RUST_DOS_VOODOO_THREADS` to `0`.

main at dd5c8f0d1: the warning at 35 and 40 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000000005 | 366198464 | `4448f43ee0a89be84f7d5fd909e364dc` | `8b5db2d839d9c6dfee715c0180574284` |
| 15000 | 15000000005 | 372888197 | `40d4c1bef2d544b8c6d6b6259bda2cf2` | `8b5db2d839d9c6dfee715c0180574284` |
| 20000 | 20000000005 | 374746697 | `867ef47856c4643de6871f3f0faa3635` | `8b5db2d839d9c6dfee715c0180574284` |
| 25000 | 25000000005 | 377026459 | `6d83196d7371906d6b5c47ec99275ee7` | `8b5db2d839d9c6dfee715c0180574284` |
| 28000 | 28000000005 | 377331041 | `7f4a6ccecb03627017b37a6775f3d8de` | `8b5db2d839d9c6dfee715c0180574284` |
| 35000 | 35000000005 | 379115865 | `ed0399f2742c1e7b456b27fbbdfa82b5` | `8b5db2d839d9c6dfee715c0180574284` |
| 40000 | 40000000005 | 379127412 | `ed0399f2742c1e7b456b27fbbdfa82b5` | `8b5db2d839d9c6dfee715c0180574284` |

#3302 at c7804e055 (main 801ef5376 with the change): the "Select
Program Folder" page at 35 and 40 s. The stops before are the same as
main's.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 35000 | 35000000005 | 381238287 | `1fe054e82e0dc6c621cb831b38600c24` | `8b5db2d839d9c6dfee715c0180574284` |
| 40000 | 40000000005 | 381249834 | `1fe054e82e0dc6c621cb831b38600c24` | `8b5db2d839d9c6dfee715c0180574284` |

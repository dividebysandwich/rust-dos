# Civilization II: Multiplayer Gold Edition 1.0

## Release and setup

The scenes run the setups on the game's CD, and nothing has to be
installed. The disc's volume name is "Civ2:MGE v1.0". Nothing else was
checked to tell which release it is.

- `--arg empty=DIR` is an empty folder, which is C: in the machine.
  `files.json` only checks that it has no `WINDOWS`, so look at the
  folder before a run.
- `--arg disc=FILE` is an `.iso` of the CD's data track, which is D:. Its
  XXH3-128 is in `files.json`.

The disc has audio tracks too, and a whole image of it (`.cue` and
`.bin`) can't be given to the runner. To make the `.iso`, take the first
200674 sectors of the `.bin`. They are track 1 (MODE1/2352, 2352 bytes
each), and track 2 starts right after them, at 44:35:49 in the `.cue`.
Write bytes 16 to 2063 of each sector, in order, to the new file, which
is then 410980352 bytes long. Its 359 files were the same as in the
`.bin` (compared by their names, sizes and SHA-256).

Both scenes use `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
drawn in software (checked at every stop), `pentium_ii`, 64 MB, and the
empty folder as C: with an overlay. 112500 cycles, from 1998-12-01
12:00:00. `[autoexec]` ends at the prompt of D:. The plans type only the
commands given below, and no setup asks for a key on the way.

## What the scenes reach

IVI_95NT.EXE is the setup of Intel's Indeo video interactive. It runs as
the 16-bit task EXTSTUB, which unpacks ISSET_SE (`SETUP.EXE` in
`C:\WINDOWS\TEMP`) and starts it as a second task. ISSET_SE sends a
message to all windows (`USER.SendMessage(FFFF, ...)`), and EXTSTUB,
which has shown a dialog (`USER.CreateDialog`), ends without answering
it. This is the end of a task that another task waits for.

- **In the log of a build that answers the waiting task:** ISSET_SE's
  `USER.SendMessage(FFFF, ...)`, EXTSTUB's `[W16] Task ... ended with
  exit code 0`, and then ISSET_SE's next `USER.SendMessage(FFFF, ...)`.
  ISSET_SE's own "ended with exit code 0" comes later. A task's lines
  have the same number in hex, and only its start has its name. The
  message numbers (from C000 up) differ between the two scenes.
- **In the log of a build that doesn't:** EXTSTUB ends, and ISSET_SE's
  second message and end never come.

`compare.py` doesn't compare logs, so look for the lines in both runs.
No scene goes past the first page of the Indeo setup or plays the game.
What real Windows 98 does in the same place isn't known (#2480).

## Scene: indeo

    python fixtures/run.py \
        fixtures/civilization-2-multiplayer-gold/indeo.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `D:\WIN_95~1\IVI_95NT.EXE` from the prompt. At 4 s
  the plan types the commands that make `C:\WINDOWS\TEMP`, where the
  program unpacks its files, and start it. There is no other input. The
  other stops are every 5 s from 9 to 44 s.
- **What it shows:** with a build that answers the waiting task, the
  background of the Indeo setup is there at 9 s, and its Welcome page
  from 14 s on. Without it, there is a black text screen from 9 s on.
- **Limits:** with a build of each kind, `compare.py` also reports that
  the input's times differ: its delivery is at 5870000012 ns on bed989ed
  and 5870000003 ns on 3f6e2f3c. The last Enter starts the program, and
  the input counts as delivered when that key comes up again. From the
  instruction counts, bed989ed has probably stopped by then: it runs
  about 283,000 instructions from 4 to 9 s, or 2.5 ms of them at 112500
  cycles. This hasn't been tested.

### Results: before the fix

Build: main at bed989ed, which doesn't have the fix for #2437. Two runs
gave the same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. `cargo -v`'s output for each of the two
builds shows that cargo compiled all 22 workspace packages from a
checkout of that commit, with none `Fresh`, and that it compiled
`src/lib.rs` and `src/main.rs`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000012 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `b5d54e54c827f30b107156410a1c03ae` |
| 9000 | 9000000012 | 287708 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |
| 14000 | 14000000012 | 299255 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |
| 19000 | 19000000012 | 310802 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |
| 24000 | 24000000012 | 322349 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |
| 29000 | 29000000012 | 333894 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |
| 34000 | 34000000012 | 345458 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |
| 39000 | 39000000012 | 357005 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |
| 44000 | 44000000012 | 368552 | `7a5aa44ebbd50e334bf71605f32c990d` | `2c5746374f9d765fd6462683c01d6006` |

### Results: with the fix

Build: 3f6e2f3c, which has the fix for #2437. It includes main at
560b6b75. From bed989ed to there, main changed no file in `src` or
`crates`, and neither `Cargo.toml`, `Cargo.lock` nor `build.rs`. One
run, with the same runner.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000012 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `b5d54e54c827f30b107156410a1c03ae` |
| 9000 | 9000000003 | 351799140 | `f52abc34efbe3c3ddb7c894d6366502e` | `2c5746374f9d765fd6462683c01d6006` |
| 14000 | 14000000003 | 914042477 | `6be486dba41feb28af69f3f1b78ea5c0` | `2c5746374f9d765fd6462683c01d6006` |
| 19000 | 19000000003 | 1476534833 | `6be486dba41feb28af69f3f1b78ea5c0` | `2c5746374f9d765fd6462683c01d6006` |
| 24000 | 24000000003 | 2039027189 | `6be486dba41feb28af69f3f1b78ea5c0` | `2c5746374f9d765fd6462683c01d6006` |
| 29000 | 29000000003 | 2601519545 | `6be486dba41feb28af69f3f1b78ea5c0` | `2c5746374f9d765fd6462683c01d6006` |
| 34000 | 34000000003 | 3164011817 | `6be486dba41feb28af69f3f1b78ea5c0` | `2c5746374f9d765fd6462683c01d6006` |
| 39000 | 39000000003 | 3726504173 | `6be486dba41feb28af69f3f1b78ea5c0` | `2c5746374f9d765fd6462683c01d6006` |
| 44000 | 44000000003 | 4288996529 | `6be486dba41feb28af69f3f1b78ea5c0` | `2c5746374f9d765fd6462683c01d6006` |

## Scene: setup

    python fixtures/run.py \
        fixtures/civilization-2-multiplayer-gold/setup.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `D:\SETUP.EXE`, the game's setup. The plan presses
  Next on the welcome page, accepts the license, and then installs all
  three components (a Custom install) in the default folders. It answers
  Yes to the shortcut and to the DirectX question, which comes after the
  copying, and presses Register Later. At 115 s it presses Finish, with
  both boxes checked, for the readme and the Indeo drivers. At 123 s it
  closes the readme, which Notepad shows. The last stop is at 153 s.
- **What it shows:** the two builds are the same up to the stop at 115 s.
  From 123 s they differ. With a build that answers the waiting task,
  the Indeo setup is already starting at 123 s, and its Welcome page is
  there from 133 s on. Without it, the readme is there at 123 s, and the
  screen is black from 128 s on.
- **Limits:** a run writes about 95 MB in its output folder. The
  clicks are at fixed places and emulated times, so a build or setting
  that changes the setup's speed can send them to another page: look at
  the pictures.

### Results: before the fix

Build: main at bed989ed, as above. Two runs gave the same results, with
the same runner.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000012 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `b5d54e54c827f30b107156410a1c03ae` |
| 16000 | 16000000003 | 1324909244 | `26b1379a922d8cdfc1b33f0cd268fd3b` | `7b23e0675d12dc970d222b1105c5baec` |
| 20000 | 20000000003 | 1774105883 | `f477ea366ffbfed365091c28140d6c4b` | `7b23e0675d12dc970d222b1105c5baec` |
| 24000 | 24000000003 | 2223119290 | `a5d3ce29526feccb47ddd2433731b621` | `7b23e0675d12dc970d222b1105c5baec` |
| 28000 | 28000000003 | 2672124395 | `2b5e705e2ca64f9e2f648f3cfff8cd19` | `7b23e0675d12dc970d222b1105c5baec` |
| 29000 | 29000000003 | 2784621324 | `2c7502e87ec468084630ee95efdc24a3` | `7b23e0675d12dc970d222b1105c5baec` |
| 33000 | 33000000003 | 3233422190 | `b70ee8c42679875f2c4189c10bacfcee` | `7b23e0675d12dc970d222b1105c5baec` |
| 37000 | 37000000003 | 3682425907 | `71219f979f045cf812a24238d131853d` | `7b23e0675d12dc970d222b1105c5baec` |
| 52000 | 52000000003 | 5344398218 | `02e42268564d44316266527982c7130d` | `7b23e0675d12dc970d222b1105c5baec` |
| 97000 | 97000000012 | 6344165101 | `7c807fff2527f75bbc5e06b9ba88e68b` | `7b23e0675d12dc970d222b1105c5baec` |
| 102000 | 102000000012 | 6344618585 | `68244bdb181767ee249f68acae4e1813` | `7b23e0675d12dc970d222b1105c5baec` |
| 110000 | 110000000012 | 6345004548 | `c28ff5e290136ed298fe399f3c00ac96` | `7b23e0675d12dc970d222b1105c5baec` |
| 115000 | 115000000003 | 6900526583 | `7be473372f8feb18c63cf08a40e2218b` | `7b23e0675d12dc970d222b1105c5baec` |
| 123000 | 123000000003 | 7800449846 | `aeb152a5a2462bca63aafee9a9c71b18` | `7b23e0675d12dc970d222b1105c5baec` |
| 128000 | 128000000012 | 8265059771 | `7a5aa44ebbd50e334bf71605f32c990d` | `7b23e0675d12dc970d222b1105c5baec` |
| 133000 | 133000000012 | 8265071318 | `7a5aa44ebbd50e334bf71605f32c990d` | `7b23e0675d12dc970d222b1105c5baec` |
| 138000 | 138000000012 | 8265082865 | `7a5aa44ebbd50e334bf71605f32c990d` | `7b23e0675d12dc970d222b1105c5baec` |
| 143000 | 143000000012 | 8265094412 | `7a5aa44ebbd50e334bf71605f32c990d` | `7b23e0675d12dc970d222b1105c5baec` |
| 148000 | 148000000012 | 8265105957 | `7a5aa44ebbd50e334bf71605f32c990d` | `7b23e0675d12dc970d222b1105c5baec` |
| 153000 | 153000000012 | 8265117504 | `7a5aa44ebbd50e334bf71605f32c990d` | `7b23e0675d12dc970d222b1105c5baec` |

### Results: with the fix

Build: 3f6e2f3c, as above. One run, with the same runner.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000012 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `b5d54e54c827f30b107156410a1c03ae` |
| 16000 | 16000000003 | 1324909244 | `26b1379a922d8cdfc1b33f0cd268fd3b` | `7b23e0675d12dc970d222b1105c5baec` |
| 20000 | 20000000003 | 1774105883 | `f477ea366ffbfed365091c28140d6c4b` | `7b23e0675d12dc970d222b1105c5baec` |
| 24000 | 24000000003 | 2223119290 | `a5d3ce29526feccb47ddd2433731b621` | `7b23e0675d12dc970d222b1105c5baec` |
| 28000 | 28000000003 | 2672124395 | `2b5e705e2ca64f9e2f648f3cfff8cd19` | `7b23e0675d12dc970d222b1105c5baec` |
| 29000 | 29000000003 | 2784621324 | `2c7502e87ec468084630ee95efdc24a3` | `7b23e0675d12dc970d222b1105c5baec` |
| 33000 | 33000000003 | 3233422190 | `b70ee8c42679875f2c4189c10bacfcee` | `7b23e0675d12dc970d222b1105c5baec` |
| 37000 | 37000000003 | 3682425907 | `71219f979f045cf812a24238d131853d` | `7b23e0675d12dc970d222b1105c5baec` |
| 52000 | 52000000003 | 5344398218 | `02e42268564d44316266527982c7130d` | `7b23e0675d12dc970d222b1105c5baec` |
| 97000 | 97000000012 | 6344165101 | `7c807fff2527f75bbc5e06b9ba88e68b` | `7b23e0675d12dc970d222b1105c5baec` |
| 102000 | 102000000012 | 6344618585 | `68244bdb181767ee249f68acae4e1813` | `7b23e0675d12dc970d222b1105c5baec` |
| 110000 | 110000000012 | 6345004548 | `c28ff5e290136ed298fe399f3c00ac96` | `7b23e0675d12dc970d222b1105c5baec` |
| 115000 | 115000000003 | 6900526583 | `7be473372f8feb18c63cf08a40e2218b` | `7b23e0675d12dc970d222b1105c5baec` |
| 123000 | 123000000003 | 7799468254 | `fc1973492eced6290271da8c23f993ce` | `7b23e0675d12dc970d222b1105c5baec` |
| 128000 | 128000000003 | 8361221898 | `179cf27fd76a3118c1bbacef9548fb5e` | `7b23e0675d12dc970d222b1105c5baec` |
| 133000 | 133000000003 | 8922139420 | `ade795eed74d4b8323e285a141b26a30` | `7b23e0675d12dc970d222b1105c5baec` |
| 138000 | 138000000003 | 9484631776 | `ade795eed74d4b8323e285a141b26a30` | `7b23e0675d12dc970d222b1105c5baec` |
| 143000 | 143000000003 | 10047124132 | `ade795eed74d4b8323e285a141b26a30` | `7b23e0675d12dc970d222b1105c5baec` |
| 148000 | 148000000003 | 10609616488 | `ade795eed74d4b8323e285a141b26a30` | `7b23e0675d12dc970d222b1105c5baec` |
| 153000 | 153000000003 | 11172108844 | `ade795eed74d4b8323e285a141b26a30` | `7b23e0675d12dc970d222b1105c5baec` |

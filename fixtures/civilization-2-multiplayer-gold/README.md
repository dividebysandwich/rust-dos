# Civilization II: Multiplayer Gold Edition 1.0

## Release and setup

The scenes run the setups on the game's CD, and nothing has to be
installed. `intro` then starts the game that its setup installed. The
disc's volume name is "Civ2:MGE v1.0". Nothing else was checked to tell
which release it is.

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

All three scenes use `voodoo3.conf`: the built-in Windows 98 SE, a
Voodoo3 drawn in software (checked at every stop), `pentium_ii`, 64 MB,
and the empty folder as C: with an overlay. 112500 cycles, from
1998-12-01 12:00:00. `[autoexec]` ends at the prompt of D:. The plans
type only the commands given below, and nothing asks for a key on the
way.

## What the scenes reach

`intro` is for the sound of the game's intro film, and its own part says
what it reaches. The rest of this part is about `indeo` and `setup`.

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
Neither scene goes past the first page of the Indeo setup or starts the
game. What real Windows 98 does in the same place isn't known (#2480).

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

## Scene: intro

    python fixtures/run.py \
        fixtures/civilization-2-multiplayer-gold/intro.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the game's setup, with the same input as `setup` up
  to the stop at 110 s. **The plan accepts the game's license
  agreement:** at 20 s, it presses Yes on the "Software License
  Agreement" page. Whoever runs the plan accepts it. At 115 and 117 s
  the plan clears both boxes, for the readme and the Indeo drivers, and
  at 119 s it presses Finish. At 129 s it presses Cancel on the disc's
  launcher. At 131 s it types `C:`, `CD \PROGRA~1\MICROP~1\CIVILI~1` and
  `CIV2`. At 136 s it presses OK on the question about the heralds, with
  "Turn OFF heralds" selected. There are then stops every 2 s to 168 s,
  with no input.
- **What it shows:** the game's intro film from 138 s on. The two builds'
  pictures are the same at all 35 stops, and only the peaks differ.
- **What it reaches:** the game reads the film's sound with
  `AVIStreamRead`. The trace has no file names. From its header, the
  sound of `OPENING.AVI` is 16-bit mono PCM at 22050 Hz, with blocks of
  2 bytes, a `dwSampleSize` of 0 and chunks of 2940 bytes (1470
  samples). Both builds first ask for a size, and then for 32768 samples
  from 0. That read succeeds on both. In these runs, the sound stream is
  `0082FC68`:
  - **bed989ed:** the next read starts at 1470 (5BEh), and gives
    80044073h (`AVIERR_NODATA`). So do all 56 of the sound reads from
    there on that the log writes out.
  - **6ee0a342, which has #2454:** the next read starts at 32768
    (8000h). All 34 sound reads that the log writes out succeed.

  The trace is `collapsed`, so it doesn't write out every read. It has
  no counts of the samples that a read returned, and no sound data. With
  its "more in" lines, the call site `0057552D` makes 8955711 reads on
  bed989ed and 10944 on 6ee0a342.
- **Audio peaks:** each covers the time since the stop before, and the
  first one since the startup pause. They show whether there was sound,
  but not whether the film's sound is right or what played it. That it's
  the film's is worked out from the log. After the film is opened, the
  log's only calls that play sound are `waveOutWrite`, and all those
  written out use one device (`5A01`). The "more in" lines name no
  device. The log has no DirectSound calls, and its three MCI calls come
  before the film is opened.
- **Expected:** `compare.py` exits with 22 for these two builds, because
  the peaks differ at the 16 stops from 138 s on. This comes from #2454:
  from bed989ed to 6ee0a342, `src`, `crates`, `Cargo.toml`, `Cargo.lock`
  and `build.rs` change only in its two files, `avi.rs` and
  `avifil32.rs`. bed989ed's peak is 256 at 138 s, and 0 at every stop
  from 140 to 168 s. The 0s fit the failed sound reads in its log, but
  the log doesn't show what was played, so it doesn't prove that they're
  the cause.
- **Not explained:** where the 256 at 138 s on bed989ed comes from. The
  log has no sound data, so it doesn't show it. Nor does it explain why
  the two builds run the same number of instructions up to each stop,
  when their numbers of reads differ.
- **Limits:** a run writes about 95 MB in its output folder. As in
  `setup`, the clicks and the typed commands come at fixed emulated
  times, so look at the pictures. The film is cut off at 168 s.

### Results

Builds: main at bed989ed, and 6ee0a342, which has #2454. Neither has
main at ea6f6be4, which the branch got later. One run of each, with the
runner at 3ec5bd49. Apart from the peaks, everything that `compare.py`
compares is the same on both, so this is bed989ed's table with a second
column for 6ee0a342's peaks.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak (bed989ed) | Audio peak (6ee0a342) |
|---|---|---|---|---|---|---|
| 4000 | 4000000012 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `b5d54e54c827f30b107156410a1c03ae` | 0 | 0 |
| 16000 | 16000000003 | 1324909244 | `26b1379a922d8cdfc1b33f0cd268fd3b` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 20000 | 20000000003 | 1774105883 | `f477ea366ffbfed365091c28140d6c4b` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 24000 | 24000000003 | 2223119290 | `a5d3ce29526feccb47ddd2433731b621` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 28000 | 28000000003 | 2672124395 | `2b5e705e2ca64f9e2f648f3cfff8cd19` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 29000 | 29000000003 | 2784621324 | `2c7502e87ec468084630ee95efdc24a3` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 33000 | 33000000003 | 3233422190 | `b70ee8c42679875f2c4189c10bacfcee` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 37000 | 37000000003 | 3682425907 | `71219f979f045cf812a24238d131853d` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 52000 | 52000000003 | 5344398218 | `02e42268564d44316266527982c7130d` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 97000 | 97000000012 | 6344165101 | `7c807fff2527f75bbc5e06b9ba88e68b` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 102000 | 102000000012 | 6344618585 | `68244bdb181767ee249f68acae4e1813` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 110000 | 110000000012 | 6345004548 | `c28ff5e290136ed298fe399f3c00ac96` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 115000 | 115000000003 | 6900526583 | `7be473372f8feb18c63cf08a40e2218b` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 117000 | 117000000003 | 7125523389 | `d6b1bf089aed5075b3c92bc3fbbbf441` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 119000 | 119000000003 | 7350520279 | `16e53009d5f985015957820a4248f9e1` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 129000 | 129000000012 | 7365226706 | `430a5418f55cbba4450e17ba90931b83` | `7b23e0675d12dc970d222b1105c5baec` | 0 | 0 |
| 131000 | 131000000012 | 7365281949 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `801728802581b2d0fc3465832d946392` | 0 | 0 |
| 134000 | 134000000003 | 7549640997 | `e8fdda472cc0caf899cf65580bef28e0` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 0 |
| 136000 | 136000000003 | 7774170274 | `72ccea1869d520006a6e582dfe9a5f4a` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 0 |
| 138000 | 138000000003 | 7981398256 | `2038ef6d75795b71105b7019da4b7343` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 256 | 1792 |
| 140000 | 140000000003 | 8187690568 | `1342fba9636b4922f05f7ab1872aa816` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 7166 |
| 142000 | 142000000003 | 8393982964 | `85ebce0af47b89b1b48b493bfc6685c6` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 10752 |
| 144000 | 144000000003 | 8600275360 | `350e91fdabac5a93c733df59ec1db9ba` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 8704 |
| 146000 | 146000000003 | 8806567672 | `615b8340e8406de410ac792956df8db0` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 9982 |
| 148000 | 148000000003 | 9012860068 | `a960b2bfe5d41edac2660f21c543ae8a` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 6910 |
| 150000 | 150000000003 | 9219152380 | `3f71235f2f23245abffddf87e204ca21` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 1536 |
| 152000 | 152000000003 | 9425444776 | `a8352a3c8213c27e1a27b5c761fc0b52` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 1280 |
| 154000 | 154000000003 | 9631737088 | `c84a56b754ff770830793bddb270d32c` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 4599 |
| 156000 | 156000000003 | 9838029484 | `283d331f2b5882a37da6cd3dc35eac13` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 5624 |
| 158000 | 158000000003 | 10044321880 | `a0fc909998def5aa416c074f640c54ba` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 6900 |
| 160000 | 160000000003 | 10250614192 | `58ffc9ccaab5f324ec53fccb7771f935` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 5878 |
| 162000 | 162000000003 | 10456906588 | `fea22c1388be0a577b280a3d4da6658f` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 5888 |
| 164000 | 164000000003 | 10663198900 | `7b49d3f6a10d8e8b6570d65a8f0d44ca` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 6385 |
| 166000 | 166000000003 | 10869491296 | `a8225408f13f8ce8237f4986d3bc66e9` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 5868 |
| 168000 | 168000000003 | 11075783692 | `17e18086b9ede1dd0df0fa8b3305aca1` | `3767d111cea0a3b3c83fdb7dfc8c0c83` | 0 | 5630 |

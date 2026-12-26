# Memphis Math: Treasure of the Tombs

## Release and setup

The game's CD (1994), a Windows 3.1 program. Its version is unknown.

The installer's scenes take two arguments:

- `--arg disc=FILE` is an `.iso` of the CD. Its XXH3-128 is in
  `files.json`. It is D: in the machine.
- `--arg empty=DIR` is an empty folder. It is C: in the machine, with an
  overlay. `files.json` checks that it has no `WINDOWS` and no
  `MEMPHIS`. It doesn't check that nothing else is there, so look at the
  folder before a run.

The game's scenes take the same disc, and in place of the empty folder:

- `--arg game=DIR`, a C: drive after the CD's installer and an earlier
  run of the game, with `MEMPHIS`, `WINDOWS\WIN.INI` and
  `WINDOWS\MEMPHIS.INI`. It is C: in the machine, with an overlay. That
  run added what the installer leaves out: the `[AAPLAY Animation]`
  section of `WIN.INI` (`DualScreen=0`, `FullScreen=AAVGA.DLL`,
  `FullInstalled=1`), which `AAPLAY.DLL` writes, and the Btrieve files
  `BTRIEVE.TRN`, `SESSION.BTR`, `SFDPSTAT.BTR`, `SFDPSTAT.PRE`,
  `STUDENT.BTR` and `STUDENT.PRE` in `MEMPHIS\DATA`. A drive straight
  from the installer has neither, and the run is refused.
  `login-objective.files.json` and `opening-story.files.json` have the
  XXH3-128 of `MEMPHIS.EXE`, `MPHSLOGN.EXE`, `MMAP.EXE`, `WBTRCALL.DLL`
  and `AAPLAY.DLL`, of the two INI files, of those Btrieve files and of
  the disc.

## Scene: install-dialog

    python fixtures/run.py fixtures/memphis-math/install-dialog.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg disc=FILE --arg empty=DIR

- **What it runs:** `D:\INSTALL.EXE`, the CD's 16-bit installer, up to
  its "Memphis Math Install" dialog. The plan types `INSTALL` and Enter
  at 4 s, and presses nothing in the dialog. The dialog is there at
  10 s. The last stop is at 25 s.
- **Setup:** `svga.conf`, the built-in Windows 98 SE on `svga` (checked
  at every stop) with `windows_color_depth=8`, a Pentium II and the default
  memory (64 MB). 20000 cycles, from 1995-04-11 12:34:56.
- **What it reaches:** USER32's SetDlgItemTextA, called through the
  16-bit SetDlgItemText. With the default `windows_call_log`, the emulator's
  log has three `[W32]` lines for `USER32.SetDlgItemTextA`, then a line
  with `USER32.SetDlgItemTextA x7 more`: 10 calls. `[W16]` lines show
  `USER.SetDlgItemText` six times, and a line with `x4 more` makes that
  10 too. `compare.py` doesn't compare logs, so look for these lines in
  both runs.
- **Limits:** the three calls that have their own lines return 0, and
  the log doesn't show why. It doesn't show what the other seven return.
  It doesn't show a message to another thread's control, or a reply that
  was waiting, so the scene doesn't show what becomes of one. The log
  has no line for GetWindowTextLengthA, GetDlgItemTextA,
  SendDlgItemMessageA, IsDlgButtonChecked or SetScrollPos, or for their
  16-bit versions. Nothing is installed.

### Results

Build: main at bed989ed. Two runs gave the same results, with the runner
at 51554a18, which sets `RUST_DOS_VOODOO_THREADS` to `0`. One run of
3f6e2f3c gave them too. All three logs have the lines above, with the
same counts. `cargo -v`'s output for each build shows that cargo compiled
all 22 workspace packages from a checkout of that commit, with none
`Fresh`, and that it compiled `src/lib.rs` and `src/main.rs`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000050 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `b5d54e54c827f30b107156410a1c03ae` |
| 10000 | 10000000000 | 111751620 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |
| 15000 | 15000000000 | 211750255 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |
| 20000 | 20000000000 | 311748890 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |
| 25000 | 25000000000 | 411747525 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |

## Scene: install-vfw

    python fixtures/run.py fixtures/memphis-math/install-vfw.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg disc=FILE --arg empty=DIR

- **What it runs:** `D:\INSTALL.EXE` as in install-dialog, then Install
  at 12 s (Minimum install, into `C:\MEMPHIS`), OK on "successfully
  installed" at 16 s, and Yes to the Video for Windows question at 21 s.
  In the Video for Windows 1.1 setup, Continue at 46 s and Don't Restart
  Now at 91 s. Then OK at 101 s and No at 111 s on the installer's last
  two messages. The last stop is at 130 s.
- **Setup:** as in install-dialog.
- **What it reaches:** the whole install. The installer copies the game
  by 15 s, starts the Video for Windows setup, which shows its Welcome
  dialog at 25 s and "Setup Successful" at 55 s. The installer then says
  to consult the documentation about installing Video for Windows before
  starting the game, asks whether to restart Windows, and ends at the
  DOS prompt (`D:\>`) by 115 s. The named answer `program` is
  `INSTALL.EXE` from 12 s to 111 s, and from 115 s it is empty and
  `shell_idle` is true.
- **Limits:** the input is at fixed times, with no waits. Whether the
  installer shows its note about the documentation on real Windows 98 SE
  after a successful Video for Windows setup isn't known (#3324).

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000050 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `ef5aa65994aa061b51239ff797c6ac57` | 0 |
| 12000 | 12000000000 | 151750940 | `cda9d776c74f92b664b4891253357476` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 15000 | 15000000000 | 211604678 | `1e19d90d511ee315aa61714d37af2d40` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 16000 | 16000000000 | 231604408 | none | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 20000 | 20000000050 | 234159334 | `4d51ad6081d5d1c60e94af7472125292` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 21000 | 21000000050 | 234161640 | none | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 25000 | 25000000000 | 309821624 | `22d011cb1330d10cebcae47103e5dfdd` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 30000 | 30000000000 | 409820259 | `22d011cb1330d10cebcae47103e5dfdd` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 35000 | 35000000000 | 509818894 | `22d011cb1330d10cebcae47103e5dfdd` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 40000 | 40000000000 | 609817529 | `22d011cb1330d10cebcae47103e5dfdd` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 45000 | 45000000000 | 709816164 | `22d011cb1330d10cebcae47103e5dfdd` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 46000 | 46000000000 | 729815894 | none | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 50000 | 50000000000 | 809745352 | `836f4e887b8993e40f3795b2a3b6069b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 55000 | 55000000000 | 909681414 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 60000 | 60000000000 | 1009680049 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 65000 | 65000000000 | 1109678684 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 70000 | 70000000000 | 1209677319 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 75000 | 75000000000 | 1309675954 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 80000 | 80000000000 | 1409674589 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 85000 | 85000000000 | 1509673224 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 90000 | 90000000000 | 1609671859 | `1a12d50ebec137f0098025449b794f9b` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 91000 | 91000000000 | 1629671589 | none | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 95000 | 95000000050 | 1632155907 | `3316461f2fd4693c3992661109c37c2f` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 100000 | 100000000050 | 1632167454 | `3316461f2fd4693c3992661109c37c2f` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 101000 | 101000000050 | 1632169760 | none | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 105000 | 105000000050 | 1632210204 | `47b2fea9ef2b2b88c3e685ed2abf49e2` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 110000 | 110000000050 | 1632221751 | `47b2fea9ef2b2b88c3e685ed2abf49e2` | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 111000 | 111000000050 | 1632224057 | none | `abd5f64acfe1fee486ef9f28c9fc5463` | 0 |
| 115000 | 115000000050 | 1632251690 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `ef5aa65994aa061b51239ff797c6ac57` | 0 |
| 120000 | 120000000050 | 1632257873 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `ef5aa65994aa061b51239ff797c6ac57` | 0 |
| 130000 | 130000000050 | 1632270238 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `ef5aa65994aa061b51239ff797c6ac57` | 0 |

## Scene: login-objective

    python fixtures/run.py fixtures/memphis-math/login-objective.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the DOS prompt at power-on, where the plan types
  `c:`, `cd \memphis` and `memphis` at 5 s. Go to game at 60 s, the
  made-up name `Tester` at 90 s and OK at 92 s, Yes to add the player at
  107 s, OK in Objective Selection at 127 s. The map is on screen from
  137 s, and the last stop is at 167 s. A click moves the pointer, then
  clicks there.
- **Setup:** `game.conf`, the built-in Windows 98 SE on the default `svga`
  (checked at every stop) with `windows_color_depth=8`, a Pentium II and the
  default memory. 100000 cycles, from 1995-04-11 12:34:56.
- **What it reaches:** the game's log-in dialogs and the question that
  adds a player to its Btrieve database (`WBTRCALL.DLL`), the Objective
  Selection dialog with its read-only edits and its sample (#1882,
  #1958), and the map of Egypt. The named answer `program` is
  `MEMPHIS.EXE` at every stop from 60 s.
- **Limits:** the input is at fixed times, with no waits. The sample's
  numbers are a random draw, so they can differ between builds.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000010 | 6190 | `49c5cdd1ba5bc61ccb40c9bc6dbc2a0c` | `ef5aa65994aa061b51239ff797c6ac57` | 0 |
| 60000 | 60000000010 | 19589490 | `ca317bdbb358a444df76261533f501e6` | `c1e3db517c7f8a2ff39802736fa71cc1` | 32768 |
| 90000 | 90000000010 | 20979900 | `ad1607b8d4261f9d1f06325d9829c70c` | `c1e3db517c7f8a2ff39802736fa71cc1` | 8730 |
| 92000 | 92000000010 | 21016783 | none | `c1e3db517c7f8a2ff39802736fa71cc1` | 6501 |
| 107000 | 107000000010 | 21144701 | `bdbd2933f7429ffd156dc423b9aec7c1` | `c1e3db517c7f8a2ff39802736fa71cc1` | 7767 |
| 127000 | 127000000010 | 30203695 | `c4ba326f842c79b5e94689462464c562` | `c1e3db517c7f8a2ff39802736fa71cc1` | 8732 |
| 137000 | 137000000010 | 42153947 | `854a67c795fb000849a4a27087537ff0` | `c1e3db517c7f8a2ff39802736fa71cc1` | 8965 |
| 147000 | 147000000010 | 42213019 | `854a67c795fb000849a4a27087537ff0` | `c1e3db517c7f8a2ff39802736fa71cc1` | 5593 |
| 167000 | 167000000010 | 42331087 | `854a67c795fb000849a4a27087537ff0` | `c1e3db517c7f8a2ff39802736fa71cc1` | 5574 |

## Scene: opening-story

    python fixtures/run.py fixtures/memphis-math/opening-story.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the same start at 5 s, a stop every 500 ms to 10 s
  through the opening animation, Go to story at 12 s, and the story's
  first page to 30 s.
- **Setup:** as in login-objective.
- **What it reaches:** the opening animation, which `AAPLAY.DLL` plays
  from `OPENING.FLC` (#1790), the title with its two buttons, and the
  story's first page.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000010 | 6190 | `49c5cdd1ba5bc61ccb40c9bc6dbc2a0c` | `ef5aa65994aa061b51239ff797c6ac57` | 0 |
| 5500 | 5500000000 | 2988169 | `75c2e8ca487ba565655c9354614787dc` | `3dfc939c3d10befe73053448fea0afb0` | 0 |
| 6000 | 6000000010 | 18166460 | `5e9baad9f40b48f71838199ac8af7cd2` | `c1e3db517c7f8a2ff39802736fa71cc1` | 23040 |
| 6500 | 6500000010 | 18566718 | `f5d0af4758d786395bb72c791b5ea744` | `c1e3db517c7f8a2ff39802736fa71cc1` | 18432 |
| 7000 | 7000000010 | 19092893 | `e102228c801e8e7be257eb82c97350be` | `c1e3db517c7f8a2ff39802736fa71cc1` | 13056 |
| 7500 | 7500000010 | 19284905 | `d3c877e4388bdaa9b23f199cb0a8d860` | `c1e3db517c7f8a2ff39802736fa71cc1` | 11008 |
| 8000 | 8000000010 | 19331160 | `310257ab2d2ad8f55335a453574135da` | `c1e3db517c7f8a2ff39802736fa71cc1` | 9984 |
| 8500 | 8500000010 | 19353447 | `310257ab2d2ad8f55335a453574135da` | `c1e3db517c7f8a2ff39802736fa71cc1` | 21248 |
| 9000 | 9000000010 | 19364288 | `ca317bdbb358a444df76261533f501e6` | `c1e3db517c7f8a2ff39802736fa71cc1` | 16128 |
| 9500 | 9500000010 | 19366811 | `ca317bdbb358a444df76261533f501e6` | `c1e3db517c7f8a2ff39802736fa71cc1` | 16384 |
| 10000 | 10000000010 | 19368717 | `ca317bdbb358a444df76261533f501e6` | `c1e3db517c7f8a2ff39802736fa71cc1` | 20736 |
| 12000 | 12000000010 | 19377541 | `ca317bdbb358a444df76261533f501e6` | `c1e3db517c7f8a2ff39802736fa71cc1` | 25344 |
| 13000 | 13000000010 | 24917802 | `7bcb116523214de4fa6e3f23421b0b0f` | `c1e3db517c7f8a2ff39802736fa71cc1` | 13824 |
| 15000 | 15000000010 | 24926643 | `7bcb116523214de4fa6e3f23421b0b0f` | `c1e3db517c7f8a2ff39802736fa71cc1` | 7168 |
| 20000 | 20000000010 | 24948720 | `7bcb116523214de4fa6e3f23421b0b0f` | `c1e3db517c7f8a2ff39802736fa71cc1` | 10240 |
| 30000 | 30000000010 | 24992872 | `7bcb116523214de4fa6e3f23421b0b0f` | `c1e3db517c7f8a2ff39802736fa71cc1` | 30720 |

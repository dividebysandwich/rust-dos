# Enemy Nations

## Release and setup

The scene starts the game as its setup installed it on the built-in
Windows 98 SE, in `Windward Studios\Enemy Nations` (the setup's log is
`INSTALL.LOG` there), with the registry values the setup wrote in
`REGISTRY.REG`.

- `--arg installed=DIR` is the folder that is C: in the machine: the
  installed game, `WINDOWS` and `REGISTRY.REG`. It is mounted with an
  overlay, so a run changes nothing in it.
- `--arg disc=FILE` is the CD's CUE sheet, in a CD-ROM drive at D:.

`files.json` checks the program the scene starts, its Miles Sound System
library, the registry and the disc.

The scene uses `toadforce.conf`: the built-in Windows 98 SE, the
ToadForce drawn in software (checked at every stop), `pentium_ii`,
64 MB. 200000 cycles, from 1999-06-01 12:00:00.

## Scene: start

    python fixtures/run.py fixtures/enemy-nations/start.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=CUE

- **What it runs:** `ENATIONS.EXE`, from `[autoexec]`. There is no
  input.
- **What it shows:** the publisher's logo at 10 s, and the opening film:
  the Earth with a ship at 30 s, ships in space at 60 s.
- **What it reaches:** at start the game sizes its wave formats with
  `acmFormatTagDetailsA(NULL, details, ACM_FORMATTAGDETAILSF_LARGESTSIZE)`
  and looks for MS ADPCM of its sounds' rates with `acmFormatEnumA(NULL,
  details, callback, &found, 000F0000h)` (WFORMATTAG, NCHANNELS,
  NSAMPLESPERSEC and WBITSPERSAMPLE), and opens an `acmStreamOpen`
  stream from the MS ADPCM formats it finds (#2772): the log has 4
  `acmFormatEnumA` and 2 `acmStreamOpen` lines.
- **Audio peaks:** each covers the time since the stop before. They show
  sound at every stop but 25 s.

### Results

Builds: main at 71cf60b05, and f851e187d and 9a0139733 of #3985
(acmFormatEnum's CONVERT and SUGGEST, which keep the listing this call
takes on its own code path). One run of each. `compare.py` finds each
branch run identical to main's at all 12 stops: the machine's results,
pictures, named answers and audio peaks.

| Stop (ms) | Emulated time (ns) | Instructions | Audio peak |
|---|---|---|---|
| 5000 | 5011664025 | 538209616 | 16325 |
| 10000 | 10011664010 | 1113308273 | 28207 |
| 15000 | 15011664025 | 1686406169 | 7022 |
| 20000 | 20000000000 | 2291005326 | 167 |
| 25000 | 25000000000 | 2906142082 | 0 |
| 30000 | 30000000000 | 3494138135 | 20640 |
| 35000 | 35000000005 | 4072857142 | 26083 |
| 40000 | 40000000000 | 4649277125 | 26710 |
| 45000 | 45000000005 | 5227798060 | 22916 |
| 50000 | 50000000000 | 5804619458 | 23699 |
| 55000 | 55000000005 | 6383338079 | 19576 |
| 60000 | 60000000000 | 6959758211 | 29005 |

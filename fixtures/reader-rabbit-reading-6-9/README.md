# Reader Rabbit's Reading: Ages 6-9

## Release and setup

The scene runs the setup of the CD (The Learning Company, 1999; the
game's menu says version 2.0), with the game installed. It takes two
arguments:

- `--arg disc=FILE` is an `.iso` of the CD. Its XXH3-128 is in
  `files.json`. It is D: in the machine, a CD-ROM drive.
- `--arg game=DIR` is the C: drive after that setup ran with its default
  choices, with an overlay. `files.json` has the XXH3-128 of
  `irj2w32.exe`.

## Scene: register-later

    python fixtures/run.py \
        fixtures/reader-rabbit-reading-6-9/register-later.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `D:\SETUP.EXE`, which opens the registration
  program's dialog and waits for that program to end. The plan clicks
  "Register Later" at 20 s, and the setup shows the game's menu.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE on
  `svga_voodoo3` (checked at every stop), a Pentium II, 128 MB and a
  Sound Blaster 16. 150000 cycles, from 1997-11-01 12:00:00.
- **What it reaches:** the setup's wait loop, which asks
  `GetExitCodeProcess` and `PeekMessageA` in turn while the dialog is
  open. The named answers are `/api/stats`'s `instructions`,
  `idle_skip.skipped` and `idle_skip.proofs`, and `/api/status`'s
  `shell_idle`.
- **Limits:** audio goes to the null output, so only the audio peak at
  each stop is compared.

### Results

Builds: main at b38f7938d, and the branch of pull request #5609 at
7886cceac. `compare.py` finds the machine's results the same at all 8
stops: emulated times, instruction counts, pictures and audio peaks.
The named answers differ from the first stop on: main runs every pass of
the setup's wait, and the branch skips them.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Main ran | Branch ran |
|---|---|---|---|---|---|
| 15000 | 15000000003 | 2217933292 | `430146bf5491a084d1cfe129485a9194` | 2218012350 | 3637528 |
| 20000 | 20000000003 | 2967923100 | `430146bf5491a084d1cfe129485a9194` | 2968002158 | 3998742 |
| 20300 | 20300000010 | 2984858339 | `fbd4f27afd19c93a4bf9c7da462c5ada` | 2984950911 | 4458847 |
| 20600 | 20600000010 | 2984859041 | `fbd4f27afd19c93a4bf9c7da462c5ada` | 2984951613 | 4459549 |
| 21000 | 21000000010 | 2984859960 | `fbd4f27afd19c93a4bf9c7da462c5ada` | 2984952532 | 4460468 |
| 22000 | 22000000010 | 2984862266 | `fbd4f27afd19c93a4bf9c7da462c5ada` | 2984954838 | 4462774 |
| 25000 | 25000000010 | 2984869201 | `fbd4f27afd19c93a4bf9c7da462c5ada` | 2984961773 | 4469709 |
| 35000 | 35000000010 | 2984892293 | `fbd4f27afd19c93a4bf9c7da462c5ada` | 2984984865 | 4492801 |

"Instructions" is the guest's instruction count at the stop, skipped
passes included. "Main ran" and "Branch ran" are `instructions` from
`/api/stats`. The pictures' hashes are the XXH3-128 of the saved PNGs.

# Sting: All This Time – Interactive CD-ROM

## Release and setup

The original 1995 two-disc Windows release, version 1.0.0 build 31.
Install from the East disc with its `SETUP.EXE` to the default folder.
Dismiss the Cinepak and MS-ADPCM notices in built-in Windows. The
installation runs without an update or a serial number.

- `--arg game=DIR` is the C: folder from that installation, including
  `REGISTRY.REG` and the installed files listed in `files.json`. The
  runner overlays it so the source installation does not change.
- `--arg east=FILE` is the original East disc image, mounted read-only
  as drive D:. The scene does not request the West disc.

## Scene: tarot

    python fixtures/run.py fixtures/sting-all-this-time/tarot.plan.json --setup s3-high-color --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg east=FILE

The original disc's launcher starts the title. The plan dismisses the
title at 31 seconds, lets the map finish dealing its cards, and presses
the center card at 50 seconds. The selected card is shown at 55 seconds.

The setup uses built-in Windows 98 SE, a Pentium II at 30000 cycles,
64 MiB of RAM, and an S3 at 640×480 in 16-bit High Color. The clock
starts at 1999-06-01 12:00:00. The scene reaches the AVI device's
end-position signal registration and the card's compositing path.

Results with main at `cba122624e67f919678b2b057dd68c543934a27e`:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 5000 | 33099 | `85db99395d5fcde0c05fd49ba42fea92` | 0 |
| 31000 | 14719967 | `f68ca693efc1f5c080c4eeb94bc3977f` | 5027 |
| 50000 | 418355714 | `c49fb920404819b296aaad09d3347177` | 32768 |
| 55000 | 436941601 | `aa814165bb4220f36ad305317bb53399` | 3328 |

On that build, an opaque black rectangle covers the center of the
selected card. The surrounding artwork is visible and input continues
to work.

On branch `f3844faafd0b45d51f35222fff07a1a6d64311d8`, the selected
card at the same emulated time is complete. Its frame hash is
`5e38baa1ddada6c63f925812b524e4f1`. All 61,659 changed pixels are
inside the previously obscured rectangle.

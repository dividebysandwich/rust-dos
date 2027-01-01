# What pressed SafeDisc discs hold in the first pregap

`cd-pregap-rips.py` counts the sectors of the first track's pregap in a
redumper rip's `.scram` file, which keeps what the drive returned. It ran
on rips of five pressed SafeDisc CD-ROMs, made with redumper b775 on an LG
BU40N (revision 1.00, with the OmniDrive 1.0.4 firmware), the drive model
of `cd-drive-pregap.md`. The version is the one that the game's program
names, on the disc or in the archive of its installer.

| Disc | SafeDisc | First sector | LBA -100 to -1: good | Failing EDC | Not found | With data |
|---|---|---|---|---|---|---|
| Sanity: Aiken's Artifact (2000) | 1.50.020 | -134 | 100 | 0 | 0 | 0 |
| Nox (2000), disc 1 | 1.40.004 | -134 | 100 | 0 | 0 | 0 |
| IGI 2: Covert Strike (2003), disc 1 | 2.80.010 | -134 | 100 | 0 | 0 | 24 |
| Devastation (2003) | 2.90.040 | -135 | 100 | 0 | 0 | 18 |
| The Sims: Complete Collection (2005), disc 1 | 4.50.000 | -135 | 100 | 0 | 0 | 10 |

- The drive read all 100 sectors of each disc, so the empty ones are
  empty on the disc, and not sectors it failed to read.
- No sector of these discs fails to read there. With `cd_pregap=auto`,
  rust-dos fails those sectors for SafeDisc 2.80 and later where the image
  doesn't keep them: that stands for data that the image lost, and no disc
  looked at behaves so.
- With redumper's commands and that firmware, the drive also returned the
  sectors before LBA -100 from -135 or -134 on, all without data, which
  the drive in `cd-drive-pregap.md` refused.

What the script printed, in the table's order:

```text
first -134, LBA -100 to -1: good 100, failing EDC 0, not found 0, with data 0
first -134, LBA -100 to -1: good 100, failing EDC 0, not found 0, with data 0
first -134, LBA -100 to -1: good 100, failing EDC 0, not found 0, with data 24
first -135, LBA -100 to -1: good 100, failing EDC 0, not found 0, with data 18
first -135, LBA -100 to -1: good 100, failing EDC 0, not found 0, with data 10
```

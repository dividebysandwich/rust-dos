# The names Windows 98 shows for a UDF bridge disc without Joliet

This probe was for #3681. The disc of Reader Rabbit Reading Ages 6-9
(version 3.0, "Personalized"), as its image has it, has no Joliet tree.
It has the primary ISO 9660 tree, whose names are 8.3 with `&` changed
to `_` (`INSTALL\DATA\B_WU.BMP`), and a UDF 1.02 tree over the same
files (BEA01 and NSR02 after the ISO 9660 descriptors, "*OSTA UDF
Compliant" revision 0102h), whose names are the long ones
(`B&WU.BMP`). Its setup opens `data\b&wu.bmp`.

`DIRCD.BAT` runs as `C:\PRB\DIRCD.BAT` with the disc in D:. It lists
`D:\INSTALL\DATA\B*` and tries both names of one file with `if exist`,
into `C:\PRB\DIRCD.TXT`.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the batch file on the `run=` line of
`WIN.INI` and the disc's image in an ATAPI CD-ROM drive on the second
IDE channel. Its log is `results-win98se-86box.txt`, with CRLF turned
into LF.

```
rust-dos-lock shared --name guest-probe-udf -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put DIRCD.BAT='C:\PRB\DIRCD.BAT' \
    --run 'C:\PRB\DIRCD.BAT' --log 'C:\PRB\DIRCD.TXT' --done done \
    --set 'Floppy and CD-ROM drives.cdrom_01_ide_channel=1:0' \
    --set 'Floppy and CD-ROM drives.cdrom_01_parameters=8, atapi' \
    --set 'Floppy and CD-ROM drives.cdrom_01_image_path=DISC.ISO' \
    --out results-win98se-86box.txt
```

## What it shows

- The listing has the UDF names: `B&WD.BMP`, `B&WR.BMP` and `B&WU.BMP`,
  with the short names `B&WD BMP` and so on. CDFS reads the UDF tree of
  a disc that has no Joliet tree.
- `D:\INSTALL\DATA\B&WU.BMP` opens, and the ISO 9660 name `B_WU.BMP`
  doesn't.

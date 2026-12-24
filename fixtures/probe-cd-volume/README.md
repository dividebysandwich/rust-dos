# What Windows 98 SE says of a CD's volume

`VOLWIN.EXE` (`volwin.c`) asks GetVolumeInformationA about C:\ and D:\,
and GetFileInformationByHandle about each file in the root of D:. Then it
runs `VOLDOS.EXE` (`voldos.c`) in a DOS box, which asks INT 21h AX=71A0h,
AX=440Dh with CX=0866h, and AX=6900h about both drives. Both write to
`C:\VOL.TXT`.

The discs:

- `iso`: `c.iso` of [probe-cd-change](../probe-cd-change/README.md), with
  ISO 9660 names alone. That probe's logs have the serial numbers of its
  `a.iso` and `b.iso` too.
- `joliet`: `make_joliet.py FOLDER` writes it. The primary and the Joliet
  descriptor have different labels, so their sums differ.
- `udf`: the disc of Reader Rabbit Reading Ages 6-9 (3.0,
  "Personalized"), which has a UDF tree and no Joliet one
  ([probe-cd-udf-names](../probe-cd-udf-names/README.md)). Its log here
  leaves out the lines with the names of its files.

`descriptors.bin` has the primary descriptor of `a.iso` and both of
`joliet.iso`, for the unit test.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md). The DOS run is the MS-DOS
7.10 of Windows 98 SE with MSCDEX.

```sh
wcl386 -bt=nt -l=nt_win -fe=volwin.exe volwin.c
wcl -bt=dos -l=dos -ml -fe=voldos.exe voldos.c
python tools/guest_probe.py --kind windows --image w98se.img \
    --cd joliet.iso --put 'volwin.exe=C:\VOLWIN.EXE' \
    --put 'voldos.exe=C:\VOLDOS.EXE' --run 'C:\VOLWIN.EXE' \
    --log 'C:\VOL.TXT' --done done --out results-joliet-win98se-86box.txt
python tools/guest_probe.py --kind dos --image w98se-dos-cd.img \
    --cd c.iso --put 'voldos.exe=C:\VOLDOS.EXE' \
    --run 'C:\VOLDOS.EXE END' --log 'C:\VOL.TXT' --done done \
    --out results-iso-dos-mscdex-86box.txt
```

## What they show

| Disc | File system | Flags | Longest name | Label and serial number from |
| --- | --- | --- | --- | --- |
| ISO 9660 | CDFS | 4000h | 221 | the primary descriptor |
| Joliet | CDFS | 4004h | 110 | the Joliet descriptor |
| UDF, no Joliet | UDF | 4004h | 255 | the File Set Descriptor |
| C:, FAT32 | FAT32 | 4006h | 255 | the disk |

- The serial number is four sums of bytes over the descriptor's 2048
  bytes: bytes 0, 4, 8 and so on make its lowest byte, bytes 3, 7, 11 its
  highest. The logs of `a.iso`, `b.iso`, `c.iso`, `joliet.iso` and the UDF
  disc all fit.
- GetFileInformationByHandle gives the same serial number, and so do the
  two DOS calls in a DOS box.
- INT 21h AX=71A0h gives the same name, flags and longest name.
- The UDF disc's logical volume is named "RR 3.0 Reading 6-9
  Personalized". GetVolumeInformationA gives "RR 3    0 Reading 6-9
  Personalized": what is before the dot is filled up to 8 characters, and
  the dot is gone. Whether it does that for a longer part, or for the
  labels of other discs, isn't shown.
- In a DOS box, AX=440Dh with CX=0866h and AX=6900h also work for a CD,
  with "CD001" or "NSR02" as the file system. In plain DOS with MSCDEX
  both fail with error 1.

rust-dos gives the values of the table, and INT 21h AX=440Dh fails for a
CD as in plain DOS, in a DOS box too.

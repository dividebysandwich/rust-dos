# The track list Windows 98 SE gives MSCDEX and MCI callers

This probe was for #3764. Battle Isle: The Andosia War's disc has a data
track, two short audio tracks and a last data track. Its disc check asks
MSCDEX for the audio disk info (IOCTL input 0Ah) and works from the last
track it gives. rust-dos gave the disc's own table of contents, track 4
last, and the check failed on the user's rip. The probe asks Windows 98
SE, and MS-DOS's MSCDEX for comparison, what they give.

`cdtoc.c` is a DOS program. It finds the first CD drive (INT 2Fh
AX=1500h) and the MSCDEX version (150Ch), and sends IOCTL input requests
to the drive through AX=1510h: device status (06h), audio disk info
(0Ah), audio track info (0Bh) for each track from 0 to the last track
0Ah gives plus 2, sector size (07h), volume size (08h), Q channel (0Ch)
and audio status (0Fh). It prints each request's status word and the
bytes of its control block, which it fills with EEh first.

`cdw.c` is a Windows program. It opens MCI's cdaudio device, logs the
number of tracks, the disc's length, and each track's type, position
and length, in MSF, then plays and seeks around the tracks and logs the
return codes and the mode and position after each. Then it finds the CD
drive through WNASPI32 and sends it SCSI READ TOC, format 0 in MSF and
in LBA, and format 1 (the sessions), and logs the bytes.

`build.cmd` builds both. `CDPRB.BAT` runs `CDTOC.EXE` in a DOS box with
its output in `C:\PRB\PRB.TXT`. `make_cues.py` writes the test discs:
CUE sheets with one BIN file per track, Mode 1 data tracks of zeros with
their sync and header, and audio tracks of silence.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of `tools/guest_probe.py`, with the disc in an ATAPI drive on
the secondary IDE channel:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put CDTOC.EXE='C:\PRB\CDTOC.EXE' --put CDPRB.BAT='C:\PRB\CDPRB.BAT' \
    --run 'C:\PRB\CDPRB.BAT' --log 'C:\PRB\PRB.TXT' --done done \
    --set 'Floppy and CD-ROM drives.cdrom_01_ide_channel=1:0' \
    --set 'Floppy and CD-ROM drives.cdrom_01_parameters=8, atapi' \
    --set 'Floppy and CD-ROM drives.cdrom_01_image_path=DISC.cue'
```

`CDW.EXE` ran in the same way, from `--run 'C:\PRB\CDW.EXE'`. MS-DOS 6.22
ran from a boot floppy with HIMEM.SYS, an ATAPI CD-ROM driver and
MSCDEX 2.23 (`--kind dos`, `--run 'A:\CDTOC.EXE > A:\PRB.TXT'`).

The discs, D for a data track and A for an audio track, each track's
first sector (INDEX 01) in brackets:

| Disc | Tracks | Log |
|---|---|---|
| d | D (0) | `results-win98se-86box-d.txt` |
| dd | D (0), D (3150) | `results-win98se-86box-dd.txt` |
| daa | D (0), A (3150), A (3900) | `results-win98se-86box-daa.txt` |
| a | A (0) | `results-win98se-86box-a.txt` |
| ad | A (0), D (900) | `results-win98se-86box-ad.txt` |
| aad | A (0), A (750), D (1650) | `results-win98se-86box-aad.txt` |
| daad | D (0), A (3300), A (3675), D (3975) | `results-win98se-86box-daad.txt` |
| dada | D (0), A (3150), D (4050), A (5700) | `results-win98se-86box-dada.txt` |
| daadg | D (0), A (3150), A (3900), D (16050) | `results-win98se-86box-daadg.txt` |
| the game's | D (0), A (280238), A (280313), D (280613) | `results-win98se-86box-game.txt`, `results-cdw-win98se-86box-game.txt`, `results-msdos622-86box-game.txt` |

The game's disc is the user's rip of it, as a CUE sheet. Its lead-out is
at sector 283763.

## Results

- **Windows 98 SE leaves out a data track that comes after an audio
  track, and every track after it.** 0Ah gives the track before it as
  the last: 1 for ad, 2 for aad and dada, 3 for daad, daadg and the
  game's disc. 0Bh fails for the tracks left out, with status 8102h
  (error 2, drive not ready), as it does for track 0 and the tracks
  past the end. Discs with no audio before a data track (d, dd, daa)
  and the audio disc (a) keep all their tracks.
- **The lead-out it gives is 2:30:00 before the left-out track's
  start,** where a CD-Extra disc's first session would end: 4800 for
  daadg (16050 - 11250) and 269363 for the game's disc (280613 -
  11250). When the track starts before 2:30:00, the lead-out is its
  start: 900, 1650, 3975 and 4050 for ad, aad, daad and dada.
- **0Ah, 08h and MCI agree.** 08h's volume size is that lead-out plus
  150 on every disc, as a count of frames from 00:00:00: 3150 for d's
  3000 sectors, 269513 for the game's disc. MCI's cdaudio device gives
  the game's disc 3 tracks, a length of 59:51:37 (a frame before the
  lead-out), and a length of 0 for track 3, which starts after that
  lead-out. Track 4 is out of range (282, MCIERR_OUTOFRANGE) for its
  type, position and length, and plays from tracks 2, 3 and 4, from
  62:18:38, and seeks to track 4 and to 62:30:00, return 282 too. A play
  from track 1 returns 0 and leaves the drive stopped at the end.
- **The drive's own table of contents keeps every track.** READ TOC
  through WNASPI32 gives tracks 1 to 4 and the lead-out at 283763, and
  one session.
- **MS-DOS's MSCDEX keeps every track** of the game's disc: 0Ah gives
  tracks 1 to 4 and the lead-out at 63:05:38 (283763), and 08h gives
  283763.
- **0Bh's control byte has the ADR in its low nibble** on both systems:
  41h for a data track, 01h for an audio one.
- Not taken up by the pull request: 06h's device status, 390h on
  Windows 98 SE and 796h with MS-DOS's driver (#3793), and 0Bh's error
  for a track the disc doesn't have, 810Ch with MS-DOS's driver, which
  is that driver's own.
- 0Ch's Q channel and 0Fh's audio status give where the drive's head
  was and what it played before the probe, which change from run to
  run.

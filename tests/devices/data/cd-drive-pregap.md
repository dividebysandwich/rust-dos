# A real CD drive's pregap and unreadable sectors

`cd-drive-pregap.py` asks a CD drive, through Windows' SCSI pass-through,
what it returns for reads of the first track's pregap (LBA -150 to -1)
and, if given one, for a sector of the disc that it can't read. It sends
only INQUIRY, READ TOC, READ CD, READ CD MSF and READ(10). It ran on an
LG BU40N (firmware 1.00) with a pressed retail CD-ROM.

`cd-drive-pregap.txt` is its output with the TOC's bytes, the two reads
of sector 0, and each read's byte count, hash, first bytes and time left
out, except the unreadable sector's times. That sector's three reads are
on one line, without its address. It shows:

- **LBA -150 to -101:** READ CD MSF fails with ILLEGAL REQUEST, INVALID
  FIELD IN CDB (5/24/00). READ CD, tried at LBA -150 only, fails with
  MEDIUM ERROR, NO SEEK COMPLETE (3/02/00); the original output timed it
  at about 8.7 seconds.
- **LBA -100 to -1:** READ CD MSF reads each of them, and READ CD and
  READ(10) read those they were tried on (READ CD at -100, -73, -38, -3
  and -1, READ(10) at -73 and -1). The original output showed Mode 1
  sectors with zeros for user data.
- **An unreadable sector:** READ CD (user data or the raw sector) and
  READ(10) fail with MEDIUM ERROR, L-EC UNCORRECTABLE ERROR (3/11/05),
  after 3 to 6 seconds. The probe doesn't read it with READ CD MSF.

`sectors_whose_edc_fails_are_read_errors` in `ide_tests.rs` checks
the last against the emulated drive.
`the_first_track_s_pregap_that_the_image_doesn_t_keep_reads_as_zeros`
checks LBA -100 to -1 of an image without the pregap, which read as the
drive read them, and
`the_first_track_s_pregap_that_the_image_doesn_t_keep_fails` the
pregap's senses with `-pregap unreadable`: those of LBA -150 to -101 as
the drive gives them, and for LBA -100 to -1 the unreadable sector's.

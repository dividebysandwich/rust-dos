# A real CD drive's pregap and unreadable sectors

`cd-drive-pregap.py` asks a CD drive, through Windows' SCSI pass-through,
what it returns for reads of the first track's pregap (LBA -150 to -1)
and, if given one, for a sector of the disc that it can't read. It sends
only INQUIRY, READ TOC, READ CD, READ CD MSF and READ(10). It ran on an
LG BU40N (firmware 1.00) with a pressed retail CD-ROM.

`cd-drive-pregap.txt` is its output with the hashes, the first bytes of
each sector and the TOC's bytes left out, and the unreadable sector's
three reads on one line, without its address. It shows:

- **LBA -150 to -101:** READ CD MSF fails with ILLEGAL REQUEST, INVALID
  FIELD IN CDB (5/24/00). READ CD by LBA fails with NOT READY (3/02/00),
  after about 8.7 seconds.
- **LBA -100 to -1:** READ CD MSF, READ CD and READ(10) read them. The
  original output showed Mode 1 sectors with zeros for user data.
- **An unreadable sector:** READ CD (user data or the raw sector) and
  READ(10) fail with MEDIUM ERROR, L-EC UNCORRECTABLE ERROR (3/11/05),
  after 3 to 6 seconds.

`sectors_whose_edc_fails_are_read_errors` in `ide_tests.rs` checks
the last against the emulated drive.

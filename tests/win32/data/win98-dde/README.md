# How Windows 98 SE carries DDE data between processes

This probe is for #2441. It is where `win32_dde_tests.rs` takes the
values that Windows 98 SE gives: whether global memory is shared between
processes, what reaches the reader of a DDE message, and what the
`DDElParam` functions give. The tests don't read these files.

`OLEPRB.EXE` starts a copy of itself as the DDE peer (`OLEPRB P`), a
window of another process, and drives every case from the first
process, the poster. It sends the peer its commands with SendMessage,
so the log's order is the order things happened in. Each process adds
its lines to `D:\OLEPRB.TXT`, a path in the emulated machine, with the
case's number and its process and thread IDs.

- **Part A** puts a pattern in a global block (fixed and moveable, with
  and without `GMEM_DDESHARE`, 64 and 100000 bytes) and has the peer
  look for it at the block's address and through its handle.
- **Part B** posts DDE messages with 64-byte moveable blocks to the peer
  and logs what both ends see of each handle, before and after the
  frees that the documentation asks for: INITIATE (B1), EXECUTE (B2),
  POKE with and without fRelease (B3), ADVISE (B4), REQUEST and the
  DATA that answers it (B5), POKE without `GMEM_DDESHARE` (B6), a POKE
  whose poster ends before the peer reads it (B7, `OLEPRB K`), the
  `DDElParam` functions on plain values in one process (B9), and a
  packed lParam in a message that isn't DDE's (B10). B8 is part B again
  with the peer in the poster's own process.

## The files

`oledde.c` and `oleprb2.h` are the files that were run, unchanged.
They were part of a larger probe whose other parts tried OLE 1's
libraries, and which isn't committed. `oleprb.h` is that probe's header
without the control block's fields and constants that only those other
parts used, and `ddeprb.c` is its main file with only what parts A and
B use. The log's first line still calls it the "OLE and DDE probe".

The program that ran was built from the larger probe with Open Watcom
2.0 beta (the build of 2026-10-01), with the `wcl386` line that
`build.sh` has; its SHA-256 was
79cd755a04477e777278e3e25bde29097f281638c4df6740b907f3d6ccbd363f.
`build.sh` builds these files in the current folder, with the
compiler's folder in `WATCOM`. That build gave XXH3-128
ac0f206f104bacdb2b572231a1a00ad3, and wasn't run.

## Results

`results-win98se.txt` holds parts A and B of one run, the log's first
1191 lines, with LF line ends where the probe wrote CRLF. The run was in
Windows 98 SE booted in rust-dos, on a private copy that had been used
before, so it isn't an untouched installation. Started from Start >
Run.

- **Part A** (lines 4 to 51): in the peer, every block's handle is
  "not a block here" (GlobalFlags 8000h, error 6), and the pattern isn't
  at its address. Global memory is private to each process, with and
  without `GMEM_DDESHARE`.
- **Part B, two processes** (lines 52 to 690): the peer gets a block of
  its own for POKE, ADVISE, DATA and EXECUTE, with the poster's bytes.
  Neither side's writes reach the other, and a free on one side leaves
  the other's block valid. B7's POKE is read after its poster ended.
  `PackDDElParam` gives the atom and a 16-bit value for POKE, ADVISE
  and DATA (B3's POKE on line 137 has lParam `C19C3086`, for the item
  atom C19Ch), and two words for an ACK (`30868000` on line 71).
- **B9** (lines 594 to 685): the `DDElParam` functions' results for
  plain values, which `the_ddelparam_functions_give_what_windows_98_gives`
  checks.
- **B8, one process** (lines 691 to 1191): POKE, ADVISE and DATA are
  copied in one process too, and freeing either handle frees both.
  EXECUTE's handle reaches the peer unchanged. The emulator keeps one
  handle for all of them in one process; the pull request says why.

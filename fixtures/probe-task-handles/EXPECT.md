# HNDPRB: what each result would mean (written before the compile)

Windows 98 SE, one boot, the probe started once from Start > Run.

## Handles a task starts with ("at start" jft bytes, "default" count)

- Bytes 0 to 4 refer to files (not FF) and the default count is 15:
  a task starts with five handles in use, as the emulator's
  `init_task_psp` gives it. Then Carmen USA's MOHAWK.WIN open fails on
  Windows too, and the emulator is right there.
- Bytes 0 to 4 are FF and the count is 20: a task starts with no
  handles in use. The emulator's `init_task_psp` is wrong, and with it
  the game has room for MOHAWK.WIN.
- Any other mix (some of 0 to 4 in use, or a count that doesn't match
  the free slots): recorded as it is; the emulator should start a task
  with the same slots in use.
- The size at 32h isn't 20, or the table isn't in the PDB (pointer not
  PDB:0018): recorded; a task's table differs from the emulator's.
- The first handle of the count is the lowest free slot either way.

## SetHandleCount

- (10) with a table of 20: a return of 20 means it returns the table's
  size, and the emulator's #2556 is right; 10 means it returns the count
  asked for.
- (30): a return of 30 and a size of 30 after it, with 25 more opens
  (or 30 minus the slots in use), means it grows the table; the table's
  new pointer shows where.
- (10) after (30): 30 means a smaller count leaves the table; 10 with a
  size of 10 means it shrinks it.
- (300): 255 means it caps the count; anything else is recorded.
- The count after (300) is the room it really gives.
- An open count that stops below the size with error 4 means another
  limit, such as the system file table (FILES=), and is recorded as such.

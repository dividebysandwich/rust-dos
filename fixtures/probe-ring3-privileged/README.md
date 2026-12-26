# Instructions only the system may run, in a program

What Windows 98 SE does when a program runs an instruction that only the
system may run, such as a move to or from a control register. Tomb Raider:
The Lost Artifact sets a bit of CR4 at its start, on every processor of
family 5 or later.

## The probes

`privins.c` runs each instruction in a 32-bit program and logs whether it
raised an exception, where the program went on and which registers changed.
Each starts with 11111111h in EAX, 22222222h in ECX and so on to EDI.
`sh build.sh` builds `PRIVINS.EXE` with MinGW, without the C library.

`privi16.c` runs some of them in a Windows 3.1 program, which OpenWatcom
builds:

```sh
wcl -bt=windows -l=windows -3 -ms -zW -fe=PRIVI16.EXE privi16.c
```

They log to `C:\PRIVINS\OUT.TXT` and `C:\PRIVINS\OUT16.TXT`. Its last
instruction ends `PRIVI16.EXE`, so that log has no "done" line.

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
    --put 'PRIVINS.EXE=C:\PRIVINS\PRIVINS.EXE' \
    --run 'C:\PRIVINS\PRIVINS.EXE' --log 'C:\PRIVINS\OUT.TXT' \
    --done done --out results-win98se-86box.txt
```

`results-win98se-86box.txt` and `results-win16-win98se-86box.txt` are
Windows 98 SE's logs in 86Box, on a Pentium II.

## Results

The program goes on after each of these, with no exception. A segment, an
operand size or a REP before some of them doesn't change that:

- **Moves from CR0 to CR7** leave the program's register as it was. It
  doesn't get the control register's value.
- **Moves to CR0, CR3 and CR4** change nothing. After writes to CR0
  that turn EM and MP on, or paging and protection off, SMSW gives what it
  gave before. After one to CR4 that turns TSD on, RDTSC still runs. After
  0 is written to CR3, the program and the system go on. So they do after
  one to CR2, which nothing here reads back.
- **CLTS** clears CR0's TS, which SMSW shows, and the system sets again
  soon after.
- **Moves from DR0 to DR3** give 0 at first, and then what the program
  wrote there, in another thread too. GetThreadContext doesn't show that
  value, and these moves don't give or change one that SetThreadContext
  set. Moves from DR4 to DR7 leave the program's register as it was, and
  moves to them have no effect that the probe sees: with an address in DR0
  and a write to DR7 that turns its breakpoint on, the code there runs
  without an exception.
- **INVD, CLI and STI** go on. So does **HLT**, at once: it takes as long
  as CLI.

These raise an access violation (C0000005) at the instruction: a move from
or to a test register, RDMSR, WRMSR, RDPMC, WBINVD, INVLPG, LMSW, LGDT, LIDT,
LLDT and LTR.

SMSW, SGDT, SIDT, SLDT, STR and RDTSC aren't kept from programs, and IN
from the VGA's port 3DAh reads it.

A Windows 3.1 program gets the same for those that `privi16.c` runs. WBINVD
ends it. What it writes to DR1 is there at the next read but one: a read
right behind the write gave 0, and one of DR0 after a write gave a value of
the system's. rust-dos gives what was written.

Not tried: whether a program sees what another wrote to DR0 to DR3, and
32-bit code that a Windows 3.1 program calls. rust-dos has one set of these
values for all programs, beside the threads' debug registers. In the probe
a breakpoint that SetThreadContext set for the running thread didn't stop
the code either, which it does in rust-dos; whether that is Windows or 86Box
isn't known.

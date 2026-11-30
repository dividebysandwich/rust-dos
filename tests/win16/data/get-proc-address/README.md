# GetProcAddress with names such as "#6" on Windows 98

This probe is for #2540. It records what the 16-bit `GetProcAddress`
gives for names with a `#`, and compares that with what it gives for
ordinals passed as numbers.

It looks in three modules: `HASHDLL.DLL`, which is our own, `VER.DLL` and
`KERNEL`. In `HASHDLL.DLL`, ordinal 6 has no name and ordinal 7 is
`NAMED7`, so an address for `#6` there can't come from a name. The probe
never calls the functions it finds.

`src/hashprb.c` goes through the modules twice. Pass 1 has ordinals 1 to
16 as numbers, five plain names, and `#6`, `#7`, `#11` and `#3`. Pass 2
has the same numbers again, then 250, 999, 0, 65534 and 65535, and the
other names. Between its `== start` and `== end` lines, each line of
`HASHPRB.TXT` starts with the pass. A name's line ends with each number
in that pass that gave the same result, so for a name that gave 0, those
are the numbers that gave 0 too.

It ran once, in one boot of one private copy of Windows 98 SE, in
rust-dos at 42aaf952. The log has both passes and its `== end` line. Only
the log's line endings have been changed, from CRLF to LF.

## Results

These are the same in all three modules, unless it says otherwise:

- `#` and decimal digits give the same address as that ordinal. In
  `HASHDLL.DLL`, that includes ordinal 6, which has no name.
- Zeros in front don't change this: `#06` and `#0006` are ordinal 6.
- A larger number is taken modulo 65536: `#65542` (65536 + 6) and
  `#4294967302` (2^32 + 6) are ordinal 6. `#65536` gives 0.
- These give 0: `# 6`, ` #6`, `#6 `, `#6x`, `#x6`, `#0x6`, `#+6`, `#-6`,
  `##6`, `#`, `#0`, `#00`, `6` and an empty name. `#250`, `#999` and
  `#65535` give 0 too, and those ordinals aren't there. Nor are 3 and 11
  in `HASHDLL.DLL`, where `#3` and `#11` give 0.
- `NoSuchName` and `ANON6` give 0. Ordinals 0, 250, 999, 65534 and 65535
  give 0 as numbers too.
- `NAMED7` and `named7` are ordinal 7 in `HASHDLL.DLL`. In `VER.DLL`,
  `GetFileVersionInfoSize` is ordinal 6 and `VERQUERYVALUE` is ordinal
  11. `GetVersion` is ordinal 3 in `KERNEL`. Each of these names gives 0
  in the other two modules.

## What isn't shown

- **This isn't a real PC, and it isn't Windows 3.1.** The copy of Windows
  98 isn't a fresh install, and its history is unknown.
- `#0` and `#00` can't be told apart from other names that give 0. The
  log doesn't show why a name gives 0.
- Module handle 0, a function whose own name starts with `#`, names with
  characters over 7Fh, and 32-bit functions that look up 16-bit ones
  weren't tested.

## Building it

`sh build.sh`, in `src`, builds both files with Open Watcom, whose folder
is in `WATCOM`. The script only works on Windows, in a shell that has
`cygpath`, such as Git Bash. `HASHDLL.DLL` has to be in `HASHPRB.EXE`'s
folder. The files that ran had these XXH3-128 hashes. Another build's
can differ.

| File | XXH3-128 |
|---|---|
| `HASHPRB.EXE` | 62c15fd3bf3fe4778c7cf1aa63a77eff |
| `HASHDLL.DLL` | cfad56c0b4e9c56d7ca431ee9047e30b |

The tests in `tests/win16/win16_get_proc_address_tests.rs` use these
results. No test reads the log.

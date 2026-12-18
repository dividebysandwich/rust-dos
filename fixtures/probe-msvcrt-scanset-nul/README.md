# MSVCRT's sscanf with a 0 inside a scanset

This probe was for #4515. Heavy Gear II splits the text of its menus'
lists into lines with `sscanf(p, "%[^\r\n" "\0" "]%n", line, &n)` and
moves on by `n + 2`: the format in memory is `%[^\r\n`, a 0 byte, then
`]%n`. The built-in MSVCRT read the format only up to the 0, so `%n`
never stored, and the Instant Action screen listed the first terrain's
name two characters shorter on each line.

`scanprb.c` loads `MSVCRT.DLL` by name, so the system's copy runs, and
calls its `sscanf` with four formats:

- f1, the game's `%[^\r\n` 0 `]%n`, on two lines and on one;
- f2, `%[a` 0 `b]%n`, which tells whether the characters after the 0
  are in the set;
- f3, `%[^x` 0 `]x%d%n`, which tells whether the format goes on after
  the `]`;
- f4, `%[^\r\n]%n`, the same set without the 0, as a control;
- f5, `%*[a` 0 `b]%n`, the set with its assignment suppressed;
- f6, `%2[a` 0 `b]%n`, with a width;
- f7, `%[a` 0 0 `b]%n`, with two 0s;
- f8, `%[a` 0 `b]%[c` 0 `d]%n`, two such sets;
- w2, `swscanf` with the wide `%[a` 0 `b]%n`;
- with `fopen` and `fscanf`, f2 and f9, `%[^\n` 0 `]%n`, on a file of
  "ab", a 0 byte, "cd" and a line feed, which tells whether the 0 is
  one of the set's characters.

For each it logs the result, the text the scanset stored and the values
`%d` and `%n` stored (-1 for one not stored). It writes
`C:\SCANPRB\SCANPRB.TXT` and quits.

`build.cmd` builds `SCANPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion C0000A04, its own MSVCRT.DLL) in 86Box, on the script's
standard machine, and on rust-dos's built-in Windows 98 SE at main
5a8e4794994b, with the first five cases (f1 to f4):

```
rust-dos-lock shared --name guest-probe-scanprb -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-msvcrt-scanset-nul/scanprb.exe='C:\SCANPRB\SCANPRB.EXE' \
    --run 'C:\SCANPRB\SCANPRB.EXE' --log 'C:\SCANPRB\SCANPRB.TXT' --done done \
    --out fixtures/probe-msvcrt-scanset-nul/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-msvcrt-scanset-nul/results-rust-dos-main.txt
```

The logs are `results-win98se-86box.txt` and `results-rust-dos-main.txt`,
with CRLF turned into LF. Nothing in them changes between runs.
`results-rust-dos-branch.txt` is the same probe, all cases, with
`--no-86box`, on a build of #4516's branch at d8bda1683 merged with
#4520 (which changes only DINPUT). It is the same as Windows 98 SE's
log, line for line.

## Results

- A scanset goes on past a 0 in the format up to its `]`, and the 0 is
  one of its characters: f2's set is `a`, 0 and `b`, and reads "abba";
  on the file, f2 takes "ab" and the 0 (`n` = 3), and f9 stops before
  the 0 (`n` = 2). Two 0s (f7), a suppressed set (f5, `n` = 4), a width
  (f6 reads "ab") and two such sets in one format (f8) behave alike,
  and so does `swscanf` (w2).
- The format goes on after that `]`: f1 stores `n` = 12 on both inputs,
  and f3 returns 2 with `d` = 7 and `n` = 5.
- The built-in MSVCRT at main stopped at the 0: `n` and `d` were never
  stored, f2 read only "a", and f3 returned 1.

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
- f4, `%[^\r\n]%n`, the same set without the 0, as a control.

For each it logs the result, the text the scanset stored and the values
`%d` and `%n` stored (-1 for one not stored). It writes
`C:\SCANPRB\SCANPRB.TXT` and quits.

`build.cmd` builds `SCANPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion C0000A04, its own MSVCRT.DLL) in 86Box, on the script's
standard machine, and on rust-dos's built-in Windows 98 SE at main
5a8e4794994b:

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

## Results

- A scanset goes on past a 0 in the format up to its `]`, and the 0 is
  one of its characters: f2's set is `a`, 0 and `b`, and reads "abba".
- The format goes on after that `]`: f1 stores `n` = 12 on both inputs,
  and f3 returns 2 with `d` = 7 and `n` = 5.
- The built-in MSVCRT at main stopped at the 0: `n` and `d` were never
  stored, f2 read only "a", and f3 returned 1.

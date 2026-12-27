# MSVCRT.isleadbyte / _isctype / _pctype / _ctype / __mb_cur_max probe

Probes `MSVCRT.DLL`'s `isleadbyte(c)`, `_isctype(c, _LEADBYTE)`, `_pctype`,
`_ctype`, and `__mb_cur_max` across `LC_ALL` (0), `LC_CTYPE` (2), `LC_NUMERIC`
(4), and `_setmbcp(932)` / `_setmbcp(1252)`.

## Tested values

`0x00, 'A', 0x80, 0x81, 0x9F, 0xA0, 0xDF, 0xE0, 0xFC, 0xFD, 0xFF, -1 (EOF), -127, 0x181, 0x141, -191`.

`probe.c` guards `_pctype[v]` and `_ctype[v + 1]` with `v >= -1 && v <= 255`
and logs `n/a` for out-of-range test values (`-127`, `0x181`, `0x141`, `-191`).

## Key results on Windows 98 SE (86Box, US English, ACP 1252)

`results-win98se-86box.txt`:

- Initially (`"C"`), `__mb_cur_max = 1` and `*_pctype == _ctype + 1`
  (`780371AE` == `780371AC + 2`), all lead-byte bits `0`.
- `setlocale(LC_ALL, "")` selects `English_United States.1252` with
  `__mb_cur_max = 1`, pointing `*_pctype` at a separate heap table
  (`00760C96`) while leaving `_ctype` (`780371AC`) unchanged; all tested
  values return `0`.
- `setlocale(0, "C")` points `*_pctype` back to `_ctype + 1` (`780371AE`).
- `setlocale(2, ".932")` returns `NULL` on US Windows 98 SE (CP932 locale
  data is not installed); the subsequent `setlocale(4, "C")` (`LC_NUMERIC`)
  and `setlocale(2, "C")` (`LC_CTYPE`) calls leave `"C"` / `780371AE` in
  place (non-`"C"` isolation of `LC_NUMERIC` and reset by `setlocale(2, "C")`
  are shown by the Japanese run below).
- `_setmbcp(932)` returns `0` and updates `_getmbcp()` to `932`, while leaving
  `__mb_cur_max = 1`, `isleadbyte`, `_isctype`, `*_pctype`, and `_ctype`
  unchanged (`0`).
- `isleadbyte(-127)`, `isleadbyte(0x181)`, `isleadbyte(0x141)`,
  `isleadbyte(-191)`, and `_isctype(0x181, 0x8000)` all return `0`.

## Key results on Windows 98 SE (86Box, Japanese, ACP 932)

`results-win98se-jp-86box.txt`:

- Initially (`"C"`), `__mb_cur_max = 1` and `*_pctype == _ctype + 1`
  (`780371AE` == `780371AC + 2`), all lead-byte bits `0`.
- `setlocale(0, "")` and `setlocale(2, ".932")` select `Japanese_Japan.932`,
  raise `__mb_cur_max` to `2`, and point `*_pctype` at a separate heap table
  (`00760C96`) where `0x81..=0x9F` and `0xE0..=0xFC` have `0x8000` set.
  `_ctype` (`780371AC`) remains all `0` for `LEADBYTE`.
- In `Japanese_Japan.932`, `isleadbyte` masks to `unsigned char`:
  `isleadbyte(-127) = 0x8000`, `isleadbyte(0x181) = 0x8000`,
  `isleadbyte(0x141) = 0`, `isleadbyte(-191) = 0`. Meanwhile `_isctype` bounds
  checks `-1..=255`: `_isctype(-127, 0x8000) = 0` and
  `_isctype(0x181, 0x8000) = 0`.
- `setlocale(4, "C")` (`LC_NUMERIC`) leaves `LC_CTYPE`, `*_pctype`,
  `isleadbyte`, `_isctype`, and `__mb_cur_max` unchanged.
- `setlocale(0, "C")` and `setlocale(2, "C")` point `*_pctype` back to
  `_ctype + 1` (`780371AE`) and clear lead bytes, while leaving
  `__mb_cur_max = 2`.
- `_setmbcp(932)` and `_setmbcp(1252)` leave `*_pctype`, `_ctype`,
  `isleadbyte`, `_isctype`, and `__mb_cur_max` untouched.

## Running

Build `PROBE.EXE` with Open Watcom (`wcl386 -q -bt=nt -l=nt_win -fe=PROBE.EXE
probe.c`, with `WATCOM` set), then run:

```sh
rust-dos-lock shared --name probe-isleadbyte -- \
    python tools/guest_probe.py --kind windows --image W98SE.img \
    --put PROBE.EXE='C:\PROBEL\PROBE.EXE' \
    --run 'C:\PROBEL\PROBE.EXE' --log 'C:\PROBEL\OUT.TXT' --done done \
    --out fixtures/probe-msvcrt-isleadbyte/results-win98se-jp-86box.txt
```

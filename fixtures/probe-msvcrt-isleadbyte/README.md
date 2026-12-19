# MSVCRT.isleadbyte / _isctype / _pctype / __mb_cur_max probe

Probes `MSVCRT.DLL`'s `isleadbyte(c)`, `_isctype(c, _LEADBYTE)`, `_pctype[c] & _LEADBYTE`, and `__mb_cur_max` across `"C"`, `""` (`English_United States.1252`), `".932"`, `"C"`, and after `_setmbcp(932)`.

## Tested values

`0x00, 'A', 0x80, 0x81, 0x9F, 0xA0, 0xDF, 0xE0, 0xFC, 0xFD, 0xFF, -1 (EOF), -127, 0x181`.

Note: `probe.c` guards `_pctype[v]` with `v >= -1 && v <= 255` and logs `-99` (`0xFFFFFF9D`) for out-of-range test values (`-127`, `0x181`).

## Key results on Windows 98 SE (86Box, US English, ACP 1252)

- `setlocale(LC_ALL, "")` selects `English_United States.1252` with `__mb_cur_max = 1` and all tested values returning `0`.
- `setlocale(LC_ALL, ".932")` returns `NULL` on US Windows 98 SE (CP932 locale data is not installed).
- `_setmbcp(932)` returns `0` and updates `_getmbcp()` to `932`, while leaving `__mb_cur_max = 1`, `isleadbyte`, `_isctype`, and `_pctype` unchanged (`0`).
- `isleadbyte(-127)`, `isleadbyte(0x181)`, and `_isctype(0x181, 0x8000)` all return `0`.

## Running

Compile `probe.c` as a 32-bit PE importing only `KERNEL32.DLL` (with PE subsystem version 4.00 for Windows 98 SE), then run:

```sh
rust-dos-lock shared --name probe-isleadbyte -- \
    python tools/guest_probe.py --kind windows --image W98SE.img \
    --put probe.exe='C:\PROBEL\PROBE.EXE' \
    --run 'C:\PROBEL\PROBE.EXE' --log 'C:\PROBEL\OUT.TXT' --done done \
    --out fixtures/probe-msvcrt-isleadbyte/results-win98se-86box.txt
```

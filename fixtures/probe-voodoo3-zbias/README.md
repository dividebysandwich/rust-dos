# What 3dfx's Voodoo3 driver does with Direct3D's ZBIAS

Three Direct3D 7 test programs draw triangles with different ZBIAS
values. They run on 3dfx's own driver in a booted Windows 98 SE, on
rust-dos's emulated Voodoo3. A local log records what the driver wrote to
the card's registers for each triangle. No game is needed, and the
pictures aren't part of the measurement.

| Program | Draws | Its result |
| --- | ---: | --- |
| `tests/win32/data/v3z.c` | 144 | levels by Z. Its W is NaN in all 72 draws by W |
| `tests/win32/data/v3w.c` | 50 | levels by W with a valid W, and by Z, with a perspective projection |
| `v3p.c` (here) | 66 | ZBIAS 0 and 2 only: 30 pairs of draws by W, 3 of them with a NaN W, and 3 by Z |

In all 260 draws, the level is -2 * ZBIAS. `tests/win32/data/v3-zbias-levels.txt`
lists the levels. The unit test `the_depth_bias_is_what_3dfxs_driver_wrote`
(`src/win32/ddraw/d3d/hal/voodoo.rs`) checks rust-dos's own Direct3D HAL
with the level of each measured ZBIAS. It has the numbers in its own
code. No test reads the list.

`v3p.c` was also made to find the formula of the W that the driver
sends. That isn't what these files are for, and nothing here is evidence
for a formula (#2420).

## Versions

- Windows 98 SE (4.10.2222), DirectX 7, and 3dfx's Voodoo3 driver
  4.11.01.1151. The image isn't in the repository. The programs record
  the driver's version. They don't read DirectX's version.
- rust-dos at 56b960b05c429019fecc38a7632fe644a05c7ce9 with
  `reglog.patch` (made with `git diff`). It's a build only for this
  measurement, and shows nothing about speed. XXH3-128 of its
  `rust-dos.exe`: `1e7d78127c140e1f0b690c242694ab8e`.
- The programs, with Visual C++ 2019's tools. Only comments in the three
  `.c` files have changed since these builds (one in `v3w.c` has moved).
  XXH3-128:
  - `v3z.exe`: `0fbb36f8804fb18209524f6705d24cb3`
  - `v3w.exe`: `41daee65a28bd6e9cd6d34b19f1c8341`
  - `v3p.exe`: `8f8b4595811ac637bd510b7246b5a7bc`

## Files

- `reglog.patch`: with `RUST_DOS_LOCAL_VOODOO_LOG` set to a new file's
  path, it writes a line for each triangle (T), and before it one for the
  setup unit's vertices (S) if that unit drew it. The patch also has two
  older experiments for Giants: Citizen Kabuto, in rust-dos's own HAL.
  `RUST_DOS_LOCAL_ZBIAS_A=1` takes ZBIAS once off the level, and
  `RUST_DOS_LOCAL_ZBIAS` changes the depth test or the blending of some
  ZBIAS draws. Leave both unset. The script that ran the programs unsets
  both in its saved version. Its hash was checked before each of the
  third program's runs. It wasn't recorded for the first two programs,
  and the script was changed between their runs. 3dfx's driver doesn't
  use that HAL in any case.
- `RULES.md`, `RULES-W.md` and `PLAN-P.md`: the rules of the three
  measurements. The first two were written before their runs. Since
  then, only private names, steps and references have been taken out.
  One of those was a sentence that gave labels to two values of k.
  `PLAN-P.md` is a summary, written after the run, of the parts about
  the levels.
- `analyse.py`: the checks of `RULES.md`, for `v3z.c`'s results.
- `analyse_w.py`: the checks of `RULES-W.md`, for `v3w.c`'s results. It
  runs `analyse.py` from its own folder.
- `levels.py`: the levels of all three programs. It was written after
  the runs.
- `cases_p.py` and `v3p_table.h`: `v3p.c`'s cases, and the header that
  `python -I cases_p.py <new file>` makes from them.
- `msvcrt.def` and `pe4.py`: for the build.

## Building the programs

They need 32-bit Visual C++ tools and a Windows SDK, for `windows.h`,
`ddraw.h` and `d3d.h`. `msvcrt.def` and `pe4.py` were written for these
programs. Run the commands in this folder. `<name>` is `v3z`, `v3w` or
`v3p`, and `<source>` is the path of its `.c` file:

    lib /nologo /def:msvcrt.def /machine:x86 /out:msvcrt_windows.lib
    cl /nologo /W4 /O1 /arch:IA32 /GS- /Gs65536 /Zl /Fe<name>.exe <source> /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS,5.01 kernel32.lib user32.lib msvcrt_windows.lib
    python -I pe4.py <name>.exe

The linker can't set a version below 5.01, and Windows 98 only runs 4.x.
`pe4.py` sets the version to 4.0. A program ends at once on anything but
Windows 95, 98 or Me. Never start one on the host.

## Running one

1. Use a new copy of the Windows 98 SE image for each run. Put the
   program in the root of its C: drive as `V3Z.EXE`. All three write
   `V3Z.TXT` there.
2. Start the patched rust-dos with `machine=svga_voodoo3`,
   `cpu=pentium_ii`, `memsize=256`, `voodoo_renderer=software`,
   `win32=false`, the copy as a hard disk with `-boot`, and a CD image as
   D:. Use `--deterministic --cycles 50000 --start-time
   "2026-11-04 12:00:00" --hidden --mute --debug-server 127.0.0.1:0`, and
   set the log's variable. The kept configuration had
   `keyboard_layout=auto`. Use a fixed layout, such as `us`, for a new
   run. These steps haven't been run with one.
3. While paused at these emulated times, in ms, send Esc (65000), Ctrl+Esc
   (67000), R (69000) and `C:\V3Z.EXE` with Enter (71000). Stop at 120000
   and end the emulator. The times fit that image. Another one may need
   others.
4. Run `rust-dos commit` on the copy. Then copy `V3Z.TXT` out of it and
   keep it with the log, as `reg.log`, in one folder. `V3Z.TXT` has to end
   with "end".

Each of the three programs ran twice, once with the log and once without
it. The rules say what the two runs have to share.

## Checking the results

With the `V3Z.TXT` and `reg.log` of each run in `<runs>/run<something>/`:

    python -I levels.py <runs>
    python -I analyse.py <runs>/run<the first program's>
    python -I analyse_w.py <runs>/run<the second program's>

`levels.py` should print the draws of the table above and an empty list
after "not -2 x ZBIAS". The other two should exit with 0.

The raw logs and `V3Z.TXT` files aren't here, so these three need a new
run. On the saved runs, these scripts print the same as the original
ones did.

## Limits

- Only this driver, in this version, was measured, with this Windows and
  DirectX on an emulated Voodoo3. No real card was measured, and neither
  was a driver for another 3dfx card. The levels show what the driver
  sends. They don't show that a game's picture is right.
- With a valid W, ZBIAS 0, 1, 2, 16 and 17 were measured by W. 8, 32, 255
  and 0xFFFFFFFE (which gives +4) have a valid level by Z only. By W, the
  first program has the formula's level for those four, but with a NaN
  W. That program sets no projection, and why its W is NaN isn't known.
- Nothing was measured for 3 to 7, 9 to 15, or anything above 17 except
  32, 255 and 0xFFFFFFFE. Using the formula for those is an assumption.

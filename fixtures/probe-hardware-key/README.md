# HKLM\Hardware probe

What Windows 98 SE keeps under `HKLM\Hardware`, and which values of
`Description\System\CentralProcessor\0` it writes at each start.

Impossible Creatures' `ICConfig.exe` (1.1 patch 3 hotfix) looks for a
value named `~MHz` in that key. It doesn't check that the key opened, and
without the key it asks `RegEnumValueA` for the next value of a null key
until it gets `ERROR_NO_MORE_ITEMS` (259), which never comes (#5062).

`hwkey.c` writes to `C:\PRB\HWKEY.TXT`:

- what `RegOpenKeyExA` returns for the key's path, with one or two
  backslashes at its end, and with one at its start;
- what `RegEnumValueA` returns for a null key;
- the keys and values under `HKLM\Hardware`, in the order they come;
- the processor's key again, once it has opened System Properties, whose
  first page names the processor. With a file `C:\PRB\STILL.TXT` it opens
  nothing and looks again after two minutes.

## Results on Windows 98 SE

Windows 98 SE 4.10.2222 A in 86Box 6.0 (build 9001). The Pentium II and
Celeron runs are on the standard machine of `tools/guest_probe.py`, with
DirectX 6.1a. The 486DX2 and Am5x86 runs are on a Lucky Star LS-486E
(`ls486e`) with an S3 Trio64 and 32 MB. The 486DX2 has no CPUID, and
`GetSystemInfo` gives it level 0 and revision 0.

| File (`results-win98se-86box`...) | Processor | Before Windows started |
|---|---|---|
| `.txt` | Pentium II (Deschutes), 350 MHz | nothing changed |
| `-planted.txt` | Pentium II (Klamath), 233 MHz | `plant.reg` put into the registry |
| `-deleted-pentium-ii.txt` | Pentium II (Klamath), 233 MHz | `delete.reg` deleted the key |
| `-deleted.txt` | Celeron (Mendocino), 333 MHz | `delete.reg` deleted the key |
| `-am5x86-deleted.txt` | Am5x86, 133 MHz | `delete.reg` deleted the key |
| `-deleted-deschutes.txt` | Pentium II (Deschutes), 350 MHz | `delete.reg` deleted the key; `STILL.TXT` |
| `-deleted-deschutes-second-start.txt` | the same | nothing: the second start of the run above |
| `-planted-deschutes.txt` | Pentium II (Deschutes), 350 MHz | `plant.reg` put into the registry |
| `-planted-vendor.txt` | Pentium II (Deschutes), 350 MHz | `plant-vendor.reg` deleted the key and made it with a planted vendor and no `Update Status` |
| `-486dx2.txt` | 486DX2, 66 MHz | nothing changed |
| `-486dx2-planted.txt` | 486DX2, 66 MHz | `plant.reg` put into the registry |
| `-486dx2-deleted.txt` | 486DX2, 66 MHz | `delete.reg` deleted the key |

The standard image was last started on the Deschutes, by the image's
notes, so the runs on it change no processor. The 486DX2's image has a
Pentium II's name in its key, so System Properties was opened on one
before.

What a start does:

- On a processor with CPUID, Windows writes `VendorIdentifier`, CPUID's
  vendor ("GenuineIntel", or "AuthenticAMD" on the Am5x86), over what is
  there, whether the processor is another one (Klamath) or the same as
  at the last start (Deschutes). It makes the key again where it was
  deleted, with this value alone.
- On the 486DX2, it doesn't make the key, and leaves a planted
  `VendorIdentifier` as it is.
- Where the key is there before the start, it writes `Update Status`: 7
  in the Pentium II runs, with or without one in the key, and 1 over the
  planted one on the 486DX2. A key that the start makes doesn't have it
  until the second start.
- It keeps a planted `Identifier` (Klamath, Deschutes and 486DX2) and the
  value it doesn't know, so the key is kept on disk.
- It doesn't write `Identifier`: two minutes after the start, with
  nothing opened, the key still has none, at the first start and at the
  second.

What System Properties does when it opens:

- It writes `Identifier`, the processor's name, also over one that is
  there (Pentium II and 486DX2): "Pentium(r) II Processor", "Intel(r)
  Celeron(tm) Processor", "x86 Family 4 Model 14 Stepping 0" (the
  Am5x86) and "80486" (the 486DX2, but not over the planted name there).
- On the 486DX2, it makes the key where there is none, with no values.

Not shown: what Windows' setup leaves in the key, since System Properties
may have been opened on both images before.

In every run:

- The key has no `~MHz`, and its enumeration ends with 259.
- Where the key is there, its path opens with one backslash at its end.
  With two, the call returns 1010, and with one at the start 2. The
  built-in Windows opens the key with two at the end as well, which
  #5062's fix leaves as it is.
- A null key gives 1010 (`ERROR_BADKEY`) for the indexes 0 to 2.

The standard machine's image had Voodoo2 drivers installed before, whose
`DirectDrawDrivers` key shows in its logs.

## Running

Build `hwkey.exe` with `build.cmd` in a Visual Studio x86 command prompt,
then run:

```sh
rust-dos-lock shared --name guest-probe-hwkey -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put hwkey.exe='C:\PRB\HWKEY.EXE' \
    --run 'C:\PRB\HWKEY.EXE' --log 'C:\PRB\HWKEY.TXT' --done done \
    --out fixtures/probe-hardware-key/results-win98se-86box.txt
```

For the planted runs, give another `--out` and add these. `AUTOEXEC.BAT`
puts the file into the registry with real-mode REGEDIT:

```sh
    --put fixtures/probe-hardware-key/plant.reg='C:\PRB\PLANT.REG' \
    --put fixtures/probe-hardware-key/autoexec.bat='C:\AUTOEXEC.BAT' \
    --set Machine.cpu_family=pentium2_klamath \
    --set Machine.cpu_speed=233333333 --set Machine.cpu_multi=3.5
```

Without the three settings the processor is the Deschutes, which
`plant-vendor.reg` was run on. For the runs with the key deleted, put
`delete.reg` at `C:\PRB\PLANT.REG` instead, with the same processor, with
none, or with `celeron_mendocino`, 333333333 and 5. The two Deschutes
runs of these also take a file at `C:\PRB\STILL.TXT`. The batch file
renames the file, so a second start doesn't delete the key again: keep
the disk with `--keep` and run the probe on it once more.

The LS-486E runs take a folder with that machine and Windows 98 SE
installed on it (`86box.cfg`, `nvr` and the image). Put the two files in
a copy of the folder first, then run the probe on it:

```sh
python tools/fat_image.py m486/w98se-486.img put \
    fixtures/probe-hardware-key/delete.reg 'C:\PRB\PLANT.REG'
python tools/fat_image.py m486/w98se-486.img put \
    fixtures/probe-hardware-key/autoexec.bat 'C:\AUTOEXEC.BAT'
PROBE_LOG='PRB\HWKEY.TXT' rust-dos-lock shared --name guest-probe-hwkey -- \
    python fixtures/probe-gdi-upload/run_board.py hwkey m486 HWKEY.EXE 0 \
    Machine.cpu_family=am5x86 Machine.cpu_speed=133333333 \
    Machine.cpu_multi=4
```

Without the last three settings the processor is the folder's 486DX2.
`run_board.py` writes the log to `fixtures/probe-gdi-upload/results/`.

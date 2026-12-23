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
- the keys and values under `HKLM\Hardware`, in the order they come.

## Results on Windows 98 SE

Windows 98 SE 4.10.2222 A with DirectX 6.1a in 86Box 6.0 (build 9001), on
the standard machine of `tools/guest_probe.py`.

| File | Processor | Before Windows started |
|---|---|---|
| `results-win98se-86box.txt` | Pentium II (Deschutes), 350 MHz | nothing changed |
| `results-win98se-86box-planted.txt` | Pentium II (Klamath), 233 MHz | `plant.reg` put into the registry |
| `results-win98se-86box-deleted.txt` | Celeron (Mendocino), 333 MHz | `delete.reg` deleted the key |

- The key is there on the installed system, with `VendorIdentifier`,
  `Identifier` ("Pentium(r) II Processor") and `Update Status`. It has no
  `~MHz`, and its enumeration ends with 259.
- With other values planted, Windows writes `VendorIdentifier` and
  `Update Status` again. It keeps `Identifier` and the value it doesn't
  know, so the key is kept on disk.
- With the key deleted, Windows makes it again with `VendorIdentifier`
  alone. A Klamath Pentium II gave the same as the Celeron.
- The path opens with one backslash at its end. With two, the call
  returns 1010, and with one at the start 2. The built-in Windows opens
  the key with two at the end as well, which #5062's fix leaves as it is.
- A null key gives 1010 (`ERROR_BADKEY`) for every index.

The probe doesn't show what writes `Identifier`, or the name it gives
other processors.

The image had Voodoo2 drivers installed before, whose
`DirectDrawDrivers` key shows in the logs.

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

For the planted run, add these. `AUTOEXEC.BAT` puts the file into the
registry with real-mode REGEDIT:

```sh
    --put fixtures/probe-hardware-key/plant.reg='C:\PRB\PLANT.REG' \
    --put fixtures/probe-hardware-key/autoexec.bat='C:\AUTOEXEC.BAT' \
    --set Machine.cpu_family=pentium2_klamath \
    --set Machine.cpu_speed=233333333 --set Machine.cpu_multi=3.5
```

For the run with the key deleted, put `delete.reg` at `C:\PRB\PLANT.REG`
instead, with `celeron_mendocino`, 333333333 and 5.

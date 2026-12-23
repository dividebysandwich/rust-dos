# Impossible Creatures' configuration tool and the saved renderer

Whether ICConfig.exe ends with a page fault on a real Windows 98 too
once the renderer has been changed in the game's options (#5066). It does, so the fault is
the program's own, and `icconfig-renderer-name` in `src/game_fixes.rs`
patches the program as it loads.

`icdbg.c` runs ICConfig.exe as its debugger, four times, each with
another `local.ini`:

1. none;
2. one with the first renderer of the tool's list, as the tool spells it;
3. the same in lower case, as the game writes it;
4. the file that the game itself wrote, on a PC whose card has hardware
   transform and lighting: `screendevice=dx8 : hardware tnl`.

It stops the program at 401F48h, after the search for the name in the
list, and logs the name, whether the search found it, and the start and
end of the modes that the program goes on with. It also logs every
exception, the window's title and the renderers shown in it.

## Results

`results-win98se-dx9c-86box.txt`: Windows 98 SE with DirectX 9.0c in
86Box 6.0, build 9001, with a 3dfx Voodoo3 3000 PCI and 3dfx's driver
1.07.00. This card's only renderer is "Dx8 : Software TnL".

- Runs 1 and 2: the window opens, with the renderer chosen.
- Run 3: the search doesn't find `dx8 : software tnl`. The program takes
  the entry after the list's last one, reads its modes from 10h to 3 and
  ends with a page fault at 401F54h.
- Run 4: the same for a renderer that this card doesn't have.

Exception 406D1388h is how a Visual C++ program names a thread for its
debugger. It is not an error.

## Running it

The ViRGE of the usual images won't do: it has no Direct3D 8 device, and
ICConfig.exe stops at "No valid renderer was detected".

Build `icdbg.exe` and `setup.exe` with `build.cmd`, and run them with
`tools/guest_probe.py --kind windows` on an image of Windows 98 SE with
DirectX 9.0c, with `--set Video.gfxcard=voodoo3_3k_pci`. It changes a
copy of the image. Put these into it with `--put`:

- 3dfx's driver files (`driver9x` in the 1.07.00 package) in
  `C:\WINDOWS\SYSTEM`, `glide2x.ovl` in `C:\WINDOWS`, and `Voodoo3.inf`
  as `C:\WINDOWS\INF\VOODOO3.INF` without its `CopyFiles`, `Reboot` and
  `CatalogFile` lines. With them Windows asks for the driver's disk;
- `setup.exe`, `plant.reg` and `icdbg.exe` in `C:\PRB`, and
  `autoexec.bat` in `C:\`. The batch file adds `setup.exe` to
  `RunServices`, and that answers the dialogs for the new card and its
  monitor, with the restart they ask for;
- in `C:\PRB\IC`, from the game's folder: `ICConfig.exe`, `ic.ini`, the
  DLLs that it loads (`Debug`, `Filesystem`, `Localizer`, `Lua`,
  `MathBox`, `Memory`, `Platform`, `SeMiles`, `spDx8`, `Util`, `ZLib`,
  `mss32`, `mfc70`, `msvcp70` and `msvcr70`), `Profiles\Profile1`, and
  the game's `local.ini` as `GAME.INI`. `guest_probe.py` writes only 8.3
  names: put `Filesystem.dll` in as `FILESYS.DLL`, `Localizer.dll` as
  `LOCALIZE.DLL` and `playercfg.lua` as `PLAYERCF.LUA`. `icdbg.exe`
  copies them to their own names.

Start it with `--run C:\PRB\ICDBG.EXE --log C:\PRB\ICDBG.TXT --done
done --timeout 540`.

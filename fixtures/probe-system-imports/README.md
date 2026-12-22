# What Windows 98 SE's own DLLs import

What `src/win32/system_imports.rs` rests on: the DLLs that Windows 98
SE's own DLLs import, as their import tables list them, and what
loading QUARTZ.DLL brings into a process in each way a program loads
it.

`imptab.c` reads the import table of each DLL in the system directory
that `system_imports.rs` has a row for, plus KERNEL32.DLL and
IMM32.DLL, from the file, and lists the DLLs it names in table order.
It notes a DLL that also has delay-load imports, which Windows loads
only when the DLL first calls one. It then starts itself again for
each of these, and lists the modules (Toolhelp32) the new process
gained:

- `plain`: LoadLibraryA("QUARTZ.DLL"), then FreeLibrary, and the
  modules still there after it;
- `data`: LoadLibraryExA with LOAD_LIBRARY_AS_DATAFILE;
- `noresolve`: LoadLibraryExA with DONT_RESOLVE_DLL_REFERENCES;
- `com`: CoCreateInstance of DirectShow's filter graph;
- `crtnoresolve`: the program sets an unhandled exception filter and
  loads MSVCRT.DLL with DONT_RESOLVE_DLL_REFERENCES, and reads back the
  filter in place;
- `dataplain`: LoadLibraryExA("QUARTZ.DLL") with
  LOAD_LIBRARY_AS_DATAFILE, then LoadLibraryA("QUARTZ.DLL");
- `exeplain` and `exenoresolve`: LoadLibraryExA of the Windows
  folder's NOTEPAD.EXE, without and with DONT_RESOLVE_DLL_REFERENCES;
- `dataproc`: LoadLibraryExA("QUARTZ.DLL") with
  LOAD_LIBRARY_AS_DATAFILE, then GetProcAddress on the handle and on
  the handle without its low bit, FindResource of its version resource,
  and FreeLibrary.

It appends to `C:\IMPTAB\IMPTAB.TXT` as it goes.

Build it with MinGW:

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows imptab.c -o IMPTAB.EXE \
    -lkernel32 -luser32
```

## The run

`results-win98se-86box.txt`: Windows 98 SE with DirectX 9.0c in 86Box,
on `tools/guest_probe.py`'s standard machine:

```sh
python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put 'IMPTAB.EXE=C:\IMPTAB\IMPTAB.EXE' --run 'C:\IMPTAB\IMPTAB.EXE' \
    --log 'C:\IMPTAB\IMPTAB.TXT' --done done --settle 90 \
    --out fixtures/probe-system-imports/results-win98se-86box.txt
```

## Results

- Every row of `system_imports.rs` names the DLLs, in the order, that
  the probe read from that DLL's import table. KERNEL32.DLL and
  IMM32.DLL import nothing.
- LoadLibrary("QUARTZ.DLL") brings RPCRT4.DLL, WINMM.DLL, OLEAUT32.DLL,
  OLE32.DLL and MSVCRT.DLL, and FreeLibrary takes them all away again.
- Loaded as data, QUARTZ.DLL brings nothing, and GetModuleHandle
  doesn't find it: LoadLibraryExA returns an address with its low bit
  set (82B8E001 in one run, 82B8F001 in another).
- With DONT_RESOLVE_DLL_REFERENCES, Windows 98 SE loads QUARTZ.DLL as
  without it: the same DLLs come with it. MSVCRT.DLL loaded with the
  flag runs its entry point, which puts MSVCRT's filter (7800B322) in
  place of the program's.
- CoCreateInstance of the filter graph brings QUARTZ.DLL and the same
  imports (OLE32.DLL was there already, as the program loaded it to
  call CoCreateInstance).
- LoadLibrary("QUARTZ.DLL") after a data load of it brings QUARTZ.DLL
  and the same imports, as if the data load hadn't been.
- NOTEPAD.EXE brings COMDLG32.DLL, SHELL32.DLL, COMCTL32.DLL and
  SHLWAPI.DLL with DONT_RESOLVE_DLL_REFERENCES as without it, so
  Windows 98 SE ignores the flag for a program file too.
- GetProcAddress on a data load's handle fails with
  ERROR_INVALID_HANDLE (6), also with the handle's low bit cleared.
  FindResource on the handle finds the version resource, and
  FreeLibrary of it succeeds and leaves nothing behind.

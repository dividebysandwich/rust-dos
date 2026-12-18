# SHGetFolderPathA of Windows 98 SE's SHFOLDER.DLL and of a newer one

This probe was for Fur Fighters, whose setup installs Windows Installer
1.2 (`INSTMSIA.EXE`). It puts SHFOLDER.DLL 5.0.2919.200 in the system
folder in place of Windows 98 SE's 5.00.2614.3500. The game's install
then asks SHGetFolderPathA for CSIDL_ADMINTOOLS (30h) with
CSIDL_FLAG_CREATE, and stopped with Internal Error 2103 on the built-in
Windows, whose SHFOLDER answered E_INVALIDARG (#4484).

`shfp.c` calls SHGetFolderPathA(NULL, csidl, NULL, 0, buffer) for
CSIDLs 05h, 1Ah, 1Ch and 23h to 31h, first without and then with
CSIDL_FLAG_CREATE (8000h), and logs the result, the path and the
path's attributes afterwards. Then it logs SHELL32's
SHGetSpecialFolderLocation and SHGetSpecialFolderPathA for the same
CSIDLs, and the values of the Shell Folders and User Shell Folders keys
under HKEY_CURRENT_USER and HKEY_LOCAL_MACHINE. Started without
arguments, it starts itself again with `new`, which does this with
`C:\SHFP\NEW\SHFOLDER.DLL` loaded by its path, waits for it, and then
does it with the system's SHFOLDER.DLL. It appends to
`C:\SHFP\SHFP.TXT` and shuts Windows down.

Build it with MinGW (WSL's was used):

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows shfp.c -o SHFP.EXE \
    -lkernel32 -luser32 -ladvapi32
```

`C:\SHFP\NEW\SHFOLDER.DLL` is the file Windows Installer 1.2's
`INSTMSIA.EXE` left in `C:\WINDOWS\SYSTEM` (version 5.0.2919.200,
taken from Fur Fighters' install on the built-in Windows). Microsoft's
file isn't in the repository.

## The runs

`results-win98se-86box.txt` is Windows 98 SE's log (GetVersion
C0000A04), in 86Box on `tools/guest_probe.py`'s standard machine,
started with

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'SHFP.EXE=C:\SHFP\SHFP.EXE' \
    --put 'SHFOLDER.DLL=C:\SHFP\NEW\SHFOLDER.DLL' \
    --run 'C:\SHFP\SHFP.EXE' --log 'C:\SHFP\SHFP.TXT' --done done \
    --out fixtures/probe-shfolder-versions/results-win98se-86box.txt \
    --rust-dos RUST_DOS --windows-version 98se \
    --rust-dos-out fixtures/probe-shfolder-versions/results-rust-dos-main.txt
```

`results-rust-dos-main.txt` is the built-in Windows of main
(5a8e47949) in the same run. There the `new` part runs Microsoft's
file, loaded by its path, and the `system` part the built-in SHFOLDER.

## Results

Windows 98 SE's own SHFOLDER.DLL (`system`) gives E_INVALIDARG and an
empty path for 2Bh, 2Fh, 30h and 31h, with or without
CSIDL_FLAG_CREATE. The built-in one does the same.

The newer one (`new`) answers three of them:

- 2Bh, Common Files: S_OK and `C:\Program Files\Common Files`, with or
  without CSIDL_FLAG_CREATE.
- 2Fh, Common Administrative Tools: S_FALSE and an empty path while
  the folder isn't there. With CSIDL_FLAG_CREATE, S_OK and
  `C:\WINDOWS\All Users\Start Menu\Programs\Administrative Tools`,
  which it makes and writes to HKEY_LOCAL_MACHINE's Shell Folders as
  "Common Administrative Tools".
- 30h, Administrative Tools: the same with
  `C:\WINDOWS\Start Menu\Programs\Administrative Tools`, written to
  HKEY_CURRENT_USER's Shell Folders as "Administrative Tools".

It answers the others as Windows 98 SE's own does. 31h stays
E_INVALIDARG.

On the built-in Windows of main, the newer file makes Common
Administrative Tools in `C:\WINDOWS\Start Menu\Programs`: the built-in
registry has no "Common Programs" value in HKEY_LOCAL_MACHINE's Shell
Folders, which Windows 98 SE has as `C:\WINDOWS\All
Users\Start Menu\Programs`.

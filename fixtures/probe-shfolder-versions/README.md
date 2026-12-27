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

On the built-in Windows of main, the newer file, loaded by its path,
makes Common Administrative Tools in `C:\WINDOWS\Start Menu\Programs`,
where Windows 98 SE gets the All Users folder.

## The second probe

`shfp2.c` asks the newer DLL what the first left open: CSIDLs 00h to
3Bh without CSIDL_FLAG_CREATE; 2Bh, 2Fh and 30h again once their
folders and values are there, and 30h after its folder is removed;
30h with Shell Folders' value pointing elsewhere and User Shell
Folders' value set to `%windir%\ADMY` (REG_EXPAND_SZ), to "" and to
"ADMZ"; 2Fh with HKEY_LOCAL_MACHINE's Common Programs moved; 2Bh with
CommonFilesDir moved and removed; SHGetFolderPathW, dwFlags 1 and a
token of 1. A copy of it beside the newer DLL, started from another
current directory, loads SHFOLDER.DLL by its bare name and logs the
file it got. Its comment lists the cases. It is built as `shfp.c` is,
with `-ladvapi32`, and run with `SHFP2.EXE` at `C:\SHFP\SHFP2.EXE` and
`C:\SHFP\BES\SHFP2.EXE`, the newer DLL at `C:\SHFP\NEW\SHFOLDER.DLL`
and `C:\SHFP\BES\SHFOLDER.DLL`, and the log `C:\SHFP\SHFP2.TXT`.
`results2-win98se-86box.txt` is Windows 98 SE's log and
`results2-rust-dos-main.txt` main's, which runs Microsoft's file.

What the newer DLL does on Windows 98 SE:

- LoadLibraryA("SHFOLDER.DLL") from a program beside a copy of it
  loads that copy, ahead of the system folder's.
- It answers the shell's folders below 1Ch and 20h to 22h with the
  shell's paths, 24h to 26h, and the table's folders; where the first
  probe asked Windows 98 SE's own DLL the same CSIDLs, the answers are
  the same. It answers 2Bh, 2Fh and 30h besides. 31h and up fail with
  E_INVALIDARG.
- 2Fh and 30h without the flag give S_FALSE while the folder isn't
  there, also once their value is in Shell Folders, and S_OK once it
  is. With the flag they are made again. Shell Folders' value is only
  written: one pointing elsewhere is replaced. User Shell Folders'
  value is read, with REG_EXPAND_SZ expanded; "" and a path without a
  drive give 80070003.
- 2Fh stays in All Users' Start Menu when Shell Folders' Common
  Programs value moves. That value is only where the shell writes the
  folder it found, so this doesn't show where 2Fh comes from: the third
  probe does.
- 2Bh is CommonFilesDir, S_OK even when that folder isn't there, and
  isn't made with the flag. Without CommonFilesDir it is S_FALSE with
  an empty path.
- SHGetFolderPathW answers as the A function does. dwFlags 1 and a
  token of 1 are taken.

## The third probe

`shfp3.c` asks both DLLs for 05h, 1Ah, 1Ch, 24h, 26h, 2Bh and 30h with a
token of 1 and of FFFFFFFF and with dwFlags 1, 2 and FFFFFFFF; moves
User Shell Folders' Programs (HKEY_CURRENT_USER) and Common Programs
(HKEY_LOCAL_MACHINE) and asks SHELL32 for 02h and 17h and the newer DLL
for 802Fh and 8030h; and asks the newer DLL for 30h with dwFlags 0 and
1 while User Shell Folders' Administrative Tools points elsewhere. Its
comment lists the cases. It is built as `shfp2.c` is and run with the
newer DLL at `C:\SHFP\NEW\SHFOLDER.DLL`, the program at
`C:\SHFP\SHFP3.EXE` and the log `C:\SHFP\SHFP3.TXT`.
`results3-win98se-86box.txt` is Windows 98 SE's log and
`results3-rust-dos-main.txt` main's, which loads Microsoft's files by
their paths as the pull request does too. Main's SHELL32 gives 17h as
the user's Programs (#4488), and Microsoft's newer DLL makes 802Fh
inside it.

- Windows 98 SE's own DLL gives E_INVALIDARG and an empty path for
  every nonzero token and dwFlags asked.
- The newer DLL answers each of those as it does with 0 and 0. With
  dwFlags 1 (SHGFP_TYPE_DEFAULT) it still gives User Shell Folders'
  path.
- SHELL32 gives 17h at the moved Common Programs, and the newer DLL
  makes 802Fh inside it, as `C:\CPRG2\Administrative Tools`, and
  writes that to Shell Folders. SHELL32 kept 02h where it was, and
  8030h stayed inside it.

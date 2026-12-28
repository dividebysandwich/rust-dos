# CreateDirectoryExA, CreateDirectoryA and _mkdir on Windows 98 SE

What CreateDirectoryExA copies from its template, and which error the
calls give for a name that they refuse. Blade Runner (1997) makes its
folder for saved games with CreateDirectoryExA the first time that the
player saves.

`results-win98se.txt` is `cdex.c`'s log from Windows 98 SE in 86Box. The
last error is set to 1234h (4660) before each call. "1" is a pointer that
can't be read, and T, TR, TH, TS, TA and TALL are directories without an
attribute, read-only, hidden, system, archive, and with all four.

- **The template** can be a directory or a file. The new directory takes
  its read-only, hidden, system and archive attributes, and nothing that
  is in it. The last error stays as it was.
- **The order of the checks:** first the pointers (87 for a name that is
  NULL or can't be read, or security attributes that can't), then the
  template, then the new name.
- **A template that isn't there** gives 2, or 3 if its folder isn't there
  either. One with a wildcard gives 2, and so does one whose last part has
  a quote or a second colon, or is a device in a folder that is there. A
  path of 260 characters or more gives 206.
- **The new name's errors** are the same in both calls: 183 for one that
  exists, a drive's root included, 3 for a wildcard, a quote, a second
  colon or a missing folder or drive, 5 for a device in a folder that is
  there (`NUL`, `NUL.TXT` or `NUL\` alike) and 112 on a CD.
- **206 comes first** for a new directory whose full path has more than 246
  characters, without a backslash at its end: before a bad character, a
  missing folder and a missing drive.
- **161** is for an empty name, one with a `|`, `<`, `>` or a control
  character, a drive that is no letter, and a server's name alone, as new
  name or template. A path on a server gives 5 on this machine, which has
  no network. `LPT4` gives 3.
- **Dots and spaces:** a last part of only spaces, or of spaces and then a
  dot, is the folder it is in. `...` is two folders up from there and
  `....` three. Dots and then a space give 5. TH is hidden and the
  folders U and V in it aren't, so the attributes show which folder it is.
- **A CD's** root and folders give no attributes, and its files
  read-only.
- **A read-only directory** still takes new files.
- **msvcrt's _mkdir** gives CreateDirectoryA's errors, with errno 17 for
  183, 2 for 3, 161 and 206, 13 for 5, 28 for 112 and 22 for 87.
- **CreateDirectoryExW** isn't implemented there (120).

Windows 95 wasn't measured, nor were a machine with a network,
write-protected floppies, and a name or a security structure of which
only a part can be read. A folder of the host keeps only the read-only
attribute, and on Linux and macOS none.

The test `win32_create_directory_tests` replays the calls of the log, but
for CreateDirectoryExW's and the CD's. It runs on a folder of the host, so
unit tests in `src/win32/kernel32/path.rs` check the other attributes on a
disk image, and a CD.

## Running it

Use an x86 Visual Studio developer prompt in an empty private folder.
`$root` is the checkout, `$image` a Windows 98 SE image, `$box` 86Box's
executable, `$work` a new folder and `$cd` a CD's image with a folder and a
file in its root.

```powershell
rust-dos-lock shared --name cdex-build -- cmd.exe /c "$root/fixtures/probe-create-directory-ex/build.cmd"
rust-dos-lock shared --name cdex -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "cdex.exe=C:\CDEX.EXE" --run 'C:\CDEX.EXE' --log 'C:\CDX.TXT' --done done --cd $cd --work $work --out results-win98se.txt
```

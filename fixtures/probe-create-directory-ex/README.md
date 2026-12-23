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
  either. An empty name, or one with a `|` or `<`, gives 161. One with a
  wildcard, a quote or a second colon gives 2, and so does a device.
- **The new name's errors** are the same in both calls: 183 for one that
  exists, a drive's root included, 161 for an empty name or one with a `|`
  or `<`, 3 for a wildcard, a quote, a second colon or a missing folder or
  drive, 5 for a device and 206 for a path of 300 characters.
- **A name of dots or of spaces** is the folder it is in: 183 as a new
  name, and a template that works. One of dots and a space gives 5.
- **A read-only directory** still takes new files.
- **msvcrt's _mkdir** gives CreateDirectoryA's errors, with errno 17 for
  183, 2 for 3 and 161, 13 for 5 and 22 for 87.
- **CreateDirectoryExW** isn't implemented there (120).

rust-dos treats `>` as `<`, and any name of 260 characters or more as too
long, which weren't measured. Windows 95 wasn't measured either, nor were
network paths and names on a read-only disk. A folder of the host keeps
only the read-only attribute, and on Linux and macOS none.

The test `win32_create_directory_tests` replays the calls of the log, but
for CreateDirectoryExW's. It runs on a folder of the host, so a unit test
in `src/win32/kernel32/path.rs` checks the other attributes on a disk
image.

## Running it

Use an x86 Visual Studio developer prompt in an empty private folder.
`$root` is the checkout, `$image` a Windows 98 SE image, `$box` 86Box's
executable and `$work` a new folder.

```powershell
rust-dos-lock shared --name cdex-build -- cmd.exe /c "$root/fixtures/probe-create-directory-ex/build.cmd"
rust-dos-lock shared --name cdex -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "cdex.exe=C:\CDEX.EXE" --run 'C:\CDEX.EXE' --log 'C:\CDX.TXT' --done done --work $work --out results-win98se.txt
```

# KERNEL32's path calls on Windows 98 SE: wildcards and `..`

`win98-path-wildcards.c` gives 37 paths to the KERNEL32 calls that take
one: file and directory calls, change notifications, full, short and
long names, the search and the current directory. Some have a wildcard
or another character that no name has, in a part that `..` takes out
again or in one that stays. `win98-path-wildcards.txt` is what Windows 98
SE gave, in 86Box. Each line has the call, the path, the result and the
last error (it was 1234h before each call), then what the call gave or
the attributes of what it was to make or remove.

- `..` takes a part with a wildcard out first, so
  `C:\WP\*.*\..\DIR` is `C:\WP\DIR` for every call but
  GetFileAttributesExA, which gives ERROR_INVALID_NAME (123), and
  GetShortPathNameA and GetLongPathNameA, which look each part up.
- A wildcard that stays is a file that isn't there (2). It is a path
  that isn't there (3) for CreateDirectoryA, RemoveDirectoryA and
  FindFirstFileA with one in a directory's name.
- `|`, `<`, `>` and control characters give ERROR_BAD_PATHNAME (161)
  in any part, taken out or not, and before a missing drive's error.
- FindFirstChangeNotificationA gives 2 for a directory that isn't there,
  also when the one it would be in isn't. Without the drive it gives 5,
  or 2 if a wildcard stays.

`win32_path_wildcard_tests.rs` replays every line but the ones that name
`BOOTLOG.TXT`, which is the first file in the probe machine's C:\. It
doesn't compare three things:

- the last error after a call that worked: Windows leaves 161 there after
  a short or long name, and 0 after CopyFileA;
- a second backslash, which Windows keeps in a full path;
- the archive bit of a file it made.

Windows 95 wasn't measured.

To build the probe, in an x86 developer command prompt:

```
cl /Od /GS- win98-path-wildcards.c /Fewild.exe /link /NODEFAULTLIB ^
    /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib
python fixtures/probe-kernel32-win98/subsys.py wild.exe
```

The one that ran has the SHA-256
30ff8a9acff27d6e2f3d9e8c427ff960d9df03f1a62bde7746ea4144dd13fb32.
To run it, with the disk and 86Box that `tools/guest_probe.py` takes:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put wild.exe='C:\PRB\WILD.EXE' --run 'C:\PRB\WILD.EXE' \
    --log 'C:\PRB\WILD.TXT' --done done
```

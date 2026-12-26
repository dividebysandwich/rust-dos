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
  that isn't there (3) for CreateDirectoryA, the new directory of
  CreateDirectoryExA, RemoveDirectoryA and FindFirstFileA with one in a
  directory's name. GetFullPathNameA and OpenFile with OF_PARSE keep it
  in the path they give.
- `|`, `<`, `>` and control characters give ERROR_BAD_PATHNAME (161)
  in any part, taken out or not, and before a missing drive's error.
- GetShortPathNameA and GetLongPathNameA stop at the first part that
  fails: a missing folder (2) or drive (3) before a bad character gives
  its own error. A wildcard is the first name that matches it, or 2.
- FindFirstChangeNotificationA gives 2 for a directory that isn't there,
  also when the one it would be in isn't. Without the drive it gives 5,
  or 2 if a wildcard stays.

`win32_path_wildcard_tests.rs` replays every line but the ones that name
`BOOTLOG.TXT`, which is the first file in the probe machine's C:\. It
compares whether each call worked, the error of one that failed, and the
path, name or attributes the line ends with. OpenFile's path is the
OFSTRUCT's, which stays empty when the call fails. It doesn't compare:

- the last error after a call that worked: Windows leaves 161 there after
  a short or long name, and 0 after CopyFileA;
- a second backslash, which Windows keeps in a full path, and so the
  length that a call returns for a path;
- the archive bit, which every file in a folder of the host has here;
- the attributes that GetFileAttributesExA gives.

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
    --log 'C:\WILD.TXT' --done done
```

## `win98-path-more.c`

It asks what the first probe leaves open, on the same Windows, and
`win98-path-more.txt` is its log. It is built in the same way and runs with

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put more.exe='C:\PRB\MORE.EXE' --run 'C:\PRB\MORE.EXE' \
    --log 'C:\MORE.TXT' --done done
```

The one that ran has the SHA-256
d6aa91a9b56d49a967ab19d13fe6db8c0d529573354d8859ccd4c441e884bb39.

- CopyFileA checks both names for a bad character first (161), then the
  file to copy, then the new name. MoveFileA checks the name to move
  first, and gives 2 or 3 for one that isn't there whatever the new name
  has in it.
- GetFileAttributesExA gives 123 for a wildcard anywhere, also with a bad
  character in the path. The other calls give 161 then.
- `...` goes no higher than the root. GetShortPathNameA and
  GetLongPathNameA take it and keep it in what they give.
- An empty name gives 161 from every call, but 2 from SearchPathA with a
  folder to look in. MoveFileA looks for the file to move first, whatever is
  wrong with the new name. With an empty one, the log shows that only for a
  file whose folder isn't there.
- SetCurrentDirectoryA gives 267 for a file. CreateProcessA gives 161 for
  an empty folder to start in, and 267 for one that isn't there.
- SearchPathA finds folders as well as files.
- SearchPathA gives 3 for a relative name in a folder that isn't there and
  2 for one that isn't in its folder, as for full paths.
- FindFirstChangeNotificationA gives 5 for a missing drive's root, 53 for a
  network path, and 161 for two backslashes with nothing or only a server's
  name after them.
- OpenFile leaves its OFSTRUCT as it was when it fails, but for nErrCode,
  which gets the error.
- LB_DIR and CB_DIR with a mask that finds nothing, an empty one included,
  list the drives if they were asked for, whatever is wrong with the mask or
  its folder. Without DDL_DRIVES they give LB_ERR and CB_ERR.

The same test replays the lines about one call and its paths. OpenFile's
structure, the list boxes and the programs that CreateProcessA starts
aren't in it. Nor are the lines about `MISSING` with an empty new name, or
for SearchPathA in `C:\WP\DIR`: OF_CREATE had made that file by then. NULL
for a new name isn't in the probe: it ended there.

# IMAGEHLP's SearchTreeForFile

`tree.c` makes a folder tree in `C:\PRB` and looks for files in it with
SearchTreeForFile: which part of the name counts, what matches, the order
of the search, the path in the buffer, the last error, null arguments and
deep trees. It writes `C:\PRB\TREE.TXT`. Calls that may fault run in a
child process.

Build it with MinGW-w64:

```sh
i686-w64-mingw32-gcc -O1 -Wall -mwindows -o tree.exe tree.c
```

- `results-win98se-86box.txt`: Windows 98 SE in 86Box
  (`tools/guest_probe.py`).
- `results-rust-dos.txt`: the built-in Windows.

What Windows 98 SE does:

- Only what follows the last `\`, `/` or `:` of the name counts. It is
  compared with the files' long names, without the case of `A` to `Z`.
  Wildcards, short names and folders match nothing; hidden and system
  files do.
- The folders are searched in the order of their entries, each subfolder
  where it comes, so a file in an earlier subfolder is found before one
  that comes later in the folder itself.
- The path is the root as it was given, a `\` unless it is empty or ends
  in one, and the long names.
- Nothing found gives FALSE, leaves the buffer, and sets error 18. A root
  that isn't there or is a file sets error 3, also for an empty name. Only
  a file that is found is written to the buffer, so a null one faults then.
  A file found leaves the last error of the searches before it: 18 once a
  whole subfolder was searched.
- Folders more than 31 deep make IMAGEHLP fault.

Where the built-in Windows differs:

- It goes on searching folders more than 31 deep. Paths that don't fit in
  MAX_PATH (260) bytes are skipped.
- Its log is from a C: in a host folder, whose entries come sorted by name.
  Windows' come in the order they have in the FAT directory. So where a
  name is there several times another file is found first (`Alpha` comes
  before `Zeta`), and the last error of a file that is found can be the
  other of the two, 18 or the one from before the call.

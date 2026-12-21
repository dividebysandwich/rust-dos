# Long names of the files the browser page copies to C:

For #4890: whether a Windows program run on the built-in Windows in the
browser version sees the long names of the files that a `?zip=` archive
puts on C:.

- `lsnames.c` is a Win32 console program that shows a directory's own
  long name and DOS name (FindFirstFileA's `cFileName` and
  `cAlternateFileName`), then those of what it holds, two directories
  deep. It has no C runtime, since MinGW-w64's start-up code uses CMOV,
  which the page's 486 doesn't have. Build it with the MinGW-w64 in
  WSL Ubuntu (the command is at the top of the file).
- `make_zip.py` makes the archive: a directory `Long Names Test` with
  `Read me first.txt`, `Saved Games` and two saves in it, `readme.txt`,
  and `GO.BAT` and `LSNAMES.EXE`, whose upper-case DOS names need no
  long name. `GO.BAT` runs `LSNAMES C:\LONGNA~1`.

      python make_zip.py lsnames.exe lnt.zip

- `shoot.mjs` opens a page in headless Chrome through the DevTools
  protocol, waits, and saves a screenshot (Node 22 or later).

To repeat it, build web/www of each commit with `web/build.sh`, put
`lnt.zip` beside its `index.html`, serve the directory on a free port
(`python -m http.server 0 --bind 127.0.0.1 -d DIR`), and run

    node shoot.mjs CHROME \
        "http://127.0.0.1:PORT/?persist=0&zip=lnt.zip&run=cd%20LONGNA~1&run=GO" \
        60 shot.png

## Results

On main (cb5ee8d0f), every name is a DOS name and `cAlternateFileName`
is empty:

    LONGNA~1\  []
      README~1.TXT  []
      SAVEDG~1\  []
        SLOTON~1.SAV  []
        SLOTTW~1.SAV  []
      README.TXT  []
      GO.BAT  []
      LSNAMES.EXE  []

With #4903 (800fe1e23), the archive's names are the long names, and the DOS names
are the same as on main:

    Long Names Test\  [LONGNA~1]
      Read me first.txt  [README~1.TXT]
      Saved Games\  [SAVEDG~1]
        Slot one.sav  [SLOTON~1.SAV]
        Slot two.sav  [SLOTTW~1.SAV]
      readme.txt  [README.TXT]
      GO.BAT  []
      LSNAMES.EXE  []

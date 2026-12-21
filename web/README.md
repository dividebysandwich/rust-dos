# Rust-DOS in the browser

The browser version of Rust-DOS is a static site: the page, its scripts
and the emulator as a WebAssembly module. Releases include it as
`rust-dos-<version>-web.zip`. Unpack it into any directory a web server
serves (Apache, nginx, Caddy, `python3 -m http.server`) and open that
directory's address. The server needs no set-up beyond serving `.wasm`
files as `application/wasm`. [docs/building.md](../docs/building.md#the-browser-version)
says how to build the site from source.

This page says where the browser version keeps its files, how a server
hands it games, and what it can't do that the program can. The page's
buttons and parameters are listed in
[REFERENCE.md](../REFERENCE.md#running-in-a-browser).

## Where everything is kept

Nothing is written to the web server, and nothing is written to a file
you can open on your computer. Everything the page keeps is in the
browser's storage for the site, inside the browser profile:

| What | Where |
| --- | --- |
| C:, as a hard disk image | IndexedDB, database `rust-dos` |
| Save states | IndexedDB, the same database |
| `rust-dos.conf` (*Settings* and *Config file*) | Local storage, `rust-dos.conf` |
| Game profiles | Local storage, `rust-dos.games` |
| The size picked for C:, sound on or off | Local storage |

The browser keeps this storage separately for each site, and a site is
its scheme, host name and port. The same page opened from
`http://localhost:8000/` and from `https://example.com/dos/` has two
separate C: drives and two sets of settings. Pages at different paths
on the same host share one, since the path isn't part of the site.

Each browser, and each browser profile, has its own storage too, and a
private window starts with none and throws it away when it closes.
Clearing the site's data or cookies in the browser deletes C:, the save
states and the settings.

### C:

C: is a hard disk image, 250 MB unless you pick another size. Changes to
it are saved every two seconds, so the last moments of writing can be
lost if the tab is closed straight after them. Games save to C: as they
do on a real PC, so their saved games are kept with it.

Once files are put on C:, the page asks the browser to keep its storage
even when the disk runs short of room. Some browsers ask you first. If
the browser doesn't agree, it may clear the storage of sites you haven't
used for a while when the disk fills up.

`?persist=0` in the page address keeps C: in memory only. It starts
empty and is gone when the page closes, and save states aren't kept
either. The page does the same by itself when the browser gives it no
storage, and says so above the first prompt.

### Backing up C:

*Drives* has a *Download* button for C:, which saves its image as
`rust-dos-C.img`. To get files back from a downloaded image, insert it in
*Drives* (it goes in the first free drive letter, D: or later) and copy
the files to C: with `COPY` or `XCOPY`. An image can't replace C:
itself.

*Erase C:* in *Drives* starts over with an empty C: of 250 MB, 500 MB or
1 GB, and restarts the machine. It keeps the settings and the save
states.

### Sizes

The largest C: the page makes is 1 GB. The emulator holds the whole of
C: in its memory, as it does each disk or CD image you insert, and a
WebAssembly module has 4 GB of memory at most, for the emulated PC's
memory and everything else too, and a browser may give it less. The
browser's storage limit applies to C: as well; it depends on the browser
and on the free space on your disk.

### Inserted images

Floppy, hard disk and CD images dropped on the page or picked in
*Drives* are read from your computer into the emulator's memory. Writes
to them stay in memory: the browser doesn't keep them, and they are
lost when you eject the image or the page closes or reloads. Use the
image's *Download* button in *Drives* to keep a changed image. Only C:
is kept by the browser.

## Handing games to the page

### `?zip=`

`?zip=URL` makes the page download a `.zip` archive and copy its files
to C: before DOS starts. The browser fetches it, as it fetches anything
else on the page:

* A relative URL is resolved against the page's address. With the page
  at `https://example.com/dos/`, `?zip=games/PQ3.zip` downloads
  `https://example.com/dos/games/PQ3.zip` from the same web server. A
  file on your own computer can't be named this way; drop it on the page
  instead.
* A URL on another site works only if that server allows it, by
  sending an `Access-Control-Allow-Origin` header that names the page's
  site or `*` (CORS). Without it the browser refuses, and the page says
  the archive couldn't be loaded.

The files go in a directory named after the archive (`C:\PQ3` for
`PQ3.zip`), unless the archive already has all its files in one
directory, which then goes on C: as it is. Names are made into DOS
names.

The archive is downloaded and copied again on every visit, and a file
that is already on C: is replaced by the archive's copy. A game's own
files that it changes, such as a sound set-up file, go back to the
archive's version each time the page opens; files the game makes
itself, such as its saved games, stay. Put the settings a game needs in
the archive, set up as the game should run.

### Starting the game

`?run=COMMAND` types a command at the first DOS prompt, after the
`[autoexec]` commands and `C:\AUTOEXEC.BAT`. It can be given more than
once, and spaces are written `%20`:

```
?zip=games/PQ3.zip&run=cd%20PQ3&run=pq3
```

### Settings for a game

`?section.key=value` sets a [`rust-dos.conf`](../CONFIGURATION.md)
setting for that visit only, without changing the settings the browser
keeps, for example `?emulator.cycles=3000&sound.sbtype=sb2`. `[autoexec]`
and `[drives]` can't be set this way.

The page reads no configuration from the web server or from an archive.
A `rust-dos.conf` in a `.zip` is copied to C: like any other file, and
its settings aren't used. Give the settings with `?section.key=value`
and the commands with `?run=`.

`?game=NAME` launches a [game profile](../CONFIGURATION.md#game-profiles),
with its own settings, after the startup commands. Profiles are made in
the settings window and kept in the browser, so this works only for
profiles made in that browser.

### Directories on the server

The page can't mount a directory, on the web server or on your
computer, as a drive: there are no host directories in a browser.
Games come in as `.zip` archives, dropped files and folders (copied to
C:), or disk and CD images.

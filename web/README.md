# Rust-DOS in the browser

The browser version of Rust-DOS is a static site: the page, its scripts
and the emulator as a WebAssembly module. Releases include it as
`rust-dos-<version>-web.zip`. Unpack it into any directory a web server
serves (Apache, nginx, Caddy, `python3 -m http.server`) and open that
directory's address. The server has to serve `.wasm` files as
`application/wasm`, and should serve the page over HTTPS: over plain
HTTP from any host but `localhost`, the page can't ask the browser to
keep its storage (see C: below).
[docs/building.md](../docs/building.md#the-browser-version) says how to
build the site from source.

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
| The files `?zip=` and dropped archives put on C: | IndexedDB, the same database |
| An archive dropped on the page that restarted the machine | IndexedDB, the same database, until a new tab or address |
| A C: of its own (`?disk=NAME`), its save states, its `?zip=` files and its dropped archive | IndexedDB, database `rust-dos.disk.NAME` |
| The C: for games from another site ([Games from other sites](#games-from-other-sites)), its save states and the rest | IndexedDB, database `rust-dos.from.` and the site's origin |
| `rust-dos.conf` (*Settings* and *Config file*) | Local storage, `rust-dos.conf` |
| Game profiles | Local storage, `rust-dos.games` |
| The size picked for C:, sound on or off, the touch controls, the theme | Local storage |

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

Once files are put on C:, by the page (dropped, *Add files*, *Add
folder* or `?zip=`) or by a program (a game installed from a CD image),
the page asks the browser to keep its storage even when the disk runs
short of room. Some browsers ask you first; the page waits to ask until
it isn't in full screen and the mouse isn't captured. The page can ask
only when it is served over HTTPS or from `localhost`. Without that, the
browser may clear the storage of sites you haven't used for a while
when the disk fills up.

`?persist=0` in the page address keeps C: in memory only. It starts
empty and is gone when the page closes, and save states aren't kept
either. The page does the same by itself when the browser gives it no
storage, and says so above the first prompt.

### A C: for each game

`?disk=NAME` in the page address uses a C: of its own, kept apart from
the page's C: and from every other name's. A site that hosts many games
gives each game a name, `?disk=keen&zip=games/keen.zip`, so each game
has its own C:, its own save states and its own record of the files
`?zip=` put there, and one game can be erased without the others. The
page's C: without `?disk=` stays where it was, with its files and save
states. *Drives* and the box above the first prompt say which disk is in
use.

A name is 1 to 64 letters, digits, dots (`.`), underscores (`_`) and
hyphens (`-`). Case counts: `Keen` and `keen` are two disks. With any
other name the page warns, and C: is in memory only for that visit, as
with `?persist=0`, so the files meant for that game don't end up on
another C:. Only the box above the first prompt cuts names over 58
characters short.

The settings, the game profiles and the size picked for a new C: are the
site's, and every disk uses them. Each disk keeps the size it was made
with until it is erased.

Each disk is its own IndexedDB database. All of them count towards the
site's one storage limit (see [Sizes](#sizes)), and clearing the site's
data deletes every one. Erasing C: with a disk's `?disk=` gives back the
room its files took. Its save states stay until they are deleted in the
save states window (Ctrl+F9).

### Backing up

*Export saves* in *Drives* (its *Saves* part) saves a `.zip` archive of
your saved games: the files on C: that a `?zip=` archive can't give
back, what programs changed on the drives of server directories
(`?dir=`) and of [folders in an archive](#images-in-the-archive), and
the save states unless you clear *With save states*. *Import saves* puts
such an archive back, in this browser or another one, on the C: in use
and these drives. See [Saves](#saves-export-import-and-restore).

*Drives* also has a *Download* button for C:, which saves its image as
`rust-dos-C.img`. To get files back from a downloaded image, drop it on
the page, which puts it in the first free drive letter from D: on, or
pick D: or a later letter in *Drives* before *Choose image*, and copy the
files to C: with `COPY` or `XCOPY`. Each file you copy then takes memory
twice, on the image and on C:, so the files of a nearly full 2 GB C: may
not all fit in the 4 GB the page has at most ([Sizes](#sizes)): the
emulator stops when it runs out. A hard disk image inserted as A: or B:
is taken for a floppy and doesn't work. An image can't replace C: itself.

The settings can be kept by copying the text in *Config file* and
pasting it back later. Game profiles can't be exported: they are lost
with the site's data.

*Erase C:* in *Drives* starts over with an empty C: of 250 MB, 500 MB,
1 GB or 2 GB, and restarts the machine. It erases only the C: in use,
the one `?disk=` names or the page's own, and leaves the other disks
alone. It keeps the settings and the save states, and forgets which files
`?zip=` archives put on C:. It also erases the changes programs made to
the drives of server directories (`?dir=`) and of folders in an archive,
saved games too, which are kept with that C:. If the page address has a
`?zip=`, or an archive dropped on the page restarted the machine in this
tab, the restart copies the whole archive to the new C: again.

### Saves: export, import and restore

An export is a `.zip` archive named after the disk and the time, such as
`keen-saves_2026-12-22_14-03-07.zip` (`rust-dos-saves_...` for the
page's own C:). Any zip program opens it:

| In the archive | What it is |
| --- | --- |
| `rust-dos-saves.json` | What the page needs to import it: the format's version, the disk's name, the games the page had from `?zip=`, and each file with its DOS date |
| `C/` | The files, at their places on C: (`C/KEEN/SAVEGAM0.CK4` is `C:\KEEN\SAVEGAM0.CK4`) |
| `dirs/0/`, `dirs/1/`, ... | What programs changed on each `?dir=` drive, at their places in the directory; the manifest gives each folder's directory address |
| `states/` | The save states, one file each |

The files are every file on C: except those still as a `?zip=` copy
left them: saved games, settings files the game or its set-up program
changed, and files you dropped on the page or a program installed. On a
C: of its own for one game (`?disk=keen&zip=games/keen.zip`) that is
the game's saves and settings. On a C: without a `?zip=` record, such as
one in memory only (`?persist=0`) or one filled by dropping files, it is
every file on C:. *Export saves* says how many files and save states it
saved, or that there was nothing to save, and names the files it
couldn't read, which aren't in it.

Each `?dir=` drive with changes gets a folder of its own under `dirs/`:
the files programs made or changed there, the folders they made, and
`.rust-dos-deleted`, the list of the server's files they deleted or
renamed. An export holds every `?dir=` drive of the page, as it holds
all of C:, since each one's changes are told apart by its directory's
address and an import puts them back by it; a page with `?zip=` and
`?dir=` exports both C:'s files and the drives' changes. An export with
`dirs/` is format version 2, which pages that can't import a `?dir=`
drive's changes refuse; one without is version 1, which they read.

*Import saves* takes only an archive made by *Export saves*, with its
`rust-dos-saves.json`. Dropping such an archive on the page, or picking
it with *Add files*, imports it the same way; any other archive dropped
there is copied to C: as a game. The import refuses an archive made by a
newer version of the page, and names what is damaged in one that is.
Files you added to the archive's `C/` folder yourself, with DOS names of
up to 8 and 3 characters, are imported too, with the dates the archive
gives them. The files go on the C: in use at their own paths, with the
long names they had, and the save states into their slots. Before it
replaces a file on C: that has other contents, or a save state with
another one, the page lists them and asks. A changed file that an
archive put on C: keeps its place in the record of `?zip=` copies, so a
later `?zip=` copy leaves the imported file alone; so does a file no
archive has.

An import can hold more than saved games. If it adds or changes a file
that DOS runs (a program, a batch file such as `AUTOEXEC.BAT`, or
`CONFIG.SYS`), or has files for a directory that the page doesn't mount,
the page lists them and asks before it imports anything. The list isn't
all that can run: a save state holds the machine's memory, programs
included, and Windows can start a program that its registry
(`REGISTRY.REG`) or `WININIT.INI` names. Import an archive only if you
made it, or trust who did.

A directory's changes go to the `?dir=` drive of the same address, over
the changes it has: a file of the export replaces the drive's file at
the same path, and the drive's other changes stay. The lists of files
deleted or renamed are joined. The drive is mounted again with them, so
it shows them at once and keeps its current directory. Mounting it again
closes the files programs have open on it, so while a program has a file
open there the import refuses and says so: quit the game and import at
the DOS prompt. When the export has a directory the page doesn't mount,
and the page mounts one with no counterpart in the export, the page asks
before it puts the changes there; this is how saves move to a site where
the game is at another address. Changes for a directory that no drive
takes go in the browser's storage under the directory's own address, for
a later visit that mounts it; with C: in memory only they can't be
imported.

When the page address has `?zip=` archives, the import checks that the
saves are for one of them: an export made with `?zip=` archives names
the directories on C: they went to (the deepest one that holds all of an
archive's files), and saves for `C:\KEEN` on a page whose archive goes
to `C:\DOOM` are taken only after the page asks. A newer version of the
same game's archive goes to the same directory, so its saves are taken
without a question.

*Restore game files* is there when the page address has `?zip=` archives
or `?dir=` directories and C: is kept in the browser. It lists what it
does and asks first: the files of the archives that changed on C: are
deleted, and the machine restarts, which copies the archive's version of
them again. With *Delete the files the game made, saved games too*, the
files in the archives' directories on C: that no archive has go too, and
so do the directories left empty. An archive packed as `GAMES\KEEN\...`
has `C:\GAMES\KEEN`, so other games in `C:\GAMES` stay. On a `?dir=`
drive, Restore drops the copies of the server's files that programs
changed and the list of files deleted or renamed, so the server's files
come back. With *Delete the files the game made*, the files and folders
programs made there go too; without it they stay, as does the copy of a
renamed file under its new name. While C: or the drives' changes can't
be saved in the browser's storage, Restore leaves C: as it is and
doesn't restart, since the restart would bring back what the browser
has. Files elsewhere on C:, and the save states, stay; a save state
taken before the restore expects the files it was taken with, so delete
it in the save states window (Ctrl+F9) if it doesn't load.

An import, like a file dropped on the page, writes C: while DOS runs.
Import at the DOS prompt, or before the game starts, so the game doesn't
read a saved game that changes under it.

### Sizes

The largest C: the page makes is 2 GB. That is 2000 MB, as a FAT16 disk
of 2048 MB needs clusters of 64 KB, which DOS doesn't read. The emulator
holds C: in its memory, as it does each disk or CD image you insert,
though the parts of an image that hold only zeros take no room. It also
holds each file of a server directory (`?dir=`) that a program opened or
the page fetched ahead, and every file a program changed there. A
WebAssembly module has 4 GB of memory at most, for all of these, the
emulated PC's memory and everything else, and a browser may give it
less. The browser's storage limit applies to C: and to the server
directories' changes together; it depends on the browser and on the free
space on your disk. The site has one limit for all its disks (`?disk=`).
When the storage is full, the page says that changes can't be saved, and
tries again every two seconds.

### Inserted images

Floppy, hard disk and CD images dropped on the page or picked in
*Drives* are read from your computer into the emulator's memory. Writes
to them stay in memory: the browser doesn't keep them, and they are
lost when you eject the image or the page closes or reloads. Use the
image's *Download* button in *Drives* to keep a changed image. Only C:
is kept by the browser.

## Handing games to the page

### `?zip=`

`?zip=URL` makes the page download a zip or 7z archive and copy its
files to C: before DOS starts, all but the disk and CD images that go
in drives: those its `rust-dos.conf` names, or without that, its one
disk or CD image ([images in the archive](#images-in-the-archive)). The
browser fetches it, as it fetches anything else on the page:

* A relative URL is resolved against the page's address. With the page
  at `https://example.com/dos/`, `?zip=games/PQ3.zip` downloads
  `https://example.com/dos/games/PQ3.zip` from the same web server. A
  file on your own computer can't be named this way; drop it on the page
  instead ([archives dropped on the page](#archives-dropped-on-the-page)).
* A URL on another site works only if that server allows it, by
  sending an `Access-Control-Allow-Origin` header that names the page's
  site or `*` (CORS). Without it the browser refuses, and the page says
  the archive couldn't be loaded.

The files go in a directory named after the archive (`C:\PQ3` for
`PQ3.zip`), unless the archive already has all its files in one
directory, which then goes on C: as it is. Each file and directory gets
a DOS name, and keeps its own name as its long name, which Windows
programs see: `Police Quest 3.zip` goes in `C:\POLICE~1`, which Windows
shows as `C:\Police Quest 3`. DOS programs, `DIR` and `?run=` see the
DOS names only, so `?run=` has to use `POLICE~1`. A short archive name
with no spaces avoids this. Files dropped on the page or picked with
*Add files* or *Add folder* get their names the same way.

A directory that is on C: already keeps its long name, so a copy whose
directory gets the DOS name of another one, such as `PROGRA~1` for
`Program Files`, puts its files in it without renaming it. One that has
no long name, such as one copied before the page kept long names, gets
the copy's. A file that the copy gives a long name that another file in
the same directory has takes it from that file, which keeps its DOS
name. A long name that a directory or another file's DOS name has
already, in any case, isn't given a second time: the new one has its
DOS name only.

The page reads zip archives that are stored or packed with deflate,
the usual method. It refuses other packing methods, encrypted files and
ZIP64 archives (over 4 GB or 65,535 files).

The archive is downloaded again each time the page loads, which includes
*Restart*, *Save and restart* in *Config file* and *Erase C: and
restart*, since they reload the page with the same address. The page
remembers, beside C:, which files `?zip=` archives put on C:, with the
size, time and date each one got and its name in the archive. On the
next load, a file of the archive is copied when C: doesn't have it, or
when the file on C: still has the size, time and date of the last copy
and the archive has another version of it, so a newer archive, or a
second `?zip=` that patches the first one's files, replaces the files
nobody changed. A file that the game or you changed since then, such as
a sound set-up file, stays as it is, and the page says how many files it
kept that way. So does a file on C: that no `?zip=` copy put there,
unless it has the archive's size, time and date already. Files the game
makes itself, such as its saved games, stay too, and so do files that a
newer archive no longer has. Long names get `~N` DOS names numbered in
the archive's order, so a newer archive that adds a name can move the
others: next to a new `Readme again.txt`, `Readme first.txt` becomes
`README~2.TXT`. Files nobody changed take the new names, the ones a
first copy gives. A changed file keeps its name and its changes: if
`README~1.TXT` was changed, it stays, and `Readme again.txt` takes the
next free name. A page load that finds no such record for C:, such as
one filled before the page kept it, copies every file of its archives.

To get the archive's copy of the changed files back, use *Restore game
files* in *Drives* ([Saves](#saves-export-import-and-restore)), delete
a file on C: and reload the page, or erase C:. With `?persist=0`, or when the
browser can't store C:, C: starts out empty and gets every file.

The record belongs to C:, so each `?disk=` has its own. A site that
names the disk after the game rather than after a version of its archive
carries a player's saved games and changed settings over to a new
version of the archive, as long as both versions go to the same
directory on C:: the files nobody changed are replaced, the changed ones
are kept, and files the game made stay. An archive with all its files in
one directory, `KEEN\` in both `keen-1.4.zip` and `keen-1.5.zip`, goes
to `C:\KEEN` whatever the archive is called. An archive with its files
at its top goes to a directory named after the archive, so a new archive
name puts the new version in a new directory: keep the name,
`?disk=keen&zip=games/1.5/keen.zip`, or put the files in one directory.

#### Zip or 7z

`?zip=` takes 7z archives too, and so do archives dropped on the page or
picked with *Add files*. The page tells the two kinds apart by their first
bytes, whatever the name says: if `game.zip` is a 7z archive, or a name
ends in none of `.zip`, `.dosz` (a zip) and `.7z`, the page reads it as
what it is and says so in a notice. A zip with other bytes in front of it,
such as a self-extracting program, is read as a zip. A 7z that would
unpack to more than 3 GB, with the archive itself, is refused, and so is a
zip whose files take more than 4 GB. A dropped file is taken as an archive
only when its name ends in `.zip` or `.7z`; any other dropped file is
copied to C: as it is.

Zip is the format to choose. A 7z archive of a game's CD image is 5 to
18% smaller than a zip of it (both packed with 7-Zip's highest setting,
`-mx9`), but it takes 2.5 to 4 times as long to unpack, and the page
unpacks it all before DOS starts. The browser unpacks a zip with its own
decompressor; a 7z is unpacked by the emulator's code, during which the
page doesn't respond. Bureau 13 with its CD image, in Chrome on a
desktop PC: the 394 MB zip was ready about 5 s after the page opened,
the 325 MB 7z took 15 s to unpack. The 7z also needs the archive and
all its files in memory at once: the emulator took 904 MB of memory for
the 7z and 579 MB for the zip. A 7z pays off only when your players'
downloads are slow enough that the smaller download saves more time
than the unpacking costs. These numbers will be measured again as the
7z decoder gets faster.

### Starting the game

`?run=COMMAND` types a command at the first DOS prompt, after the
`[autoexec]` commands and `C:\AUTOEXEC.BAT`. It can be given more than
once, and spaces are written `%20`:

```
?zip=games/PQ3.zip&run=cd%20PQ3&run=pq3
```

An archive can start its game by itself instead, with an `[autoexec]`
section in its own `rust-dos.conf` (next section). Its commands start in
the archive's directory on C: (`C:\PQ3`), so with this in `PQ3.zip`,
`?zip=games/PQ3.zip` is the whole address:

```
[autoexec]
pq3
```

These commands run on the player's C:. When the player came from a page
of your site, by a link or in a frame, they run at once. Otherwise the
page shows the commands of the address (`?run=`, `?launch.game=`) and of
a `?conf=` file, and waits for a click on *Start*: after a link on
another site, a bookmark or an address typed by hand. Reloading the page
doesn't ask again. The commands that an archive or a directory of your
site brings (`?zip=`, `?dir=`) run without a question, whoever wrote the
link: they are yours. Pages of yours at another origin count as your site's once
you list the origin under `rust-dos-parents`
([Games from other sites](#games-from-other-sites)). A page that tells
browsers to send no `Referer` (`Referrer-Policy: no-referrer`) looks
like another site.

### Settings for a game

The settings of a visit come from three places, each laid over the ones
before it, so the later one wins:

1. The settings the browser keeps, from the settings window and the
   *Config file* dialog.
2. A `rust-dos.conf` at the top of each `?zip=` archive, and each file
   named with `?conf=URL`, in the order the address names them.
3. `?section.key=value` in the address, for example
   `?emulator.cycles=3000&sound.sbtype=sb2`.

The archive's `rust-dos.conf` is the one at its root, or in the one
directory that holds all its files: `PQ3/rust-dos.conf` in `PQ3.zip`,
or `rust-dos.conf` beside `PQ3.EXE` at the root. One deeper in the
archive is a file like any other. It is also copied to C: with the
other files (`C:\PQ3\RUST-DOS.CONF`), where it does nothing.
`?conf=URL` downloads a configuration file on its own, from where
`?zip=` could download an archive (the same site, or one that allows
it with CORS).

These files can have any section of
[`rust-dos.conf`](../CONFIGURATION.md), `[autoexec]` included. Each
file's commands run after the browser's own `[autoexec]` commands and
the files' before it, and before `C:\AUTOEXEC.BAT` and `?run=`. An
archive's start in its directory on C: and a `?conf=` file's in `C:\`.
A batch file run without `CALL` ends the commands of its own file only.
An archive's `[drives]` mounts the images and folders in the archive
([images in the archive](#images-in-the-archive)). A `?conf=` file's
`[drives]` is ignored, since there are no host directories in a browser
and no archive to take images from. The page shows a warning for each
line it can't use, naming the file it is in.

This is the file a [game package](../GAME-PACKAGES.md#game-packages)
has, and a package works as an archive here when its `[autoexec]` uses
paths in the package without a drive (`CALL INSTALL.BAT`, `START`), or
switches to C: with `C:` first. A package becomes C: in the program, and
here it is the directory `C:\PQ3`, so a path such as `C:\START.EXE`
misses it. Its `[drives]` mounts the disk and CD images and the folders
in the package, as below. `EXIT` in its `[autoexec]` stops the machine
before `?run=`.

None of these is saved. Saving in the settings window or in *Config
file* keeps the browser's own settings, without the archive's or the
address's, and the next visit without them starts with the browser's
settings. `[autoexec]` and `[drives]` can't be set with
`?section.key=value`.

`?game=NAME` launches a [game profile](../CONFIGURATION.md#game-profiles),
with its own settings, after the startup commands. Its settings win over
all of the above. Profiles are made in the settings window and kept in
the browser, so this works only for profiles made in that browser.

### Images in the archive

The `[drives]` of an archive's `rust-dos.conf` puts the disk and CD
images and the folders in the archive in drives before DOS starts, so
its `[autoexec]` can use them:

```ini
[drives]
A=DISKS/DISK1.IMG
D=CD/POOL.CUE
E=DATA

[autoexec]
D:
INSTALL
```

The paths start at the archive's top, where its `rust-dos.conf` is,
and match names in any case. A line takes what it takes in the
program ([`[drives]`](../CONFIGURATION.md#drives)): a CUE sheet with
the BIN files it names, in its folder or below it, a list of images
that Ctrl+F4 steps through, a wildcard, and the drive types and
options. A subchannel file beside an image with its name (`GAME.SUB`)
is read with it, and a CUE sheet with another extension (`GAME.SHT`)
is read by its contents, as the program reads it, and gets its BIN
files too. The images are read from the downloaded archive into the
emulator's memory, as an image picked in *Drives* is, and aren't copied
to C:, nor are the files the sheets name. Writes to them last until the
page closes or reloads; the next visit mounts the archive's images as
they are in it. A line's `-overlay` is left out.

A folder in the archive is a drive made from its files and folders,
empty ones too, as the program makes one from a folder on the computer,
and its files aren't copied to C:. `D=CD cdrom` makes a CD of it.
Another folder, such as `E=DATA`, keeps what programs write to it as a
[`?dir=`](#directories-on-the-server) drive does: in the browser's
storage with C:, by the archive's address and the folder, so a game that
keeps its saves on its data drive finds them on the next visit. *Export
saves* and *Import saves* take them along, and *Restore game files* in
*Drives* puts the archive's copies back. A file that the archive's new
version changes keeps the copy changed here, with a notice. Only the
page's DOS has such a drive. The program also gives it to a system
booted from a disk image, as a hard disk; the page doesn't, whether
`-boot` or `BOOT` starts the system and whatever the line's `-share`
says. A CD made from a folder does go in the booted system's CD-ROM
drive.

A line's `-boot` boots its disk image when the machine starts, after
the `[autoexec]` lines, as in the program, so the system on the disk
starts without typing `BOOT`. With `?run=` or `?game=`, which run in
DOS, the drive isn't booted, and a notice says so. The embedding page's
`booted` event comes as the machine starts either way. A booted
system's state can't be saved in the browser, as after `BOOT` typed by
hand. An archive dropped on the running machine that can't restart it
leaves the drive for `BOOT`.

The page leaves a line out, with a warning that names it, when it names
a path outside the archive (`../GAME.ISO` or a path on a computer), an
image or folder the archive doesn't have, C:, which is the page's own
disk, a drive that an earlier `?zip=` archive's image is in, or the
drive of a directory on the server (`?dir=`). A drive that can't be
mounted, such as a CUE sheet whose BIN file is missing, is left out
with the error, and its files are copied to C:.

A package's [`automount`
folder](../GAME-PACKAGES.md#the-automount-folder) works as in the
program: `automount/d1.iso` and `automount/d2.iso` are D:'s two discs,
which Ctrl+F4 changes, `automount/a.img` goes in A:, and a label in
brackets (`d[GAME CD].cue`) is the drive's. Its drives go on the letters
that no `[drives]` line names, and a `?dir=` directory gets another, and
its images and their tracks aren't copied to C:. Its `c.vhd` or `c.img`
goes in the first free drive from D:, with a warning that says which,
because C: is the page's own disk; the package's other files are copied
there as always, and its commands start there, so a game installed in
the image has to be started from its drive. A folder in it
(`automount/e/` a CD, `automount/e.hd/` a drive that keeps its
changes) is a drive as a `[drives]` folder is, and its systems for
`os=` (`win98se.vhd`) are copied to C: as files.

An archive whose `rust-dos.conf` has no `[drives]` section, or that has
no `rust-dos.conf`, and that has no drives in an `automount` folder,
gets its disk or CD image put in a drive this way too, picked as the
program picks the image of an archive mounted with `D=game.zip`: its one
CUE sheet (or GOG's `.ins`), else its one CloneCD `.ccd`, else its one
image. A CD or hard disk image goes in the first free drive from D:, a
floppy image in A: (B: if A: is taken), and a notice says which image
went in which drive. The pick looks only at images with an extension
that game data doesn't use: `.cue`, `.bdn`, `.ccd`, `.mds`, `.b5t`,
`.b6t`, `.iso`, `.chd` and `.vhd`, and GOG's `.ins` or `.inst` beside
the `.gog` of its name. So a game's folder that carries its CD image
gets the image, and the game's `.bin`, `.img` or `.dsk` data files,
InstallShield's `SETUP.INS` and an archive of data files stay files on
C:, and so do the images in an `automount` folder whose names aren't
drives'. Only an archive that holds nothing but its images, the files
beside them with their names, and its `rust-dos.conf` has a `.bin`,
`.img` or other image put in a drive. An archive with several images
gets none mounted, and a warning that names them; a `[drives]` line then
names the one to mount, or a list of discs that Ctrl+F4 steps through. A
`[drives]` section, even an empty one, turns the automatic pick off, so
an archive can keep its images as files on C:.

### Archives dropped on the page

A `.zip` archive dropped on the page on its own, or picked with *Add
files*, is used as a `?zip=` archive is: its files go on C: in a directory
named after it, as the [`?zip=`](#zip) section says, keeping the files
that changed on C: since an earlier copy and those that no archive's copy
put there, its `rust-dos.conf` applies, and its disk and CD images go in
drives ([images in the archive](#images-in-the-archive)). The page knows a
dropped archive by its name: another one of the same name counts as a
newer version of it, and finds the saved games of the first. A `.zip` in a
dropped folder is a file like any other, copied to C: as it is, and so are
the other files and folders dropped.

An archive with a `rust-dos.conf` restarts the machine at once, as
*Save and restart* in *Config file* does, since its settings apply only
to a machine made with them. The machine then starts with its settings,
its images in drives and its `[autoexec]` commands, as the program
starts a game package dropped on it. C: is saved first, and if it can't
be, the machine isn't restarted. A program running in DOS stops without
being asked, as on a PC that is reset, and images inserted by hand are
ejected, as by *Restart*; a disk or CD image dropped together with the
archive goes in a drive in the restarted machine.

An archive without a `rust-dos.conf` doesn't restart the machine: its
images go in drives and its files on C: at once, so a game's second CD
can be dropped while it runs. Its images are then like an image dropped
on its own, gone when the page reloads.

The page keeps the archive that restarted the machine, and the images
dropped with it, in the browser's storage for the rest of the visit: as
long as the browser tab stays at the same address. *Restart*, *Save and
restart*, *Erase C: and restart* and reloading the tab use it again, as
they use a `?zip=` in the address, and a notice says so as the machine
starts. Dropping another archive with a `rust-dos.conf` takes its place.
The page forgets it, and deletes its copy, when it is opened in a new
tab, a second one included, or at another address. The files it put on
C: stay there, but its settings don't apply and its images aren't in
drives, since they weren't copied to C:. To play the game with them,
drop the archive again: the files the game changed on C:, such as its
saved games and its set-up, stay as they are. To start without it in
the same tab, open the page's address in a new tab.

With C: in memory only (`?persist=0`, or a browser that gives the page
no storage), a restart would empty C:. The page then puts the images in
drives and copies the files without a restart, and says that the
archive's settings aren't applied.

### Directories on the server

`?dir=URL` mounts a directory on the web server as a drive, the next
free one from D: on that no archive's `[drives]` names. `?dir=E:URL`
names the drive. Nothing is copied to C:, and the game doesn't have to
fit there: a file is downloaded the first time a program opens it, or
before that in the background (below), and stays in memory until the
page closes. Listing the drive downloads nothing. `?dir=` can be given
more than once, and the drives are there before the `[autoexec]`
commands and `?run=` run:

```
?dir=games/PQ3/&run=d:&run=pq3
```

A web server can't be asked what a directory holds, so the directory
needs an index, `rust-dos-index.json` at its top, with each file's
path, size and time. `tools/web_dir_index.py` in the source makes it;
run it on the directory before uploading it, and again whenever its
files change:

```
python3 tools/web_dir_index.py games/PQ3
```

A file that isn't in the index isn't on the drive, and a file that
changed on the server since the index was made shows the index's size
in `DIR`. Long names get DOS names as archives' files do
(`Read me first.txt` is `README~1.TXT`). A relative URL is resolved
against the page's address, and a directory on another site works only
with CORS, as for `?zip=`. A file that starts with the bytes of a
Unicode byte order mark (EF BB BF, FF FE or FE FF) is downloaded in
parts, which needs a server that answers `Range` requests, as the usual
servers do; another server's copy of it can't be read.

A `rust-dos.conf` at the top of the directory applies to the visit as
an archive's does (see above), and its `[autoexec]` commands start at
the top of the directory's drive. If the directory can't be mounted,
because its index can't be read or its drive is taken, its
`rust-dos.conf` is left out.

Once DOS has started, the page downloads the directory's files in the
background, four at a time, smallest first (games open their small
files, such as settings and palettes, more often at startup), up to
32 MB of them for each directory. A program that opens a file
downloaded this way gets it at once. `?prefetch=MB` sets how many
megabytes of each directory to download ahead, `?prefetch=all`
downloads every file, and `?prefetch=0` none. A file larger than what
is left of the 32 MB is downloaded when a program opens it.

While a program waits for a file that isn't there yet, the page stops:
the emulator can't go on with the program, so the picture and the sound
stop until the file has downloaded, as a PC waits for its disk. On a
slow connection, a large file can stop the page for seconds. The
browser's own cache keeps the files as the web server allows, so the
next visit may not download them again. A browser's developer tools may
warn that these downloads use a synchronous XMLHttpRequest on the main
thread; the page needs that to wait for the file.

Programs can write on the drive: a game that keeps its saved games or
settings in its own directory runs from it as it is. The server's files
stay as they are. A file a program changes is copied into the browser's
storage first, and the copy is changed; new files and directories go there
too, and a file deleted or renamed is hidden by its old name. The page
keeps these changes with C: (the page's own, the one `?disk=` names or
[another site's](#games-from-other-sites)), by the directory's address, so
the next visit to any page of the site that mounts the same directory has
them, whatever drive letter it mounts it as. *Erase C:* erases them with
C:, and with `?persist=0` they last only for the visit.

When the server's copy of a file changes (the index gives it another
size or time) after a program here changed it, the copy changed here
stays, and the page says so once, naming the file. To get the server's
copy back, use *Restore game files* in *Drives*
([Saves](#saves-export-import-and-restore)), or erase C:. *Export saves*
takes the drive's changes along to another browser. A file the server no
longer has stays on the drive if a program changed it here.

### Games from other sites

Anyone can write a link to your page that names a game somewhere else.
So that such a game can't read or change what players keep on your site,
a visit whose `?zip=`, `?conf=` or `?dir=` comes from another origin than
the page's is kept apart:

* It gets a C: of its own, with its own save states and game profiles,
  by the origin the game comes from. All games from one origin share it,
  unless the address names a disk for each with `?disk=`.
* The page says where the game is from, and nothing is set up or kept
  until the player clicks *Start*. The page's `ready` event comes after
  that.
* A `?zip=`, `?conf=` or `?dir=` from your own site in the same address
  isn't used, with a warning.

A file that your server redirects to another origin comes from there. A
file of a `?dir=` directory that is redirected to an origin the page
doesn't know isn't loaded. A server that sends a download on to changing
hosts gives the game a new C: with each. A game in the address itself
(`data:`), and one that can't be loaded after a redirect, are kept apart
too, and C: is in memory only.

If your games are on another origin of yours, such as a CDN, list it in
the `<head>` of the page's `index.html`, and its games run as your own
site's:

```html
<meta name="rust-dos-sources" content="https://cdn.example">
```

If pages of yours at another origin link to games here with `?run=`, or
control this page in a frame with `?parent=` ([Embedding](#embedding)),
list that origin too:

```html
<meta name="rust-dos-parents" content="https://games.example">
```

Each takes one origin or more, with spaces between them: a scheme, a
host and a port if it isn't the scheme's own, without a path or a `*`.
`http://localhost:8000` and `http://localhost:8001` are two origins. The
page warns about a word that isn't an origin. A new version of rust-dos
comes with an `index.html` without your lines, so add them again after
an update.

Up to version 1.11, games from other sites used the page's C:, or the
one `?disk=` names, and their saves are still there. Once you list the
game's origin, the game finds them again. Without that, a player can
open the page without the game's address (with its `?disk=`, if it had
one), choose *Drives*, *Export saves*, then open the game's link and
choose *Import saves*. The export has everything on that C:, and the
game can read it then, so this is for a C: with that game alone. What
the game changed on a `?dir=` drive isn't in such an export.

## Hosting the page

Give the page an origin of its own (a scheme, host and port), such as
`https://dos.example`. A browser keeps storage by origin, so any other
page or script at the same origin can read and change every C:, save state
and `rust-dos.conf` that the page keeps. That includes other projects
under one `user.github.io`, and the folders of other users of one host.

Keep nothing private at that origin. A link can make the page load any
archive or text file there.

The page works with these headers, which limit what a mistake in it, or in
a script beside it, could do:

```text
X-Content-Type-Options: nosniff
Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src * data: blob:; img-src 'self' data: blob:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'self'
```

`connect-src` lets `?zip=`, `?dir=` and `?conf=` load from other sites;
with `'self' data: blob:` there, only your own site's games load.
`frame-ancestors` names the sites that may show the page in a frame
([Embedding](#embedding)). If you add scripts or styles of your own to
`index.html`, allow them too. Browsers that don't know
`'wasm-unsafe-eval'`, such as Safari before 16, don't start the emulator
with this policy.

### Themes

The page has two looks: its default, and `tv`, in the style of Turbo
Vision, the text-mode windows of Borland's DOS programs. A theme changes
the page around the DOS screen: the bar, the status line, the dialogs,
the messages and the touch controls. The DOS picture and the settings
window in it stay as they are.

- A link with `?theme=tv` opens the page in that look, and
  `?theme=default`, or a name the page doesn't know, in the default one.
- A click on the page's name, *Rust-DOS* in the bar, opens *Theme*, where
  players pick one. The browser remembers it. The `tv` look also has the
  word *Theme* in its bar.

The address wins over what the browser remembers, and changes nothing in
it. What a player picks in *Theme* wins over the address until the tab is
closed, so *Save and restart* keeps it. To go back to the default, pick it
there.

On a phone, on a tablet up to 1100 pixels wide, and in a window up to 560
pixels wide, or 480 high and wider than it is high, the bar has *Touch*,
*Keyboard* and a menu with the other commands (*≡ Menu*). The `tv` look has
the menu in any window up to 1160 pixels wide or 480 high. On a phone on
its side the on-screen keyboard takes the place of the touch controls while
it shows.

`theme-tv.css` and the font it uses, in `fonts/`, are downloaded only when
the theme is shown. The font is rust-dos's own VGA font, made by
`tools/gen_web_vga_font.py`.

## Embedding

A site can show the page inside its own page, in an iframe, and drive it
with messages. `?embed=1` shows the screen alone, filling the frame,
without the bar of buttons and the status line. The dialogs are still
there: the `open` command opens them, and the keys that open them in the
page (Ctrl+F12 for the settings, Ctrl+F9 for the save states) still
work.

`?parent=ORIGIN` names the origin of a page that may send the page
messages, such as `?parent=https://games.example`. The page takes its
own origin, and those you list in its `index.html`:

```html
<meta name="rust-dos-parents" content="https://games.example">
```

It warns about any other, and that page can't control it ([Games from other
sites](#games-from-other-sites)). `?parent=` can be given more than once,
for a site served from several origins. Only an origin is taken: a scheme, a
host and a port if it isn't the scheme's own, with no path, and `*` isn't
taken; the page warns about each value it can't take. Messages from other
origins, and from any window but the one that holds the frame, are ignored
without an answer.

Your list decides who can control the page. It doesn't decide who may show
it in a frame. To keep other sites from embedding your copy of the page,
have the web server send a `Content-Security-Policy: frame-ancestors` header
that names your sites. Browsers that keep a site's storage apart for each
site that embeds it, as current Chrome, Edge, Firefox and Safari do, give a
page embedded by another site a C: of its own, apart from the one the player
has on your site. The `error` event passes on the page's warnings, which can
name files the player dropped on the page.

`?autostart=0` makes the page wait before DOS starts: it sets up C:,
copies the `?zip=` archives and mounts the drives, then shows a *Start*
button. DOS starts once the button is clicked or the `start` command
comes. Without it, DOS starts as soon as the page has loaded, unless the
player is asked first ([Games from other
sites](#games-from-other-sites)).

The iframe needs these permissions in its `allow` attribute:
`fullscreen` for full screen, `gamepad` for gamepads, and `autoplay` so
the sound can start. Keys go to the frame only while it has the focus:
the player clicks it, or the host page calls `frame.focus()`. Without
`gamepad`, gamepads don't work in the frame.

A minimal host page, with the emulator's page at `https://dos.example/`
and `https://games.example` in its `rust-dos-parents`:

```html
<iframe id="dos" allow="fullscreen; gamepad; autoplay"
        src="https://dos.example/?embed=1&parent=https://games.example&zip=games/keen.zip"
        style="width: 960px; height: 600px; border: 0"></iframe>
<button id="pause">Pause</button>
<script>
  const DOS = 'https://dos.example';
  const frame = document.getElementById('dos');
  let next = 1;
  function send(type, fields = {}) {
    frame.contentWindow.postMessage({ v: 1, id: next++, type, ...fields }, DOS);
  }
  addEventListener('message', (event) => {
    if (event.origin !== DOS || event.source !== frame.contentWindow) return;
    const message = event.data;
    if (message.type === 'program') document.title = message.name || 'DOS prompt';
    if (message.type === 'reply' && !message.ok) console.warn(message.command, message.error);
  });
  document.getElementById('pause').onclick = () => send('pause');
</script>
```

### Messages

Every message, both ways, is an object with `v: 1`, the version of the
messages, and a `type`. A message with another `v` gets an error reply.
A later version that changes what a message means will have a new
number; new commands, events and fields can come in version 1.

A command can carry an `id`, of any type, and gets one reply:
`{v: 1, type: 'reply', id, command, ok: true, result}`, or
`{v: 1, type: 'reply', id, command, ok: false, error}` with the reason
as text. `command` is the command's type. Several of them have the
state of the machine as their result: `{booted, halted, paused, muted,
program}`.

| Command | Fields | What it does |
| --- | --- | --- |
| `status` | | Its result is the state of the machine. |
| `start` | | Starts DOS when `?autostart=0` holds it back; nothing if it has started. |
| `pause`, `resume` | | Pauses the machine or lets it run on, as Alt+Pause does. |
| `restart` | | Reloads the page, with the same address, as *Restart* does, after the reply. The reloaded page sends `ready` again. |
| `fullscreen` | | Shows the screen in full screen (see below). |
| `mute`, `unmute` | | Turns the sound off or on, as the *Sound* button does. The choice is kept for the next visit. |
| `type` | `text` | Types the text on the machine's keyboard, a key at a time as the program reads them, after what an earlier `type` is still typing. A line break is Enter; characters the keyboard layout has no key for are left out. A key the player presses, or a save state loaded, stops the typing. |
| `exec` | `command` | Runs a command line at the DOS prompt, as `?run=` does. It waits until what `type` is typing has been typed, and a command sent while a program runs waits until DOS is back at the prompt. |
| `open` | `dialog` | Opens a dialog: `drives`, `settings`, `config` (the configuration file) or `states` (the save states). |
| `export` | `states` | Makes an export of the saves, as *Export saves* does, with the save states unless `states` is `false`. Its result is `{name, data, size, files, states, dirs, dirFiles, failed}`: the file name the page would give it, the `.zip` archive as an `ArrayBuffer` that moves to the host page with the reply, its size in bytes, the number of files of C: and of save states in it, the number of `?dir=` drives with changes in it and of their files, and the reasons of the files and directories of C: that couldn't be read, which aren't in it. |
| `import` | `data`, `force` | Imports an export, as *Import saves* does: `data` is the archive as an `ArrayBuffer`, a typed array or a `Blob`. It replaces files on C:, on `?dir=` drives and save states without asking. Programs, and files for directories the page doesn't mount, are imported without asking too. Saves for another game's directory, or a directory's changes that would go to a drive of another address, fail unless `force` is `true`. It fails while a program has a file open on a `?dir=` drive it would change. Its result is `{files, replaced, states, replacedStates, dirs, dirFiles, replacedDirFiles, failed}`: the numbers of files written on C:, of files on C: they replaced, of save states and of other save states they replaced, of directories whose changes were imported, of their files and of the drives' files they replaced, and the reasons of what couldn't be written or kept. |
| `restore` | `made` | Restores the game files, as *Restore game files* does, without asking, and restarts the page after the reply. `made` is `"keep"` (the default) or `"delete"` for the files the game made. Its result is `{changed, made, failed}`: the numbers of files put back and of files deleted, on C: and the `?dir=` drives together, and the reasons of those that couldn't be deleted. The reloaded page sends `ready` again. While C: can't be saved it fails and changes nothing; while the `?dir=` drives' changes can't be saved it fails after putting the server's files back on them, and leaves C: as it is. |

`status`, `restart`, `fullscreen`, `mute` and `unmute` work at any time,
`restart` after the machine stopped too. `start`, `export`, `import`
and `restore` fail until the machine is set up, which the `ready` event
tells, so with `?autostart=0` a host page can import a player's saves
before DOS starts. The other commands fail until DOS has started, and
all but the first five fail after the machine has stopped.

The page builds an export in its memory, so how large one can be
depends on the memory the browser gives the page, and at most 4 GB and
65,534 files and save states, which a `.zip` without its large-archive
extension holds.
A player's saves are usually far smaller. A save state holds the
emulated PC's memory, a few megabytes or more, so a host page that only
keeps saved games sends `states: false`. An import holds the archive and
its files in memory once more while it unpacks them.

Browsers allow full screen only just after the player clicks or presses
a key in the frame, and a message isn't that. Chrome and Edge let the
host page pass its click on: send `fullscreen` from the click's handler
with `frame.contentWindow.postMessage(message, {targetOrigin: DOS,
delegate: 'fullscreen'})`. Elsewhere, the host page puts the iframe
itself in full screen with `frame.requestFullscreen()`; with `?embed=1`
the screen fills it.

The page sends these events to the host page:

| Event | Fields | When |
| --- | --- | --- |
| `ready` | `autostart` | The page has set up the machine, C: and the drives, and takes commands. With `autostart: false` it waits for `start` or a click on *Start*, because of `?autostart=0` or because the player is asked first. |
| `booted` | | The machine has started: DOS, or the system on a `-boot` drive. |
| `program` | `name` | The program DOS runs changed: `name` is its file name as DOS started it (`KEEN4E.EXE`), or `""` back at the prompt. A batch file's programs each have their own. |
| `saved` | | Changes to C: were saved in the browser's storage, which happens up to every two seconds while programs write C:. |
| `error` | `message` | A warning the page showed, such as an archive that couldn't be loaded or a setting it couldn't take. |
| `halted` | `message` | The machine stopped: DOS was shut down with `EXIT`, the emulator failed, or it didn't load. |

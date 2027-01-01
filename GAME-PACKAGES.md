# Game manuals and game packages

Many DOS games ask a question from their manual before they let you play:
a word on a page, a symbol on the code wheel, a location on the map.
Rust-DOS can show the manual, code wheel, maps and reference cards over the
game while it is paused, so you don't have to leave the game to look the
answer up.

This guide covers:

1. [Using the manual viewer](#using-the-manual-viewer)
2. [Adding manuals to a game](#adding-manuals-to-a-game): the files and
   folders Rust-DOS looks in
3. [Game packages](#game-packages): one zip, 7z archive or folder with the
   game, its CD, its settings and its manuals, which Rust-DOS plays as it is
4. [Building a package](#building-a-package), step by step
5. [Using a package](#using-a-package)

The manual viewer works with [game profiles](CONFIGURATION.md#game-profiles),
the games listed on the settings window's **Games** page.

## Using the manual viewer

| Key | Action |
|---|---|
| Ctrl+Shift+M | Show the running game's manuals, and hide them again |
| M (on the Games page) | Show the selected game's manuals |

If a game has one manual, it opens straight away. If it has more, you get a
list: Enter opens one, Ins adds a file, Esc goes back.

Each manual stays where you left it: its page, zoom and scroll. The next
time you open the game's manuals, the one you had open comes back on that
page, so Ctrl+Shift+M flips between the game and the manual without
losing your place. Esc in it goes to the list of the game's other
manuals, if it has more. Rust-DOS remembers this until it quits.

While a manual is open the game is paused, and these keys turn and move
the pages:

| Key | Action |
|---|---|
| PgDn, Right, Space | Next page |
| PgUp, Left | Previous page |
| Down, Up, mouse wheel | Scroll down and up |
| Home, End | First and last page |
| `+`, `-` | Zoom: the whole page, its full width, 150%, 200% |
| `]`, `[` | Scroll right and left, when zoomed in |
| Esc | Back to the list, or back to the game |
| F1 | Help |

In the Rust-DOS window, the page is drawn at the window's own resolution,
so small print stays readable even when the game runs at 320x200. In
RetroArch, the page is drawn into the game's picture, at the picture's
resolution; zoom in to read small print. In both, the page keeps its
proportions on the stretched 4:3 picture.

The viewer shows:

* **PDF documents** (`.pdf`): scanned manuals and the ones with text.
  Password-protected PDFs can't be opened.
* **Pictures** (`.png`, `.jpg`, `.jpeg`, `.gif`): code wheels, maps,
  reference cards. A GIF shows its first frame.

The browser build of Rust-DOS has no manual viewer, because it can't read
the files on your computer.

## Adding manuals to a game

Rust-DOS finds a game's manuals in three places, and lists them in this
order:

1. The `manual=` lines in the `[game]` section of the game's profile.
2. The files in the game's extras folder, `games/<profile>.extras`.
3. The files in the `EXTRAS` folder of a [game package](#game-packages)
   the game is played from.

### Where the files are

Profiles are in the `games` folder next to your configuration file
(`rust-dos.conf`). A game's saves and other changes are in the `saves`
folder next to that (see [write overlays](#saves-and-the-write-overlay)):

```
rust-dos.conf
games/
    keen4.conf              the profile of the game "keen4"
    keen4.extras/           its extras folder: every PDF or picture in it
        Manual.pdf          is one of its manuals
        Hint Book.pdf
saves/
    keen4/
        C/                  what the game changed on drive C:
```

In RetroArch, all of this is in the core's folder in the frontend's save
directory: `saves/rust-dos/games` and `saves/rust-dos/saves`.

### The quickest way: the extras folder

Make a folder named after the profile with `.extras` added, next to the
profile, and put the files in it. For the profile `games/keen4.conf`,
that's `games/keen4.extras/`. Each PDF or picture in it is listed under its
file name without the extension: `Code Wheel.png` is listed as "Code
Wheel". The files are listed in alphabetical order. Subfolders and other
kinds of file are ignored.

### `manual=` lines

To give a file another title, or keep it somewhere else, add a `manual=`
line to the profile's `[game]` section for each file:

```ini
[game]
name=Pool of Radiance
manual=pool/Rule Book.pdf|Rule book
manual=pool/Adventurer's Journal.pdf|Journal
manual=~/scans/pool-codewheel.png|Code wheel
```

The path comes first, then optionally `|` and the title to list it as.
Relative paths are relative to the `games` folder, and `~` is your home
directory. A path can point into a zip or 7z archive, such as
`pool.zip/EXTRAS/Rules.pdf`, and the file is read from the archive.

In the libretro core, a manual can also be in one of RetroArch's folders,
for a configuration that works on Windows and Android alike:

```ini
manual=${RETROARCH_ROMS}/Manuals/Pool of Radiance.pdf|Rule book
```

The core's guide [has a full
example](libretro/README.md#the-same-configuration-on-windows-and-android).

You can also add a file without editing the profile: open the game's
manuals (M on the Games page), choose *+ Add a PDF or picture...* or press
Ins, and pick the file. Rust-DOS adds a `manual=` line for it to the
profile.

### Tips for preparing the files

* **Scans:** 150 to 200 dpi is plenty for reading on screen. Rust-DOS
  draws a page at most 4096 pixels on its longest side and scales it from
  there.
* **Code wheels:** a photo or scan of the whole wheel works. If the game
  asks you to line up rings, separate pictures of each ring are easier
  to use.
* **One file per thing:** "Manual", "Code wheel" and "Map" in the list are
  quicker to find than one PDF with everything in it.

## Game packages

A game package is a single zip archive, 7z archive or folder that holds
everything a game needs: its files, its CD or floppy images, its settings,
the commands that start it, and its manuals. Rust-DOS plays it as it is:
the package is never unpacked or changed, and anything the game writes
goes to the game's saves folder.

A package looks like this:

```
Pool of Radiance.zip
    rust-dos.conf           settings and start commands (optional)
    rust-dos.meta           title, version, who validated it (optional)
    START.EXE               the game's own files...
    DATA/
    CD/                     ...a CD as a folder or an image (optional)
        POOL.CUE
        POOL.BIN
    EXTRAS/                 manuals, code wheels, maps (optional)
        Rule Book.pdf
        Code Wheel.png
```

The package becomes drive C:. Rust-DOS doesn't care about upper and lower
case in the names `rust-dos.conf`, `EXTRAS` and the files the game opens.

**One folder inside.** If everything in an archive is inside one folder
(`Pool of Radiance/START.EXE`, `Pool of Radiance/rust-dos.conf`, and so
on), that folder is the package's root, and C:. This is how most zip
programs pack a folder, so either way works. A `.dosz` package, or an
archive with a `.conf` or `.dosc` of its name beside it, keeps its root
as C:, so the commands written for it find their folders.

### The package's `rust-dos.conf`

To sell or give away a game with Rust-DOS itself, put `version_check=never`
and `almanac_auto_lookup=never` in the configuration that Rust-DOS starts
with, so that your players see no question from Rust-DOS and nothing is
sent. See [Shipping Rust-DOS with a
game](CONFIGURATION.md#shipping-rust-dos-with-a-game).

`rust-dos.conf` at the package's root is an ordinary [game
profile](CONFIGURATION.md#game-profiles). All its sections are optional,
and every relative path in it is relative to the package's root:

```ini
[game]
name=Pool of Radiance
manual=EXTRAS/Rule Book.pdf|Rule book

[emulator]
cycles=8000
memsize=4

[sound]
sbtype=sb16

[drives]
D=CD/POOL.CUE

[autoexec]
C:
CALL INSTALL.BAT
START
```

* **`[game]`:** `name=` is the name on the Games page. Without one, the
  package's file name is used. `manual=` lines list manuals in the
  package, with titles. The files in `EXTRAS` are listed without them.
  `overlay=false` makes a folder package writable in place; see [saves
  and the write overlay](#saves-and-the-write-overlay). `achievements=`
  is the [RetroAchievements](CONFIGURATION.md#retroachievements) hash;
  for a zip, Rust-DOS adds it by itself. `os=win98se` runs the game in an
  operating system, as `[rust-dos] os=` does for a DOSBox configuration
  (see [an operating system](#an-operating-system)). `windows=builtin`
  runs a Windows game in the built-in Windows instead, and an
  `[install]` section unpacks its installer's archives the first time it
  starts (see [Windows games](CONFIGURATION.md#windows-games)). The
  package can't hold the game's `.reg` file: it goes beside the profile
  the package makes in the `games` folder (`games/<profile>.reg`).
  `year=`, `publisher=` and `notes=` go into the profile, for the
  [almanac](CONFIGURATION.md#game-profiles). Leave `uuid=` out: each
  profile made from the package gets one of its own, and the package's
  is never copied.
* **Settings sections** (`[emulator]`, `[sound]`, `[joystick]` and the
  rest) are the game's settings, applied over yours while it runs. List
  only what the game needs; [CONFIGURATION.md](CONFIGURATION.md) has every
  setting.
* **`[drives]`:** C: is the package unless you set it. Other drives can
  be in the package: a folder (`D=CD cdrom` makes the folder `CD` a CD-ROM
  drive) or a disk or CD image (`D=CD/POOL.CUE`, `A=DISKS/DISK1.IMG`,
  `A=DISKS/DISK1.IMG DISKS/DISK2.IMG` for a list that Ctrl+F4 steps
  through). The mount options are those of
  [`[drives]`](CONFIGURATION.md#drives). A drive or a path setting that
  leads out of the package is left out: see [configurations that come
  with a game](CONFIGURATION.md#configurations-that-come-with-a-game).
* **`[autoexec]`:** the commands that start the game. Without them, C: is
  the current drive, and if the package's root holds a single program
  (setup and install programs aside), that program runs. To run a batch
  file and then more commands, start it with `CALL`, as in DOS: without
  `CALL`, the batch file ends the list.

`rust-dos.meta`, beside it at the package's root, says which edition and
version of the game the package has, who made its configuration, and
whether someone validated that the game runs well with it, which
Rust-DOS then says as the game starts. `rust-dos known-good
rust-dos.conf` records the settings it was validated with, so that a
start that finds them changed warns of it, and the settings window can
put them back. See [Game metadata](CONFIGURATION.md#game-metadata).

In `rust-dos.meta`, the optional `[game]` entries `developer=id Software`
and `release_date=1991` give the game's developer and release year. Use
`release_date=1991-12` or `release_date=1991-12-15` if you know the month
or day. The `author` in `[configuration]` is who made the configuration.

Without a `rust-dos.conf`, a zip or 7z archive still works: it becomes C:
and its single program starts, with the default settings. A folder needs
the `rust-dos.conf` to count as a package; without it, a dropped folder is
just mounted as a drive.

### Packages made for DOSBox

A package made for DOSBox works as it is. Without a `rust-dos.conf`, its
DOSBox configuration is imported instead: `dosbox.conf` at the
package's root, or a `.conf` file named as the
package beside it (`Pool of Radiance.conf` next to `Pool of
Radiance.zip`). The profile gets the settings rust-dos has an
equivalent for (CPU speed, memory, video card, sound cards, MIDI,
joystick, network), the drives its `[autoexec]` mounts, with paths taken
from the package's root, and its commands. Drives outside the package are
left out, but a configuration beside an archive can mount disk images
beside it. A configuration beside the package can be only an
`[autoexec]` section. The package is C: before the commands run. If D: is
free, `REMOUNT C D` moves the package there. Then `SUBST C: D:\GAME`
makes its `GAME` folder C:, or you can mount another C:. Use `C:` to
switch back to that drive. What doesn't come across goes to the log. A
folder with a `dosbox.conf` is imported the same way.

**CONFIG -SET in a batch file.** A launcher that sets up the machine for
the choice made in its menu with DOSBox's `CONFIG -set "section
setting=value"`, as eXoDOS's do (composite or RGB colours, an MT-32 or
General MIDI, another CPU speed), gets those settings as the import
makes them, before the batch file's next line runs, and the game's own
come back when it ends. The section can be left out, and the value can
follow the setting after a space, as DOSBox takes them. CONFIG says on
the screen what it can't set, such as `memsize`, which DOSBox can't
change at run time either. DOSBox has CONFIG as a program on Z:, the
first directory of its PATH, so a game's own CONFIG.EXE (its setup,
often) runs instead when it is in the current directory, and one in a
directory of the PATH doesn't. `CONFIG -get` isn't there.

**rust-dos's own settings.** Settings of rust-dos's in the DOSBox
configuration go over what the import makes of DOSBox's, so a game can
have a card or a setting DOSBox has no word for, or another one than the
import picks. `[emulator]`, `[sound]` and `[network]`, which DOSBox
doesn't have, are read as in rust-dos's own configuration (see
[CONFIGURATION.md](CONFIGURATION.md)). `[rust-dos]` takes any setting a
game's profile can have, from whichever of those sections it is in, and
the mixer's, joystick's, serial ports' and printer's too, whose sections
DOSBox has its own of:

```
[dosbox]
machine=svga_s3

[rust-dos]
os=w31_64k
machine=svga_s3virge
voodoo=false

[sound]
gus=true
```

A setting rust-dos doesn't have, or a value it doesn't take, goes to the
log. A configuration beside the package can be these sections and an
`[autoexec]` alone, without any of DOSBox's; one with a `[game]` or
`[drives]` section is a profile of rust-dos's and is left alone.

A game whose commands leave it at the prompt without starting a program
keeps its drives until another game is launched, so its files are there
to start by hand.

**`.dosc` and DOS.YML.** A `.dosc` beside the package with its name
(`Liero.dosc` next to `Liero.dosz`) goes over the package's files: the
game's settings files from its setup program take the place of the
package's. Its IPS, BPS and VCDIFF (xdelta) patches, by the name of the
file they patch or as `GAME.EXE.ips`, are applied to the package's files
(XOR patches aren't; the log says so). A `DOS.YML` in the package or the
`.dosc` gives the profile its CPU speed (`cpu_year`, `cpu_cycles` and their
`max` forms, held at that speed), CPU, memory, video card, sound card and
synthesizer, the program to start (`run_path`), an image to mount
(`run_mount`) or boot (`run_boot`), the keys pressed as it starts
(`run_input`, see [Keys at the start](CONFIGURATION.md#keys-at-the-start))
and its gamepad mapping (`input_pad_*`, `input_wheel_*`, see [Gamepad
mappings](CONFIGURATION.md#gamepad-mappings)). Loading or importing the
`.dosc` itself loads its game.

**Ways to start it.** A `.dosc`'s launch configurations, its `[Setup
Program]`, `[Ship Editor]` or `[General MIDI Music]` folders, are offered
as the game is launched: the window lists the game and the other ways to
start it, tools such as the setup program marked. Folders named for a
combination (`[MIDI + German]`) are options to choose with Left and Right
on the game's row. A tool's end offers the choice again, its changes kept
with the game's.

### An operating system

A `[rust-dos]` section, which other emulators leave alone, can name an
installed operating system for the game:

```
[rust-dos]
os=win98se

[autoexec]
...
```

The system's hard disk image (`win98se.img` or `.vhd` from the package's
[automount folder](#the-automount-folder), or else from the OS images
folder, see [Operating systems by name](CONFIGURATION.md#operating-systems-by-name))
is booted as the first hard disk and the package is its D:. The image is
left as it is: what the system writes, the game's install included, goes
to a delta file in the game's saves folder. Commands that would run
before the boot are left out (the log says which).

A package that holds only a hard disk image (a `.vhd` or `.img`, with no
programs beside it) is the booted system's second hard disk instead of a
disk made of its files: Windows sees the image's own partition as D:, and
what it writes there goes to a delta file in the saves folder too, so the
package can sit on a read-only share.

The name can also be an archive (`.dosz`, `.zip`, `.7z`) or a folder in
the OS folder, an installed Windows 3.1 say: a system of files that runs
on rust-dos's DOS rather than a disk to boot. It is C:, the package is D:
(or the first letter after it that the automount folder leaves free),
and the commands run there, starting on D: (`WIN D:\GAME.EXE`). What the
system writes goes to the game's saves folder, as the package's changes
do. A DOSBox configuration with DOSBox's S3 (`machine=svga_s3`, or no
`machine`, its default) gives the system `machine=svga_s3`: a Windows
set up in DOSBox has the S3's driver.

`machine=` in the `[rust-dos]` section picks the display adapter over
what the import makes of DOSBox's, `svga_s3virge` for a Windows set up
with the ViRGE's driver say, as any of rust-dos's own settings there do
(see [Packages made for DOSBox](#packages-made-for-dosbox)).

A package without a configuration of its own runs in the system the
libretro core's **Boot OS** option names, in the same way.

**A game installed in the system.** A game that has to be installed into
Windows can ship its install as `automount/c.vhd`: a *differencing* VHD,
which holds only the sectors the install changed and names the system's
image as its parent. Rust-DOS boots `c.vhd`, reading every sector it
doesn't hold from the system's image. The image stays as it is, and
everyone keeps their own copy of the system: the package carries only the
game's part.

To make one, convert the installed system's image to a VHD if it isn't one
(`qemu-img convert -O vpc -o subformat=dynamic,force_size=on win98se.img
win98se.vhd`), put it in the OS images folder, and make the differencing
image over it:

```
VBoxManage createmedium disk --filename c.vhd --diffparent win98se.vhd --format VHD
```

Then install the game into it: mount `c.vhd` by its host path at the
Rust-DOS prompt while no game runs, so that it is written in place
(`IMGMOUNT E /home/me/c.vhd`), or boot it (`IMGMOUNT 2 /home/me/c.vhd`,
then `BOOT -l C`) to install a Windows game.
Windows Disk Management and Hyper-V make differencing VHDs too.

The parent is found by the name `c.vhd` gives it: beside `c.vhd`, then in
the OS images folders, then any VHD there with the id `c.vhd` records for
its parent. A parent with another id (a different install of the same
system, or the same one changed since) is refused: the sectors `c.vhd`
holds would not fit it. A `c.vhd` that isn't the changes to the system
`os=` names is left out with a warning, and the system boots on its own.

### The automount folder

A folder called `automount` at the package's root holds disks that are
mounted by their names, before the configuration's commands run. Only
the entries at its top count:

| Name | Drive |
|---|---|
| `c.vhd`, `c.img` | C:, a hard disk image. With `os=`, the changes to that system ([above](#an-operating-system)) |
| `d.vhd`, `e.img` | A hard disk image on that letter |
| `d.cue`, `d.iso`, `d.bin`, `d.chd`, `d.b6t`, `d.ccd`, `d.mds` | A CD-ROM drive with that disc |
| `d1.iso`, `d2.cue` | More discs in the same drive, in order of the number; Ctrl+F4 changes the disc |
| `d/`, `e1/` | A folder as a CD |
| `e.hd/` | A folder as a hard drive |
| `a.img`, `a1.img`, `b.ima` | Floppies in A: and B:, Ctrl+F4 changing them |
| `d[GAME CD].iso` | A label in brackets is the drive's volume label |

The number can also follow the extension, as in `d.iso1`. A CUE sheet's
track files (`d.bin` beside `d.cue`) belong to its disc, and so do the
`.img` and `.sub` named as a CloneCD descriptor (`d.img` beside
`d.ccd`). Everything else in the folder (`win98se.vhd`, a `win311`
folder, a `.dosz`) is a system that `os=` can name; the package's own
system comes before one of that name in the OS images folder.

- With a C: in the folder, the package itself is no drive: it only holds
  the folder. Without one, the package is C:, as always.
- A letter has one kind of drive. A disc that is a folder can't be one of
  several discs; it is left out when there are images on the letter.
- A drive the configuration mounts itself (`IMGMOUNT D ...`) stays, and
  the folder's drive on that letter is left out.
- In a booted system, the first other hard disk image is the second hard
  disk; the machine has two, so further ones are left out. Discs stay CDs.
- The browser version reads the folder too, but C: is the page's own
  disk there, so the folder's C: goes in the first free drive from D:.
  What programs write to a folder that is a hard drive is kept in the
  browser's storage ([images in the
  archive](web/README.md#images-in-the-archive)).

The log lists what was left out and why.

### Which disc images go in drives

Rust-DOS decides which of a package's disk and CD images are drives by
one rule, whether the package is dropped on the program, added as a
game, or loaded in the browser version (see its
[README](web/README.md#images-in-the-archive) for what differs there):

1. A `[drives]` section in the package's `rust-dos.conf` names them.
   An empty one keeps every image a file on C:.
2. Otherwise the [automount folder](#the-automount-folder) names them.
3. Otherwise the package's one disc image goes in a drive: a CD image
   in D: (or the first free drive after it), a `.vhd` as a hard disk
   there. The log says which image went in which drive.

The pick in step 3 looks only at files whose extension game data doesn't
use: `.cue`, `.bdn`, `.ccd`, `.mds`, `.b5t`, `.b6t`, `.iso`, `.chd` and
`.vhd`, and GOG's `.ins` or `.inst` beside the `.gog` of its name,
anywhere in the package but the automount folder. A game's `.bin`,
`.img` or `.dsk` data files stay files. One disc's files with the same
name in one folder (`GAME.CUE` and `GAME.CCD`) are one image. With two
or more images, none goes in a drive, and the log names them: a
`[drives]` line or the automount folder then says which to mount.

In the program, step 3 is skipped for a package made for DOSBox, a
`.dosz` whose DOS.YML mounts drives, a package whose `[autoexec]` or
`[launch]` mounts drives itself (`MOUNT`, `IMGMOUNT`, `REMOUNT`), and an
archive of a hard disk image with no programs beside it, which is that
disk as C: already.

### Saves and the write overlay

The package is never written to. Anything the game writes, renames or
deletes goes to `saves/<profile>/<drive letter>` next to the `games` folder,
and the game sees the package with those changes on top. That folder holds
the game's saved games and setup changes, so it's the one to back up or
sync between computers. R on the Games page deletes it, putting the game
back to how the package has it.

A disk image in the package isn't copied out when the game writes to it:
its changes go to `<image name>.rdelta` in that folder, a block at a time.
A second image with the same file name, in another folder, has its changes
in `<image name>.2.rdelta`.

For a folder package, `overlay=false` in `[game]` lets the game write into
the folder itself. An archive can't be written to, so its changes always go
to the saves folder.

A delta file only fits the image it was made over. When the image
changes (a new version of the package, a system in the OS images folder
installed again, another system named in `os=`), the delta is renamed to
`<image name>.rdelta.stale-<date>` and the game starts from the image as it
is now; the log says so. Nothing is deleted, so a delta set aside by
mistake can be renamed back.

One Rust-DOS at a time plays a game: a second one that launches it while
the first plays is refused, as both would write into its saves folder.

## Building a package

1. **Put the game in a folder.** Copy the installed game, the way it
   runs from C:, into a new folder named after the game.
2. **Add the CD, if there is one.** Copy the CD image into it, for
   example into a `CD` folder. A CUE sheet with its BIN files, an ISO, a CHD, or
   the CD's files as a folder all work.
3. **Add the manuals.** Make an `EXTRAS` folder and put the PDFs and
   pictures in it, named the way they should be listed.
4. **Write `rust-dos.conf`.** Set the game's name, the settings it needs,
   the CD drive and the commands that start it (see [above](#the-packages-rust-dosconf)).
5. **Try it as a folder.** Drop the folder onto the Rust-DOS window. It
   becomes a game on the Games page and starts. Check that the game runs,
   finds its CD, and that Ctrl+Shift+M shows the manuals. While you're
   still changing things, put `overlay=false` in `[game]` to see the game's
   files change in the folder, and take it out again before packing. The
   profile is made from `rust-dos.conf` once: after changing it, delete
   the game on the Games page (Del) and drop the folder again.
6. **Pack it.** Zip the folder:

   ```sh
   cd ~/packages
   zip -r -0 "Pool of Radiance.zip" "Pool of Radiance"
   ```

   or make a 7z archive:

   ```sh
   7z a -ms=off "Pool of Radiance.7z" "Pool of Radiance"
   ```

   On Windows, *Send to > Compressed (zipped) folder* works too.

**Compression:** Rust-DOS reads stored (uncompressed) zip files straight
from the archive. A compressed file is unpacked into memory the first time
the game opens it, and stays there. That's fine for game files, but a
650 MB CD image takes a lot of memory and time. Store CD and disk images
uncompressed: `zip -0` stores everything, and `zip -n .bin:.iso:.img:.chd`
stores just those files. A CHD is compressed already, a hunk at a time as
it is read, so a stored CHD is the smallest CD image that costs no memory.
In a 7z archive, every file in a solid block is unpacked together, so turn
solid mode off (`-ms=off`). Zip archives are the better choice for big games, and they're what RetroAchievements knows
games by.

Zip64 archives (bigger than 4 GB) work. Encrypted archives don't.

## Using a package

Every way of opening a package makes a game profile for it in the `games`
folder the first time, and finds that profile again after:

* **Drop it** onto the Rust-DOS window. The game starts.
* **On the command line:** `rust-dos --import "Pool of Radiance.zip"`
  makes the profile and starts the game. After that, `rust-dos --game
  "Pool of Radiance"` starts it.
* **On the Games page:** choose *+ Import a game's package, a GOG game or
  DOSBox .conf...* and pick the package. Enter starts the game.
* **In RetroArch:** load the zip, 7z archive or folder as content.

The profile points at the package where it is, so keep the package there.
If you move the package, delete its profile (Del on the Games page) and
open it again; the saves stay, as long as the profile's name doesn't
change.

The profile remembers what it was made from: the package's
`rust-dos.conf`, or its DOSBox configuration, `.dosc` and `DOS.YML`. When
you open the package again after changing one of them, the profile is made
again under the same name, and its saves stay; settings you changed in the
profile itself are then replaced. RetroArch opens the package each time
it loads it; in the Rust-DOS program, drop or import the package again
(launching the profile from the Games page uses it as it is). The `EXTRAS` folder is read every
time the manuals are shown, so new files there show up straight away.

You can also mount a package, or a folder or image inside one, by hand:

```
MOUNT C "~/packages/Pool of Radiance.zip" -overlay ~/saves/pool
MOUNT D "~/packages/Pool of Radiance.zip/CD/POOL.CUE"
```

Without `-overlay`, a drive from an archive is read-only.

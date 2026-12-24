# Tutorials: setting up a game

These tutorials show you how to get a DOS or Windows game running and
save its setup for next time. You can use the settings window or adapt
one of the example configuration files.

Rust-DOS starts with a set of defaults called the **base configuration**.
A **game profile** remembers where a game lives, how to start it and
which settings to change for that game. For example, you can turn up
the sound for one quiet game. When you quit, the old volume returns.

* [Read how the examples work](#before-you-start-commands-files-and-drives)
  first: what to do with a command, a block of settings and a path.
* [Set up your first game](#your-first-game-in-the-settings-window)
  entirely in the settings window.
* [Run a Windows game that is already installed on your
  PC](#a-windows-game-installed-on-your-pc), step by step.
* [Find a tutorial for your game](#which-tutorial) if you have a disc
  image, need a particular graphics card or prefer a ready-made example.
* [Set up a portable collection](#using-a-portable-collection) if you
  want to take your games and settings with you on a USB drive.

## Before you start: commands, files and drives

The tutorials show three kinds of example. Here is what to do with each.

**A command**, a line that starts with `rust-dos`, such as:

```sh
rust-dos --game doom
```

You type it in a terminal and press Enter. On Windows, open the Start
menu, type `PowerShell` or `Terminal` and open it. The Windows
installer (the `.msi`) puts `rust-dos` on the PATH, so the command works
from any folder. If Windows says it doesn't know `rust-dos`, type the
program's full path in its place. After the installer, that is:

```sh
& "C:\Program Files\rust-dos\rust-dos.exe" --game doom
```

If you unpacked Rust-DOS from a zip, use the folder you unpacked it to
instead, such as `& "D:\Tools\rust-dos\rust-dos.exe" --game doom`.
`&` is needed in PowerShell only; leave it out in Command Prompt.

On Linux, only the `.deb` package puts `rust-dos` on the PATH. With the
`.tar.gz`, type `./rust-dos` in the folder you unpacked it to, and with
the AppImage, type its path. With the Flatpak, type `flatpak run
io.github.dividebysandwich.rust-dos`. On macOS, type the path of the
program inside the app:
`/Applications/rust-dos.app/Contents/MacOS/rust-dos`, or wherever you
put `rust-dos.app`.

You can also put the part after `rust-dos` in a desktop shortcut on
Windows: right-click the shortcut, choose Properties, and add it to the
end of **Target**, after the closing quote.

**A block of settings**, which starts with a line in square brackets:

```ini
# games/doom.conf
[game]
name=Doom
```

This is the text of a file. The comment on its first line says which
file: here `doom.conf` in the `games` folder of Rust-DOS's
configuration folder. On Windows, that is
`%APPDATA%\rust-dos\games\doom.conf`. To get there, press **Win+R**,
type `%APPDATA%\rust-dos` and press Enter. Create the `games` folder
if it isn't there. Make the file in Notepad and paste the text. In
**Save as**, set **Save as type** to **All files**, so Notepad doesn't
add `.txt` to the name, and **Encoding** to **UTF-8**: Rust-DOS skips a
profile in another encoding that has a letter such as `ü` in it. You
write a profile only once: after that, you start the game with
`rust-dos --game doom`, or from the **Games** page of the settings
window (**Ctrl+F12**).

**A path**, such as `~/game-files/doom/installed` or
`C:\GOG Games\Some Game`. These are examples: replace each with the
folder or file on your own computer. `~` is your home folder on Linux
and macOS. On Windows, write the usual path, such as `D:\Games\Doom`.
Put a path with spaces in quotes: `C="D:\My Games\Doom"`.

### Drive C: in the emulator is a folder you choose

The emulated PC has its own drives, and they aren't your computer's
drives. A profile's `[drives]` section says which folder on your
computer each emulated drive shows. With

```ini
[drives]
C=D:\Games
```

the emulator's drive C: shows the contents of your folder `D:\Games`.
A game in `D:\Games\Doom` is then in `C:\Doom` inside the emulator,
and that is the path you give for it in the profile's other sections.
The same goes for a Windows game: its program, its registry keys and
its own settings files name the emulator's drives, never your
computer's.

Your computer's own C: drive is fine as the source: `C=C:\Games` makes
the emulator's C: show your `C:\Games` folder. It doesn't give the game
your whole C: drive, only that folder and what is in it.

## Your first game in the settings window

Start Rust-DOS by itself and press **Ctrl+F12**. Click **Games** or use
**Tab** to reach it. You can do everything here without editing a file.

### Add a game

Choose the option that fits your game. Rust-DOS saves the profile as
soon as you create it.

* **Game package, GOG installation or DOSBox setup.** On **Games**
  choose **+ Import**, then select the package, installation folder or
  DOSBox configuration. Rust-DOS makes a profile for you.
* **Windows game you just installed.** Select the game's program when
  Rust-DOS offers to make a profile and press **Enter**. If you skipped
  the offer, expand its group under **Installed in Windows**, highlight
  the game and press **A**. The new entry under **Game profiles** is
  separate from the Windows shortcut.
* **DOS game in a folder.** On **Drives**, select **C:** and press
  **Enter** to choose the game folder, or use **+ Mount a drive** for
  a free letter. Make any game-specific changes now. Leave **F2** alone
  until you have a profile running. On **Games** choose **+ New game
  from the current settings**. For Doom with `DOOM.EXE` at the root of
  C:, enter `Doom` for **Name**, `C:\` for **Directory** and `DOOM` for
  **Command**. Choose **Create**. Use the drive letter you mounted.

A profile made from your current settings or from an installed Windows
game is short because it holds only what the game changes. An imported
one also has the settings of the package or DOSBox configuration it came
from. Every setting that isn't in the profile still comes from your main
configuration, usually `rust-dos.conf`, so you don't need to copy
anything from it. If the game doesn't start, see
[below](#a-profile-looks-almost-empty-or-doesnt-start-the-game).

### Start the game and save your preferences

1. On **Games**, select the entry under **Game profiles** and press
   **Enter**. Highlighting a profile by itself leaves your settings
   unchanged.
2. While the game runs, press **Ctrl+F12**. Open **Mixer** and try
   changing **Master**. Press **F2** to save the volume for this game, then
   close the settings window to resume play.
3. Quit the game normally. Rust-DOS restores your previous settings and
   drives. Start the profile again to hear the volume you saved.

**Want to change a setting for one game only?** Start that game's
profile first, as in step 1, then press **Ctrl+F12**, change the
setting and press **F2**. While a profile runs, F2 saves into that
profile's file. Without one running, F2 saves into the base file, and
the change applies to every game.

**Want to see what a game changes?** Start its profile and open the
settings window. Values that the profile sets are light blue and marked
*this game*, and the rest come from your main configuration. To go back
to the main configuration's value for one, select it, press **R**, then
press **F2**. Picking the same value by hand isn't enough: the profile
keeps it, whatever you change in the main configuration later.

**Want to change a profile's drives?** Open its file in the `games`
folder in a text editor and change the lines under `[drives]`: one
line for each drive, the letter, `=` and the folder or image on your
computer. A CD image's line ends in `cdrom`:

```ini
[drives]
C=D:\Games\Doom
D=D:\Games\Doom\disc.iso cdrom
```

Save the file and start the profile again.

**Want to change a default for all your games?** Open the settings
window before starting a profile, make the change and press **F2**.
Games with their own value for that setting will keep it.

If you're unsure where a change will go, open **Games** and press **C**.
With **Single config**, F2 saves to the base file. With **Merged config**,
the game profile overrides some of the base settings. Look for **Profile
(F2 saves here)** to see which profile you're changing.

* [How settings combine](#which-settings-win-and-where-f2-saves)
* [Turning off update checks](#turning-off-update-checks)

### A profile looks almost empty, or doesn't start the game

A short profile is normal: settings it doesn't list come from your main
configuration. Rust-DOS reads that file when it starts, so quit and
start it again after you edit the file in a text editor. If the game
runs from the DOS prompt but not from its profile, check these:

* **How you start it.** Select it on **Games** and press **Enter**, or
  use `rust-dos --game doom`. Passing the profile with `-c` makes it the
  only configuration, and your main one isn't read.
* **Which main configuration is in use.** With no profile running, open
  **Games** and press **C**: the file that F2 saves to is your main
  configuration. While a profile runs, the same screen shows the file
  its other settings come from as **Base**. If it isn't the one you set
  up, make your changes in the one it shows. You can also start Rust-DOS
  with your own file (`-c`), but outside [portable
  mode](#using-a-portable-collection) it then looks for profiles in the
  `games` folder beside that file, so move the profile there.
* **The start commands.** `[autoexec]` in the profile needs the commands
  you type at the prompt to start the game, such as `C:`, `CD \DOOM`
  and `DOOM`. A Windows game's profile can have `[launch]` instead. A
  profile with neither doesn't start.
* **The drives.** `[drives]` in the profile needs the game's folder and
  its CD images, as in the example above.

If you want a profile that doesn't follow later changes to your main
configuration, [make a full
copy](CONFIGURATION.md#a-profile-with-every-setting).

## Which tutorial

Find your game in the table. The examples include configurations you
can copy and adapt. Replace the sample paths with your own.
[Where the files go](#where-the-files-go) shows a complete folder layout.
Each tutorial links to the settings it uses in
[CONFIGURATION.md](CONFIGURATION.md).

| The game | Tutorial | What you need besides the game |
|---|---|---|
| A DOS game in a folder | [From a folder](#a-dos-game-from-a-folder), then [in a profile](#a-dos-game-in-a-profile) | Nothing |
| A DOS game in a zip or 7z | [From a zip](#a-dos-game-from-a-zip-or-7z-archive) | Nothing |
| A GOG DOS game, or one set up for DOSBox | [From GOG or DOSBox](#a-game-set-up-for-dosbox-or-gog) | Nothing |
| A DOS game on CD | [From a CD image](#a-dos-game-on-a-cd-image) | An image of the CD (CUE/BIN, ISO, CHD...) |
| A DOS game on floppy disks | [From floppy images](#a-dos-game-on-floppy-images) | An image of each disk |
| A DOS game with MIDI music | [Better music](#better-music-general-midi-mt-32-sound-canvas) | A SoundFont or the ROMs for your chosen synthesizer |
| A DOS game with a 3dfx version | [With a 3dfx card](#a-dos-game-with-a-3dfx-card) | Nothing, or 3dfx's `GLIDE2X.OVL`, which the settings window downloads |
| A Windows 95 or 98 game on CD | [Installed from a CD image](#a-windows-95-or-98-game-installed-from-its-cd-image) | An image of the CD |
| A Windows game on CD that the almanac has | [With the almanac's settings](#a-windows-game-from-its-cd-image-with-the-almanacs-settings) | An image of the CD |
| A DOS or Windows game whose installer is a file you downloaded, with no CD | [Its installer is a file](#a-game-whose-installer-is-a-file) | An empty folder to install it into |
| A Windows game already installed on your PC, from GOG or anywhere else | [Installed on your PC](#a-windows-game-installed-on-your-pc) | Its registry keys, for some games |
| A Windows 3D game that wants a GeForce-class card, or that a Voodoo3 doesn't run | [On the ToadForce](#a-demanding-windows-3d-game-toadforce) | Nothing |
| A Windows game that needs a real Windows driver, or a part of Windows the built-in one doesn't have | [On a Windows 98 image](#a-windows-game-on-a-windows-98-image-with-its-cd-image) | A Windows 98 SE CD, and an image with Windows installed on it |
| A Windows 98 game that needs a Voodoo2 | [On a Voodoo2](#a-windows-98-game-on-a-voodoo2) | A Windows 98 image and the Voodoo2 driver |

DOS games run on Rust-DOS's own DOS. Windows games run on its built-in
Windows first: it needs no copy of Windows, and most of the Windows
tutorials use it. A game that needs a real Windows driver, or a part of
Windows the built-in one doesn't have, runs on a real Windows 98
installed on a disk image, which takes a Windows CD and an hour or so
of setting up ([win9x-howto.md](docs/win9x-howto.md)).

Before you write settings by hand, check whether
[almanac.rust-dos.com](https://almanac.rust-dos.com) has the game: the
settings window's *Fetch settings from Almanac* puts other players'
settings in place ([compatibility.md](docs/compatibility.md#the-almanac-first)).
[compatibility.md](docs/compatibility.md) lists what particular games need
beyond the tutorials here.

## Where the files go

A game with a profile has files in two places: the profile in
Rust-DOS's configuration folder, and the game's own files (its CD image,
the folder that becomes drive C:) in a folder you choose. The
default configuration folder for an ordinary installation depends on
your system.

| System | Configuration folder |
|---|---|
| Windows | `%APPDATA%\rust-dos\` |
| Linux | `~/.config/rust-dos/` (or `$XDG_CONFIG_HOME/rust-dos/`) |
| Linux, the Flatpak | `~/.var/app/io.github.dividebysandwich.rust-dos/config/rust-dos/` |
| macOS | `~/Library/Application Support/rust-dos/` |

For the game on a CD image [below](#a-dos-game-on-a-cd-image), the files
on Linux are:

```
~/.config/rust-dos/            the configuration folder
├── rust-dos.conf              base settings, created on first start
├── games/                     created when you add a profile in the UI
│   └── descent2.conf          the game's profile, the file in the tutorial
└── saves/
    └── descent2/              what the game writes (overlay=true), created by Rust-DOS

~/game-files/descent-2/        the game's own files: any folder works
├── disc.cue, disc.bin         the CD image
└── installed/                 the game's drive C:: create it yourself, empty
```

and the game starts with:

```sh
rust-dos --game descent2
```

On Windows the profile is `%APPDATA%\rust-dos\games\descent2.conf`, and
the game's files can be in `D:\Games\Descent 2`, say.

- **The profile** goes in the `games` folder of the configuration
  folder, never beside the game's files. `--game` takes its file name
  without `.conf` (`descent2`), or the `name=` in its `[game]`. Its
  comment line in each tutorial (`# games/descent2.conf`) gives the
  path in the configuration folder. The Games page of the settings
  window (Ctrl+F12) lists the profiles and starts them too.
- **The game's files** are named in the profile's `[drives]`, with full
  paths or paths from `~`, your home folder. A relative path is taken
  from the `games` folder, not from the folder you start Rust-DOS in.
  On Linux the case of each letter counts (`Sorry.iso` and `sorry.iso`
  are two files). A path with spaces goes in quotes, and on Windows
  either kind of slash works: `C=D:\Games\Doom` or
  `C="D:/My Games/Doom"`.
- **The game's `installed` folder** in this example is its hard disk.
  The separate `installed` folder in the library holds Windows shortcut
  records and icons. Leave that one in place. The game sees its own folder
  as drive C:, and its installer copies the game into it. Create it
  yourself before the first start, as an empty folder, in your file
  manager or with `mkdir -p ~/game-files/descent-2/installed`
  (`mkdir "D:\Games\Descent 2\installed"` on Windows). Rust-DOS doesn't
  create it. A game that is installed already needs no new folder:
  its profile's `C=` names the folder that holds it ([a Windows game
  installed on your PC](#a-windows-game-installed-on-your-pc)). Any
  name works for the folder, as long as the profile's `C=` line names
  it.
- **A CD image** goes in the profile, on a `[drives]` line that ends in
  `cdrom` (`D=~/game-files/descent-2/disc.cue cdrom`).
- **`--game` starts the profile.** The `-d` option only sets drive C:
  and reads no profile, so `rust-dos -d disc.iso` starts without the
  profile's drives and commands. Leave `-d` out with `--game`, as the
  profile mounts the drives.

If you specify `--config`, Rust-DOS reads that file alone or reports an
error if it is missing. Otherwise an ordinary installation looks for
`rust-dos.conf` in the folder you start it from, beside the program and
in the user configuration folder, in that order. It stops at the first
one it finds and keeps `games` and `saves` beside it. The first lines of
the [log](REFERENCE.md#log-file) name that file.

On a removable drive, [portable mode](CONFIGURATION.md#portable-mode)
shares one library even when each game has its own `--config` file.

## A DOS game from a folder

The quickest way to try a game. Start Rust-DOS with the game's folder as
drive C:

```sh
rust-dos -d ~/game-files/doom/installed
```

and type the game's program at the prompt (`DOOM`). On Windows and
Linux, dropping the folder onto the program's icon does the same: it
becomes C: (unless the configuration's C: is a disk image or a drive
boots). Or start Rust-DOS with no options and drop the folder onto its
window: it is mounted on the first free drive from D:, which the
message names, so type `D:` first. `DIR` lists the files, and the
program to start is usually the `.EXE` or `.BAT` named after the game.

Many games need their setup run once (`SETUP` or `INSTALL`) to choose
the sound card. The defaults that setup programs offer work: a Sound
Blaster 16 at port 220, IRQ 7, DMA 1 (high DMA 5), and the Gravis
Ultrasound at 240.

Leave `cycles` at `auto`, the default. It finds the speed the game
needs. Set a number only for a game that runs too fast, and Ctrl+F11 and
Ctrl+Shift+F11 to find it.

## A DOS game in a profile

A profile starts the game with one command, and keeps what it writes
(saved games, the setup's choices) apart from the game's folder:

```ini
# games/doom.conf
[game]
name=Doom
overlay=true

[drives]
C=~/game-files/doom/installed

[autoexec]
C:
DOOM
```

```sh
rust-dos --game doom
```

`overlay=true` writes the game's changes to `saves/doom` beside the
`games` folder instead of its folder; **R** on the Games page deletes
them. When the game quits, Rust-DOS is back at its prompt with the
drives as they were.

To do this in the settings window, follow
[Add a game](#add-a-game). Enter the command that starts the game in
the **Command** field. Rust-DOS keeps the settings you changed and
the drives you mounted.

See: [game profiles](CONFIGURATION.md#game-profiles),
[`[drives]`](CONFIGURATION.md#drives).

## A DOS game from a zip or 7z archive

Drop the archive onto the window, or:

```sh
rust-dos --import ~/game-files/keen.zip
```

The archive becomes drive C: and a profile on the Games page, read
where it is: it is never unpacked or changed, and what the game writes
goes to its saves folder. If the archive holds one program (setup and
install programs aside), it starts; otherwise the prompt waits on C:.

To give the game settings and start commands, put a `rust-dos.conf` at
the archive's root:

```ini
# rust-dos.conf inside keen.zip
[game]
name=Commander Keen 4

[emulator]
cycles=10000

[autoexec]
C:
KEEN4E
```

Paths in it are relative to the archive's root, so a CD image inside the
archive is `D=CD/GAME.CUE`.

See: [game packages](GAME-PACKAGES.md#game-packages).

## A game set up for DOSBox or GOG

A GOG DOS game, a folder with a `dosbox.conf`, or an eXoDOS game:

```sh
rust-dos --import "C:\GOG Games\Ultima Underworld"
```

or drop the folder (or the `.conf` file) onto the window. Rust-DOS reads
the DOSBox configuration, makes a profile with its CPU, memory, video
and sound settings, its drives (CD images too) and its commands, and
starts the game. From then on it is on the Games page. What doesn't
come across is listed in the [log](REFERENCE.md#log-file).

A GOG game that is a Windows program gets a profile for the built-in
Windows instead
([a GOG game](#a-gog-game)).

See: [game profiles](CONFIGURATION.md#game-profiles).

## A DOS game on a CD image

Mount the image as a CD-ROM drive, and install the game to C: once:

```ini
# games/descent2.conf
[game]
name=Descent II
overlay=true

[drives]
C=~/game-files/descent-2/installed
D=~/game-files/descent-2/disc.cue cdrom

[launch]
game=C:\DESCENT2\DESCENT2.EXE
installer=D:\INSTALL
```

```sh
rust-dos --game descent2
```

[Where the files go](#where-the-files-go) shows where each file of this
game is. The game's files have a folder of their own,
`~/game-files/descent-2` here: `installed` in it is drive C:, and the disc
image sits beside it, so it doesn't show up on C:. Create `installed`
yourself, as an empty folder, before the first start
(`mkdir -p ~/game-files/descent-2/installed`): Rust-DOS doesn't create it.
`[launch]` names the game's program and its installer
([`[launch]`](CONFIGURATION.md#launch)): while `C:\DESCENT2\DESCENT2.EXE`
isn't there, the first start runs `INSTALL` from the CD, which installs
the game into it, and every start then runs the game. Install to
`C:\DESCENT2` so `game=` finds it. CD audio tracks play from the image.

Images that work: a CUE sheet with its BIN files (or with WAV, MP3, OGG or
FLAC tracks), an ISO, a CHD, a CloneCD `.ccd`, an Alcohol 120% `.mds`, a
BlindWrite `.b5t` or `.b6t`, and GOG's `.ins` and `.gog`. For a game on
several CDs, list them all on the line (`D=~/game-files/my-game/disc1.cue
~/game-files/my-game/disc2.cue cdrom`) and press Ctrl+F4 to change discs. A
copy-protected disc may need an image that keeps more than an ISO does
([copy-protection.md](docs/copy-protection.md)).

See: [CD images](CONFIGURATION.md#cd-images).

## A DOS game on floppy images

```ini
# games/monkey.conf
[game]
name=The Secret of Monkey Island
overlay=true

[drives]
C=~/game-files/monkey-island/installed
A=~/game-files/monkey-island/disk1.img ~/game-files/monkey-island/disk2.img ~/game-files/monkey-island/disk3.img ~/game-files/monkey-island/disk4.img

[autoexec]
A:
INSTALL
```

```sh
rust-dos --game monkey
```

Create the `installed` folder yourself, empty, before the first start
(`mkdir -p ~/game-files/monkey-island/installed`): it is drive C:, and the
installer copies the game into it. The images go in A: one after the
other: Ctrl+F4 puts the next one in when the installer asks for it. After
the install, change the `[autoexec]` to start the game from C:.

See: [mounting drives](CONFIGURATION.md#mounting-drives),
[disk images](CONFIGURATION.md#disk-images).

## Better music: General MIDI, MT-32, Sound Canvas

Choose *General MIDI* or *Roland MPU-401* in the game's setup, at port
330. With nothing more set, the music plays on the Gravis Ultrasound
patches built into Rust-DOS. For another sound, add one of these to the
profile or to `rust-dos.conf`, and choose *Roland MT-32* in the setup
for the MT-32:

```ini
[sound]
# A General MIDI SoundFont of your choice
soundfont=~/soundfonts/GeneralUser.sf2
```

```ini
[sound]
# A Roland Sound Canvas SC-55: the settings window's Sound page downloads
# its ROMs, after asking
midisynth=sc55
```

```ini
[sound]
# A Roland MT-32, for Sierra and LucasArts games from 1988 to 1992:
# the ROMs go in mt32-roms in Rust-DOS's configuration folder
midisynth=mt32
```

The MT-32 needs munt's library: it comes with the Windows download and
the Flatpak, and is `munt` on Arch (from the AUR) and `brew install
mt32emu` on macOS. Debian and Ubuntu have no package of it: build it from
[munt's source](https://github.com/munt/munt), and set `mt32lib` to its
path if Rust-DOS doesn't find it.

See: [`[sound]`](CONFIGURATION.md#sound).

## A DOS game with a 3dfx card

DOS games with a 3dfx version draw through Glide on a Voodoo Graphics.
Tomb Raider with the 3dfx patch from the Tomb Raider Gold CD
(`3DPATCH\3DFX\TOMB.EXE`, copied into the game's folder):

```ini
# games/tombraider-3dfx.conf
[game]
name=Tomb Raider (3dfx)
overlay=true

[emulator]
voodoo=true
cpu=pentium
# Draw the card's picture again with OpenGL at three times its
# resolution; voodoo_renderer=software draws it as the card did
voodoo_scale=3

[drives]
C=~/game-files/tomb-raider/installed
D=~/game-files/tomb-raider/disc.cue cdrom

[autoexec]
C:
CD \TOMBRAID
TOMB
```

```sh
rust-dos --game tombraider-3dfx
```

For a game made for the Voodoo2 (one that brings the Voodoo2's
`GLIDE2X.OVL`, or Glide 3), add `voodoo_model=voodoo2`. A game that says
it can't find `GLIDE2X.OVL` wants 3dfx's DOS overlay, which doesn't come
with Rust-DOS: open the settings window (Ctrl+F12), and on the Emulator
page choose *Download Glide's DOS overlay...*. It fetches the overlay of
the card you picked; the Voodoo Graphics and the Voodoo2 each have
their own.

The `voodoo_scale` line is optional. By default your graphics card draws
the 3D picture again at `voodoo_scale` times the card's resolution (640x480
for Tomb Raider): 2, the default, gives 1280x960, 3 gives 1920x1440 and 4
(the most) gives 2560x1920. Add `voodoo_msaa=4` to smooth the jagged edges
of the 3D shapes as well. With `voodoo_renderer=software` Rust-DOS draws
the picture itself at the card's resolution, as the real card did.

Your graphics card does this through OpenGL 3, which a graphics card or
chip made in the last fifteen years has once its maker's driver is
installed. Where OpenGL 3 isn't there (Windows' Basic Display Adapter,
the browser version), the game still runs: Rust-DOS draws the picture at
the card's resolution, `voodoo_scale` and `voodoo_msaa` do nothing, and a
`[DISPLAY]` line at startup says why.

See: [3dfx.md](docs/3dfx.md), [the 3dfx OpenGL
renderer](CONFIGURATION.md#the-3dfx-opengl-renderer).

## A Windows 95 or 98 game installed from its CD image

The built-in Windows runs the game's own setup the first time, from the
CD image, and the game after it:

```ini
# games/ei.conf
[game]
name=Enemy Infestation
windows=builtin
overlay=true

[emulator]
machine=svga_voodoo3
cpu=pentium_ii
windows_version=98se

[drives]
C=~/game-files/enemy-infestation/installed
D=~/game-files/enemy-infestation/disc.iso cdrom

[launch]
game=C:\Program Files\Enemy Infestation\EI.EXE
installer=D:\SETUP.EXE
```

```sh
rust-dos --game ei
```

The files go as [where the files go](#where-the-files-go) shows for the
DOS game: the profile is `games/ei.conf` in the configuration folder
(`~/.config/rust-dos/games/ei.conf` on Linux), and the game's files are in
`~/game-files/enemy-infestation`. Create its `installed` folder yourself,
empty, before the first start
(`mkdir -p ~/game-files/enemy-infestation/installed`): it is drive C:, and
the setup installs the game into it. The CD image is mounted by the
profile's `D=` line, not by `-d`. The `[emulator]` lines are the ones
every Windows game wants: a Voodoo3 for Direct3D, OpenGL and Glide, a
Pentium II for the instructions games of the time use, and Windows 98 SE.
Add `memsize=128` for a 3D game from 1998 on.

`[launch]` names the game's program and its setup: rust-dos runs the setup
from the CD while the game's program isn't on C:, then the game
([`[launch]`](CONFIGURATION.md#launch)). `game=` is the path the setup
installs the program to, with its drive and the long names the setup shows,
spaces included. The 8.3 names (`PROGRA~1` for `Program Files`) work too.
The setup needs no `[autoexec]` lines: Windows programs get TMP and TEMP
naming `C:\WINDOWS\TEMP`, as on Windows 98, so a setup that starts from the
read-only CD still has a temporary folder it can write to. A setup that
doesn't run on the built-in Windows can be unpacked instead, or the game
copied from a PC where it is installed ([getting the game
installed](CONFIGURATION.md#getting-the-game-installed)).

If the game doesn't start, the [log](REFERENCE.md#log-file) says why, and
[when a game doesn't run](CONFIGURATION.md#when-a-game-doesnt-run) goes
through the usual causes. A game that wants 256 colours takes
`windows_color_depth=8`, and one that wants a 1024x768 desktop takes
`windows_resolution=1024x768` (the default is 800x600).

See: [Windows games](CONFIGURATION.md#windows-games),
[builtin-windows.md](docs/builtin-windows.md).

## A Windows game from its CD image, with the almanac's settings

When [almanac.rust-dos.com](https://almanac.rust-dos.com) has the game,
`rust-dos make-config` writes its profile from the CD image: the drives,
the setup, and the settings other players found best for it. The
almanac holds the machine's settings only, so the drives and the
commands come from `make-config`. The steps below run it on the command
line, and the settings window does the same ([in the settings
window](#in-the-settings-window), after them).

1. Put the CD image in a folder named after the game and its year, such
   as `~/game-files/Enemy Infestation (1998)/disc.iso`. `make-config`
   looks the game up in the almanac by that name and year. A game on
   several CDs keeps an image of each there: they go on D: in the order
   of their names, and Ctrl+F4 puts the next one in when the setup asks
   for it.
2. See what it would write:

   ```sh
   rust-dos make-config rust-dos ~/game-files/"Enemy Infestation (1998)" --dry-run
   ```

   On Windows, write the folder as `"D:\Games\Enemy Infestation (1998)"`.
   The profile it prints has the almanac's settings, with a comment at
   the top naming the almanac's page and what players wrote about the
   game. For a Windows game they go over the built-in Windows 98 SE, a
   Pentium II with 128 MB and a Voodoo3. When several of the almanac's
   games have the name, it lists them: give the one you mean with
   `--slug`, the last part of its page's address. A game the almanac
   doesn't have gets those defaults alone, and a line says so.
3. Check the setup it picked in the profile's last lines. Rust-DOS
   uses the almanac's installer when available. Otherwise it takes the
   program the disc's `AUTORUN.INF` opens, then looks for `SETUP.EXE`
   or `INSTALL.EXE`. On Enemy Infestation's disc, `AUTO.EXE` opens a
   menu. Add `--installer 'D:\SETUP.EXE'` to run the setup directly.
4. Check whether the almanac supplied the game's program in the
   `[launch]` section. To supply it yourself, add the path the emulated
   machine sees, such as
   `--game-program 'C:\Program Files\Enemy Infestation\EI.EXE'`.
   With both the installer and the game's program, skip step 7.
5. Write the profile, with the same options and without `--dry-run`. It
   is `games/enemy-infestation.conf` in the configuration folder, and
   `make-config` makes the empty `installed` folder beside the image,
   which is drive C:.
6. Start it with `rust-dos --game enemy-infestation`. The setup runs on
   the built-in Windows: answer it as you would on a PC, and keep the
   folder it offers. The profile has `overlay=true`, so what the setup
   installs goes to `saves/enemy-infestation/C` in the configuration
   folder, and `installed` stays empty. **R** on the Games page deletes
   the install, and the next start runs the setup again.
7. When the setup has ended, Rust-DOS lists the programs it installed:
   pick the one that starts the game. To do it on the command line
   instead, find the game's program under `saves/enemy-infestation/C`
   (`Program Files/Enemy Infestation/EI.EXE` here), and run
   `make-config` again with it and `--force`:

   ```sh
   rust-dos make-config rust-dos ~/game-files/"Enemy Infestation (1998)" \
       --installer 'D:\SETUP.EXE' \
       --game-program 'C:\Program Files\Enemy Infestation\EI.EXE' --force
   ```

   It replaces the profile with one whose
   [`[launch]`](CONFIGURATION.md#launch) section runs the setup only
   while the program isn't on C:. The settings in the profile, those you
   changed included, stay. An installer-only profile keeps its setup
   unless the almanac gives another. Use `--installer` to override it.

From then on, `rust-dos --game enemy-infestation` starts the game.

### In the settings window

The settings window makes the same profile without the command line:

1. Put the CD image in a folder named after the game and its year, as in
   step 1.
2. Start Rust-DOS, press **Ctrl+F12**, and on the Games page choose
   *+ Install a game from its CD images, with the almanac's settings*. Pick
   the folder, with *Use this directory*, or the image in it.
3. The window asks the almanac and shows what the profile will have:
   the game, its discs, the setup, the almanac's page its settings come
   from, and where the profile goes. When the almanac has several games
   of the name, it lists them: pick yours, or *None of these* for
   Rust-DOS's own settings. If the lookup fails, choose *Use local
   settings* to continue without the almanac.
4. On *Installer*, **Left** and **Right** pick another program on the
   disc, as `--installer` does in step 3. For Enemy Infestation, pick
   `D:\SETUP.EXE`.
5. **Create** writes the profile and makes the empty `installed`
   folder, and the Games page lists it. **Enter** starts it, and the
   setup runs as in step 6. If the folder already has a profile, the
   Games page selects it. Press **Enter** to start it and **F2** while
   playing to save changes to that profile.

When the almanac supplies the game's program, the profile starts it
after installation. Otherwise the window lists the installed programs
once the setup has ended: pick the one that starts the game, and press
**Enter**. The profile starts it from then on, so you can skip step 7.
If you closed the list, press **Enter** on the game to see it again.

The almanac's settings came from the game's name, so they are those for
the game as a whole. To use those reported for your version, press
**Ctrl+F12** while the game plays and choose *Fetch settings from
Almanac* on the Emulator page: a √ marks a game with a version that has
this very program. **Enter** on it puts its settings in place, and
**F2** saves them in the profile. Running `make-config` again doesn't
do this, as the profile's own settings win over the almanac's. *Report
settings to Almanac* on the same page tells the almanac how the game
played, for the next player.

See: [making a game's configuration](CONFIGURATION.md#making-a-games-configuration),
[the almanac](docs/compatibility.md#the-almanac-first),
[running the setup on first start](CONFIGURATION.md#running-the-setup-on-first-start).

## A game whose installer is a file

Some games come as an installer in a file or a folder, with no CD: a
download such as `dxball19.exe`, or an unpacked zip with an
`INSTALL.BAT` in it. You choose the folder the game gets installed into,
drop the installer onto the Rust-DOS window, and Rust-DOS makes the
game's profile. There is no file to write. The example is DX-Ball, a
Windows game whose installer is the one file `dxball19.exe`.

1. **Make two folders** on your computer: one for the installer, and an
   empty one for the game.

   ```
   D:\Games\DX-Ball\
   ├── installer\            the installer's folder
   │   └── dxball19.exe      the file you downloaded
   └── installed\            the game goes here: create it empty
   ```

   If the installer came in a zip, unpack all of it into `installer`.

2. **Choose the folder to install into.** Start Rust-DOS and press
   **Ctrl+F12**. On **Drives**, select **C:** and press **Enter**. Choose
   **Browse...**, go to the `installed` folder, and choose **Use this
   directory** and then **Mount**. This folder is now the emulator's
   drive C:.

3. **For a Windows game, choose the PC it expects.** On **Emulator**, set
   **Video card** to *3dfx Voodoo3 (3D)*, **Processor** to *Pentium II*
   and **Windows version** to *98 SE*. Don't press **F2**, which would
   save them for every game: the game's own profile will record them.
   Skip this step for a DOS game.

4. **Drop the installer onto the window.** Close the settings window with
   **Esc**, then drag `dxball19.exe` from your file manager onto the
   Rust-DOS window. Its folder becomes drive D:, or the next free letter
   if you have a D: already, and the installer starts. Keep the folder it
   offers. If it asks for a drive, choose **C**.

5. **Add the game.** When a Windows installer ends, Rust-DOS opens
   **Games** and offers to add what it installed. Select the game and
   press **Enter**. If you closed the offer, open the game's group under
   **Installed in Windows**, select the game and press **A**. Do this
   before you quit Rust-DOS, which forgets the settings from step 3.

   If the game isn't listed, its installer made no Start Menu shortcut.
   Add the game as after [a DOS installer](#a-dos-installer), with the
   folder it was installed to and its program.

6. **Play.** The game is now under **Game profiles** on **Games**. Select
   it and press **Enter**, this time and every time after.

The game itself is in your `installed` folder. What it writes once you
start it from **Games**, such as saved games, goes to the profile's
`saves` folder.

Keep the `installer` folder where it is. The profile has it as drive D:,
and Rust-DOS doesn't start a game when the folder of one of its drives is
missing. To delete it, first remove that folder's line, `D=`, from the
game's file in the `games` folder.

If a Windows installer doesn't run, [getting the game
installed](CONFIGURATION.md#getting-the-game-installed) has other ways.

### A DOS installer

Follow the same steps without step 3, and drop the installer's `.EXE` or
`.BAT` file. The shareware version of Quake, for example, has an
`INSTALL.BAT`, which asks for a drive and offers the folder `\QUAKE_SW`.

A DOS installer doesn't tell Rust-DOS what it installed, so you add the
game yourself in place of step 5. Quit the game if the installer started
it, press **Ctrl+F12**, and on **Games** choose **+ New game from the
current settings**. For Quake, enter `Quake` for **Name** and `QUAKE` for
**Command**. **Directory** has the folder that the prompt is in: if that
isn't `C:\QUAKE_SW`, delete it and enter `C:\QUAKE_SW`. Then choose
**Create**.

### With a profile file instead

If you prefer to write the profile yourself, one file can both install
the game and start it. `C=` is the folder to install into, and `D=` the
folder that holds the installer:

```ini
# games/dxball.conf
[game]
name=DX-Ball
windows=builtin

[emulator]
machine=svga_voodoo3
cpu=pentium_ii
windows_version=98se

[drives]
C=D:\Games\DX-Ball\installed
D=D:\Games\DX-Ball\installer -ro

[launch]
game=C:\Program Files\DX-Ball\DXBall.exe
installer=D:\dxball19.exe
```

```sh
rust-dos --game dxball
```

The first start runs the installer, as `game=` isn't there yet, and then
the game. Later starts run the game directly. Both paths under `[launch]`
are paths inside the emulator, so `D:\dxball19.exe` is the file in your
`installer` folder. `-ro` makes that drive read-only, so the installer
can't change your download. Without `overlay=true`, the game's saves stay
in `installed` too.

A DOS game takes the same lines without `windows=` and `[emulator]`. For
Quake, `[launch]` has `game=C:\QUAKE_SW\QUAKE.EXE` and
`installer=D:\INSTALL.BAT`. Before you delete the installer, remove the
`D=` and `installer=` lines.

See: [`[drives]`](CONFIGURATION.md#drives),
[`[launch]`](CONFIGURATION.md#launch),
[a setup typed at the prompt](CONFIGURATION.md#a-setup-typed-at-the-prompt).

## A Windows game installed on your PC

Say Microsoft Flight Simulator 98 is installed on your Windows PC in
`C:\games\Microsoft\FS98`, and its program is `FS98.EXE`. Rust-DOS runs
it from that folder: you don't reinstall it and you don't copy it. The
steps are the same for any installed Windows game; replace the names
with your game's. Whether a particular game runs, and what it needs
beyond these steps, is on [almanac.rust-dos.com](https://almanac.rust-dos.com)
and in [compatibility.md](docs/compatibility.md).

On Linux or macOS, copy the game's folder from a Windows PC where it is
installed, and use the folder you copied it into in step 2.

1. **Find the game's folder and program.** Right-click the game in the
   Start menu and choose *Open file location*. File Explorer shows its
   shortcut: right-click that and choose *Open file location* again, to
   reach the folder with the game's `.EXE`. Here that is
   `C:\games\Microsoft\FS98` and `FS98.EXE`.

2. **Choose the folder for the emulator's drive C:.** Take the folder
   that holds the game's folder, here `C:\games\Microsoft`. Inside the
   emulator it becomes drive C:, so the game is at `C:\FS98` there
   ([why](#drive-c-in-the-emulator-is-a-folder-you-choose)). The
   game's folder itself as C: works for most games too, with the game
   at `C:\`, but a few, such as Rage of Mages II, stop at start when
   their files are in the root of C:.

   Never give a whole drive as C:, such as `C=C:\` for a game in
   `C:\FS98`. The emulator would then find your own Windows folder, and
   the built-in Windows would run programs from it in place of its own.
   For a game in the root of a drive, use the game's own folder as C:,
   or copy the game into a folder of its own, such as `C:\Games\FS98`.

3. **Write the game's profile.** Make the file
   `%APPDATA%\rust-dos\games\fs98.conf`, as
   [Before you start](#before-you-start-commands-files-and-drives)
   describes, with this text:

   ```ini
   # games/fs98.conf
   [game]
   name=Flight Simulator 98
   windows=builtin
   overlay=true

   [emulator]
   machine=svga_voodoo3
   cpu=pentium_ii
   windows_version=98se

   [drives]
   C=C:\games\Microsoft

   [launch]
   game=C:\FS98\FS98.EXE
   ```

   - `windows=builtin` runs the game on Rust-DOS's built-in Windows,
     which needs no copy of Windows.
   - `overlay=true` sends everything the game writes (its saved games,
     its options, the emulator's registry) to
     `%APPDATA%\rust-dos\saves\fs98` instead of into the game's folder.
     Your installed copy stays as it is and still runs in Windows. **R**
     on the settings window's **Games** page deletes what was saved
     there.
   - The `[emulator]` lines give the game the PC that Windows games of
     the late 1990s expected: a 3dfx Voodoo3 graphics card, a Pentium II
     and Windows 98 SE. [A profile to start
     from](CONFIGURATION.md#a-profile-to-start-from) says what each one
     does.
   - `C=` is the folder from step 2.
   - `game=` is the program, by the path it has inside the emulator.

4. **Start the game.** In a terminal:

   ```sh
   rust-dos --game fs98
   ```

   Or start Rust-DOS, press **Ctrl+F12**, open **Games**, select
   *Flight Simulator 98* under **Game profiles** and press **Enter**.

5. **Only if the game says it can't find its CD or its files**, give it
   its registry keys. Many games installed from a CD look up their
   folder and their CD's drive letter in the Windows registry. Your
   PC's registry has them, but the emulator has a registry of its own.
   To copy them over:

   1. Press **Win+R**, type `regedit` and press Enter.
   2. Find the game's key. A 32-bit game's keys are under
      `HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\`, then the publisher's
      or the game's name.
   3. With the key selected, choose *File*, *Export*. Set **Save as
      type** to *Win9x/NT4 Registration Files (\*.reg)* and save it in
      the `games` folder as `fs98.reg`, beside `fs98.conf`.
   4. Open `fs98.reg` in Notepad. Delete `WOW6432Node\` from each line
      in square brackets, and change each path to the one the game has
      inside the emulator: `C:\\games\\Microsoft\\FS98` becomes
      `C:\\FS98`. Save it.

   Rust-DOS writes these keys into the emulator's registry each time the
   game starts. A game that reads nothing from the registry needs no
   `.reg` file, so try the game without one first.

   A game that wants its CD in the drive also needs an image of the CD.
   Add it to `[drives]` on a line that ends in `cdrom`, and use that
   drive's letter for the CD in the `.reg` file:
   `D=C:\Images\fs98.iso cdrom`.

If the game still doesn't start, [when a game doesn't
run](CONFIGURATION.md#when-a-game-doesnt-run) lists what to change.

See: [copying an installed game](CONFIGURATION.md#copying-an-installed-game),
[registry keys](CONFIGURATION.md#registry-keys).

### A GOG game

A game installed from GOG has a file that says how GOG starts it, so
Rust-DOS writes the profile for you. Type, with the folder GOG
installed the game in:

```sh
rust-dos --import "C:\GOG Games\Some Game"
```

or press **Ctrl+F12**, open **Games**, choose **+ Import** and select
the folder. This makes a `windows=builtin` profile that runs the
program GOG's launcher starts, with the game's folder as C: and the
Windows settings of step 3 above, plus `memsize=128` and `cycles=auto`.
Edit the profile (in the `games` folder) when a game wants another
card, such as `machine=svga_toadforce` on desktop OpenGL 3.2. If the
game loads a GOG wrapper in place of a built-in component, move the
wrapper files out of the game's folder. For example, the GOG release of
Allods needs its DirectDraw wrapper files (`ddraw.dll` and
`aqrit.cfg`) moved out. See [compatibility.md](docs/compatibility.md)
for what particular GOG games need.

### A game with registry keys: Rage of Mages II

Rage of Mages II, installed on a PC in `D:\Games\RAGE2`, needs its
registry keys, and stops at start when its files are in the root of
C:. So drive C: is `D:\Games`, the folder that holds the game's folder,
and the game is in `C:\RAGE2` inside the emulator:

```ini
# games/rage-of-mages-2.conf
[game]
name=Rage of Mages II
windows=builtin
overlay=true

[emulator]
machine=svga_voodoo3
cpu=pentium_ii
windows_version=98se

[drives]
C=D:\Games

[autoexec]
C:
CD \RAGE2
ALLODS2.EXE -1024
```

```sh
rust-dos --game rage-of-mages-2
```

In place of `[launch]`, this profile types commands at the emulator's
DOS prompt, as a batch file does: it changes to drive C:, then to the
game's folder, and starts the game with its option `-1024`.

The game's keys go in `games/rage-of-mages-2.reg`, beside the profile.
They name the game's folder and its CD by their paths inside the
emulator. Here both keys name the game's folder:

```
REGEDIT4

[HKEY_LOCAL_MACHINE\Software\Rage of Mages 2]
"INSTALLDIR"="C:\\RAGE2"
"CD"="C:\\RAGE2"
```

## A demanding Windows 3D game (ToadForce)

Some Windows games were made for a GeForce, a Radeon or a card like
them, and want more than a Voodoo3 has: 32-bit colour and textures,
compressed textures, hardware transform and lighting, Direct3D 8. Such a
game may refuse to start on a Voodoo3, crash, or draw parts of its
picture wrong. Those games run on the ToadForce, a 3D card Rust-DOS
defines with that class of features. The year a game came out doesn't
matter: what decides is what it asks of the card, and older Direct3D and
OpenGL games run on the ToadForce too. Zanzarah: The Hidden Portal,
installed from its CD image:

```ini
# games/zanzarah.conf
[game]
name=Zanzarah
windows=builtin
overlay=true

[emulator]
machine=svga_toadforce
windows_version=98se

[drives]
C=~/game-files/zanzarah/installed
D=~/game-files/zanzarah/disc.iso cdrom

[launch]
game=C:\Program Files\Zanzarah\System\zanzarah.exe
installer=D:\SETUP.EXE
```

```sh
rust-dos --game zanzarah
```

This is the tutorial for [a game installed from its CD
image](#a-windows-95-or-98-game-installed-from-its-cd-image) with
another card: `machine=svga_toadforce`. With it the machine gets a
Pentium III and 128 MB of memory unless `cpu` and `memsize` say
otherwise. Your graphics card draws the ToadForce's 3D through OpenGL
3.2 where it has it, and the processor draws it elsewhere; on the
processor, choose a lower resolution in the game.

The ToadForce has no Glide (take `svga_voodoo3` for Glide games), no
pixel shaders, and no driver for a booted Windows 95 or 98.

See: [ToadForce](CONFIGURATION.md#toadforce), and
[compatibility.md](docs/compatibility.md#windows-games-on-the-built-in-windows)
for what particular games need on it.

## A Windows game on a Windows 98 image, with its CD image

For a game that needs a real Windows driver, or a part of Windows the
built-in one doesn't have. This needs a hard disk image with Windows 98
SE and 3dfx's Voodoo3 driver installed:
[win9x-howto.md](docs/win9x-howto.md) goes through making one, once. The
game then gets a profile that boots the image with the game's CD in the
drive, here Glover:

```ini
# games/glover-win98.conf
[game]
name=Glover (Windows 98)
windows=image
overlay=true

[emulator]
machine=svga_voodoo3
cpu=pentium_iii
memsize=128

[sound]
sbtype=sb16

[drives]
C=~/images/win98se.img
D=~/game-files/glover/disc.iso cdrom

[autoexec]
BOOT -l C
```

```sh
rust-dos --game glover-win98
```

With `overlay=true` the image stays as it is: what Windows writes,
the game's install included, goes to a file in the game's saves folder,
so every game gets a copy of Windows of its own over one image. Install
the game from the CD in Windows as you would on a PC, and end each
session with Start, Shut Down.

Give every game that boots the image the same `[emulator]`, `[sound]`
and network settings the image was installed with: Windows asks for
drivers again when it finds other hardware.

A few games draw correctly only with one version of the card's Windows
driver. Glover, for example, flickers with 3dfx's later Voodoo3 driver
1.07.00 and draws correctly with the older 4.11.01.1151.
[compatibility.md](docs/compatibility.md) lists the games that need a
particular driver.

See: [booting a disk image](CONFIGURATION.md#booting-a-disk-image),
[Windows 98](CONFIGURATION.md#windows-98),
[3dfx Voodoo3 and Banshee](CONFIGURATION.md#3dfx-voodoo3-and-banshee).

## A Windows 98 game on a Voodoo2

A few games of 1997 to 1999 run only on an add-on 3dfx card: they bring
a Glide made for the Voodoo Graphics or Voodoo2, or draw wrongly on a
Voodoo3 with every driver ([compatibility.md](docs/compatibility.md) names
them). The Voodoo2 sits beside an S3 that runs the desktop:

```ini
# games/td4-voodoo2.conf
[game]
name=Test Drive 4 (Voodoo2)
windows=image
overlay=true

[emulator]
machine=svga_s3
cpu=pentium_ii
memsize=128
voodoo=true
voodoo_model=voodoo2
voodoo_memory=12

[drives]
C=~/images/win98se-voodoo2.img
D=~/game-files/test-drive-4/disc.cue cdrom

[autoexec]
BOOT -l C
```

```sh
rust-dos --game td4-voodoo2
```

Windows 98 has no driver for the Voodoo2, so the image needs 3dfx's.
[3dfx Voodoo2](CONFIGURATION.md#3dfx-voodoo2) says where to get it and
how to install it; its reference driver 3.03.00 is the version Rust-DOS
is tested with. Keep it an image of its own: Windows installed on a
Voodoo3 machine finds other hardware here.
Windows' OpenGL doesn't use an add-on card by itself, so an OpenGL game
needs one more step ([OpenGL games under
Windows](CONFIGURATION.md#opengl-games-under-windows)).

See: [3dfx.md](docs/3dfx.md).

## Which settings win and where F2 saves

The **base** is one file. A **game profile** can override individual
settings from that file. For example, if the base sets window scale to
2 and the profile sets it to 3, the game opens at 3. If the profile
leaves scale alone, it inherits 2. A later change to the base affects
games that inherit that setting. A game with its own value keeps it.

| How you start | Do files merge? | Where F2 saves |
|---|---|---|
| Open Rust-DOS by itself | No. One base file, usually `rust-dos.conf`. | The base file |
| Open a shortcut or batch file that passes `-c Game.conf` | No. `Game.conf` becomes the entire base. Rust-DOS skips `rust-dos.conf`. | `Game.conf` |
| Type a program name at the DOS prompt or run a Windows shortcut directly | No profile is added to the current settings. | The current base if no profile is running |
| Select a saved profile and press Enter, or use `--game` | Yes. The profile overrides its base. | Changed settings in the running profile |
| Start with both `-c Game.conf` and `--game` | Yes. The profile normally overrides `Game.conf`. | The running profile |
| Start with `--no-config` | No configuration file is loaded. | Saving is disabled |

**The way you start matters.** A launcher can open a game straight away
using just one file. Seeing the game on screen does not mean you have a
profile running. Check **Games > C**. The settings pages show the values
in effect. The details show the files behind them. Command-line options
can also affect the result, for example a forced fullscreen window.

**To change a default**, quit the profile, check the single file in
**Games > C**, then change the setting and press **F2**. **To change
one game**, start its profile first. F2 saves emulator settings.
Use the game's own save menu to save your progress.

## Using a portable collection

1. Press **Ctrl+F12**, open **Emulator** and scroll down to **Portable
   mode**. Click its value or press **Enter**, then choose **On**.
   This choice saves immediately for this copy of Rust-DOS, even if a
   game is running. You can skip **F2**.
2. Quit Rust-DOS and start it again. Open **Games > C** to check the
   library location. A new setup uses the `portable-data` folder beside
   the program. Existing settings and games stay where they were. To
   use your previous setup again, select **Off** and restart.
3. [Add a game](#add-a-game). The same library appears when you open
   Rust-DOS directly or through a launcher with its own configuration.
   Portable mode doesn't merge every configuration in the collection.

If you want the very first launch to avoid the user configuration
folder, put an empty `portable.ini` beside Rust-DOS before starting it.
This keeps the library directly beside the program. A `rust-dos.conf`
already there also takes precedence over your user configuration in
normal mode. Switching modes leaves that file in place.

For example, install a Windows game through a launcher that selects
`Game.conf`. Later, open Rust-DOS by itself, press **Ctrl+F12**, open
**Games**, and add the installed shortcut with **A**. Start its profile.
If the profile links to `Game.conf`, you will see that file as **Base**
and the original startup file separately. The profile takes its machine
settings from the linked file and overrides them with its own settings.
It uses its saved drives and shortcut. The link alone never runs the
installer's commands. A file selected directly with `-c` still runs its
own startup commands.

Move the emulator, library, launchers and game files together. Keep the
same folder layout. A game that depends on a disc on another volume
still needs that disc. See [Portable mode](CONFIGURATION.md#portable-mode)
for other layouts and how paths work.

## Turning off update checks

Start Rust-DOS without a game profile. Press **Ctrl+F12** and check
**Games > C** to see which base file you are changing. Open **Emulator**,
set **Check for updates** to **Off** and press **F2**. The next launch
with that base skips the version check. A profile starts too late to
control the check. If you switch to portable mode, restart first and
change the setting in the portable base. A copy packaged with checks
permanently disabled hides this option.

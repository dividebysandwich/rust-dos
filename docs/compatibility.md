# Game compatibility notes

## The almanac first

[almanac.rust-dos.com](https://almanac.rust-dos.com) collects players'
reports of the settings games run well with. Rust-DOS asks it in two
ways:

* In the settings window (**Ctrl+F12**), on the Emulator page, *Fetch
  settings from Almanac* lists the games it has for the program started
  last, or for a name you type, and Enter puts the settings of the one
  you pick in place.
* As a game starts, from the prompt or from its [game
  profile](../CONFIGURATION.md#game-profiles), Rust-DOS looks it up, and
  asks whether to use the almanac's settings if they differ from yours.
  [`almanac_auto_lookup=off`](../CONFIGURATION.md#emulator) turns that off,
  and `almanac_auto_lookup=apply` gives programs from the prompt the
  settings without a question.

To tell it how a game runs for you, see [Sharing your
settings](#sharing-your-settings).

Rust-DOS finds a game in the almanac by the name, size and checksums of the
program file started last: at its prompt, or on the built-in Windows from
Explorer, a game's launcher or its autorun. As a game starts, it takes the
settings of a game only when the checksums match. Of the settings, the
almanac carries the machine's only: the graphics card, processor, speed,
memory, DPMI, the DOS and Windows versions, the Windows desktop's colour
depth (`windows_color_depth`), size (`windows_resolution`) and system locale
(`windows_locale`), the 3D cards and what draws them (OpenGL or software),
the sound cards, the joystick and the disks' speeds. A version can also keep
how the game starts: the game's program and its installer, which
[`make-config`](../CONFIGURATION.md#making-a-games-configuration) writes
into a profile's [`[launch]`](../CONFIGURATION.md#launch), and *Fetch
settings from Almanac* into the profile of the game playing when it doesn't
say how the game starts.

A game can have a [gamepad
mapping](../CONFIGURATION.md#gamepad-mappings) in the almanac too, which one
of its players made. It comes with the settings, as a game starts or from
*Fetch settings from Almanac*, and never replaces one of your own.

A game can also have a [speed
range](../CONFIGURATION.md#processor-and-speed) there: the lowest speed at
which it is worth playing and the one at which it runs as it should, from
players who tried both. The game then runs at the second, or at the most
your computer holds under it. As a game starts, the range doesn't replace a
speed that you set in its profile, other than `auto`.

A version a report adds is filed under its program's platform: DOS, Windows
3.1 (an NE file) or Windows 95/98 (a PE file). An installer (`SETUP.EXE`,
`INSTALL.EXE`) leaves the platform open, as a Windows 95 game often comes
with a Windows 3.1 setup. For a Windows version the almanac recommends
`builtin_windows=true` even before anyone has reported on it, so with
`almanac_auto_lookup=apply` a Windows game started at the prompt runs on the
built-in Windows rather than as its DOS stub, which only says it needs
Windows. A report that sets `builtin_windows` itself wins.

Reporting a game as new by a name the almanac has already sends the report
to that game, with a version for the program if the game hasn't one with its
file. Fetching, the notes of the reports the settings come from show under
the game picked: what players wrote, red reports' too, newest first.

## Sharing your settings

A report sends the machine settings that somebody chose for the game: you,
in its profile or in your configuration, or the almanac. What nobody chose
is left out: the next player's Rust-DOS then uses their own setting or its
default, also when a new version has a better one. A value you chose is
sent even if it is the default. If the game needs a value that you never
set, pick it in the settings window before you report. There are three
ways:

* **In Rust-DOS**, while the game runs: press **Ctrl+F12** and choose
  *Report settings to Almanac* on the Emulator page. Pick how the game ran
  with the arrow keys, add notes if you like, and press **Enter** on the
  game. It sends the settings as they are now, so report before you quit a
  game started from its profile or with the almanac's settings: once it
  ends, your own settings are back. If you mapped the gamepad's buttons for
  the game, the *Gamepad* row says whether the mapping goes too: Left and
  Right change that, and Enter shows its lines. If you set a speed range,
  the *Speeds* row sends it once you say that you played at both speeds.
  If the profile has [touch settings](../CONFIGURATION.md#touchscreens), the
  *Touch* row says whether they go too.
* **On the website**, from a configuration file: find the game on
  [almanac.rust-dos.com](https://almanac.rust-dos.com), choose *Report how
  it runs*, and give the form the game's `.conf` file or paste all of its
  text. The form fills in the settings it takes and the profile's notes and
  `uuid`, and skips the rest. Pick how the game ran and submit it. Add a
  game that isn't there yet with *New game* first.

  The form sees that file alone. So save your changes with **F2** before,
  and add by hand what your `rust-dos.conf` sets for a game with a profile.
  A file that Rust-DOS 1.11.0 or older saved names a value for every
  setting, chosen or not. Save it once with a newer version, which writes
  `default` for those that nobody chose.

  The RetroArch core and the browser version have no *Report settings to
  Almanac*, so there this is the way. Add RetroArch's core options by hand.
  In the browser, copy the text of *Config file*. A game's profile can't be
  copied out there, so fill in its settings by hand.
* **From the command line**, without starting the game: `rust-dos report`
  sends the settings of a [game
  profile](../CONFIGURATION.md#game-profiles) or a configuration file.

  ```sh
  rust-dos --game "Lands of Lore 2" report /games/lol2/LOLG.EXE
  rust-dos -c keen4.conf report --name "Commander Keen 4" /games/keen4/KEEN4E.EXE
  ```

  It reports that the game runs great unless `--rating yellow` or
  `--rating red` says otherwise. `--speed-range` sends the two speeds of a
  range too, if you played at both. `--dry-run` prints the game, the
  settings, the gamepad mapping, the touch settings and the speeds it would
  report, and sends no report. [Reporting a game to the
  almanac](../CONFIGURATION.md#reporting-a-game-to-the-almanac) has all its
  options.

A report carries the chosen settings, your rating and notes, the gamepad
mapping you made for the game with its words, the touch settings of its
profile, the speed range if you say that you played at both speeds, and the
game's name, year and publisher. The first and last ways also send
Rust-DOS's version, whether the program is a DOS or a Windows one, and its
file name, size and checksums, by which Rust-DOS recognises the game for the
next player. A report from the settings window also names the [game
fixes](../CONFIGURATION.md#game-fixes) that were in use. Your drives, paths
and commands are never sent. A game profile's `uuid` goes along, and
reporting the same game from it again replaces your earlier report. The
first and last ways give a profile without a `uuid` one; on the website,
each report from such a profile is a new one.

## What this page adds

What the almanac can't carry:

* files to copy or remove, drivers, command-line switches and install
  steps;
* the drives of a game installed from its CD images, and its commands where
  the almanac has no launch for it: a [game
  profile](../CONFIGURATION.md#game-profiles) that mounts the images, runs
  the game's setup on the first start and starts the game on every start
  after it. The paths under `~/game-files` are examples: put your own. A
  game started from its profile runs with the profile's settings, so these
  profiles carry them too;
* settings outside its list, such as `windows_dll_folder` and
  `windows_call_log`;
* limits that are known;
* games on a Windows 95 or 98 disk image. There the game is started by
  the Windows inside the image, not at Rust-DOS's prompt, so Rust-DOS
  never sees which program runs and can't look it up;
* the program a launcher on the built-in Windows starts. The almanac
  knows a game by the program started at the prompt, so a game whose
  launcher starts the real program is filed under the launcher.

Where an entry also names settings the almanac takes, they can be
fetched from it or reported to it like any other.

Most profiles start the game with a [`[launch]`](../CONFIGURATION.md#launch)
section: `game=` is the program the setup installs, and `installer=` the
setup, which runs while that program isn't there. `[autoexec]` keeps what
has to come first, such as a `SET` line. Windows programs get TMP and TEMP
naming `C:\WINDOWS\TEMP` without one ([a profile to start
from](../CONFIGURATION.md#a-profile-to-start-from)), so the entries set them
only to name another folder. A profile that writes its commands in
`[autoexec]` instead does what `[launch]` can't say: it tests for one file
and starts another (a batch file the installer writes), passes the installer
arguments, starts the game from a folder other than its own (the CD's, as
its shortcut does), or has steps between the install and the start, such as
changing discs.

A patch, a sound setup or another program that an entry runs after the
install runs from the game's profile: add its lines to the profile's
`[autoexec]`, which runs before `[launch]`'s commands, for one start.
Those lines don't start in the game's folder, so begin them with `C:`
and a `CD` to the folder the program has to run in. Once the game has
ended, the drives and settings from before it are back
([game profiles](../CONFIGURATION.md#game-profiles)), so at the prompt
the game's C: is gone, and with `windows=builtin` so is the built-in
Windows.

Each entry says what to do and links to the section that explains it.
Notes for a game on the built-in Windows don't apply to the same game
on a Windows image, and the other way round. A game that isn't listed
may run fine with the defaults or the almanac's settings; if one
doesn't, please
[open an issue](https://github.com/dividebysandwich/rust-dos/issues)
that names the game, its settings and what happened.

## DOS games

* **3D Blaster PCI games** (Battle Arena Toshinden SE, Rebel Moon,
  Flight Unlimited, Hi-Octane):
  [3D Blaster PCI games](../CONFIGURATION.md#3d-blaster-pci-games-cgl)
  has the modules to copy and each game's start command.
* **The Adventures of Down Under Dan** (Guildsoft's UK CD): the CD
  image on D:, and an empty folder as C:. The first start runs the CD's
  `INSTALL`, which copies the game to `C:\DAN`, the folder the
  `IF` line checks: press Enter at its screen. Later starts run the
  game's `GODAN.BAT`. The game reads the Sound Blaster from the
  `BLASTER` variable rust-dos sets, so its `SETUP` can stay as it is.
  Press Enter at the memory screen and at the title box. The game reads
  the mouse through its own handler: move the pointer before you click
  ([`[autoexec]`](../CONFIGURATION.md#autoexec),
  [game profiles](../CONFIGURATION.md#game-profiles)).

  ```ini
  [game]
  name=The Adventures of Down Under Dan

  [emulator]
  machine=svga_s3
  memsize=16

  [sound]
  sbtype=sb16
  sbbase=220
  irq=7
  dma=1
  hdma=5

  [drives]
  C=~/game-files/down-under-dan/installed
  D=~/game-files/down-under-dan/disc.iso cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\DAN\CDE.EXE INSTALL
  C:
  CD \DAN
  GODAN
  ```

* **Alien Legacy** (Sierra's CD, version 1.10): the CD image on D:, and an
  empty folder as C:. The first start runs the CD's `INSTALL.BAT`. Accept
  the folder `C:\SIERRA\ALIEN`, which `game=` names, and pick the optimal
  install (O). The installer then starts `SETSOUND`: "Gravis UltraSound MIDI
  Synth" for the music and "Creative Labs Sound Blaster 16 or AWE32" for the
  digital sound, each detected, then Done. General MIDI and the Sound
  Blaster's OPL3 play too. The emulator's default machine runs it, so the
  profile has no settings.

  ```ini
  [game]
  name=Alien Legacy

  [drives]
  C=~/game-files/alien-legacy/installed
  D=~/game-files/alien-legacy/disc.cue cdrom

  [launch]
  game=C:\SIERRA\ALIEN\AL.EXE
  installer=D:\INSTALL
  ```

* **Alien Odyssey**: the CD image goes on D:, and C: is an empty folder
  before the first start. The CD's `INSTALL` installs the game with
  "Install To Harddrive" into its default folder, `C:\ODYSSEY`, which
  the `IF` line below looks for, and runs SETSOUND as it ends: pick the
  Sound Blaster 16 for music and for digital sound. The installer then
  starts the game itself; after you quit it, the profile starts it once
  more. Later starts run `GAME.BAT`, which sets up DOS/4GW and starts
  the game. The game reads its data from the CD, so keep it on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Alien Odyssey

  [drives]
  C=~/game-files/alien-odyssey/installed
  D=~/game-files/alien-odyssey/alien-odyssey.cue cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\ODYSSEY\MCP.EXE INSTALL
  C:
  CD \ODYSSEY
  GAME
  ```

* **Bao Xiao San Guo Zhi** (`SANGO.EXE`): `pit2_gate_at_start=true` in
  its profile; [`[sound]`](../CONFIGURATION.md#sound) says why.
* **Birthright: The Gorgon's Alliance** (Sierra CD): the CD image on D:
  and an empty folder as C:. The first start runs the CD's `INSTALL`,
  which installs to `C:\SIERRA\BIRTHRT` and writes `C:\SIERRA\BIRTHRT.BAT`.
  Every start then runs that batch file, which checks for VESA with the
  CD's `VESATEST.EXE` and starts `BR.EXE`, so keep the CD on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Birthright: The Gorgon's Alliance

  [emulator]
  machine=svga_s3
  memsize=32
  cpu=pentium

  [drives]
  C=~/game-files/birthright/installed
  D=~/game-files/birthright/birthright.cue cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\SIERRA\BIRTHRT\BR.EXE INSTALL
  C:
  CD \
  SIERRA\BIRTHRT
  ```

* **BloodNet** (GOG): GOG's `.bdn` file mounts as a CUE sheet
  ([CD images](../CONFIGURATION.md#cd-images)).
* **CyberMage: Darklight Awakening** (CD version 1.01F): the CD image
  goes on D:, and C: is an empty folder before the first start. The
  CD's `INSTALL` installs the game into its default folder, `C:\CM`,
  which the `IF` line below looks for. Its autodetect finds the Sound
  Blaster 16 at 220h, IRQ 7, DMA 1; pick SVGA 640x480 for the picture
  and General MIDI at 330h for the music. Later starts run `CM.BAT`.
  The game reads its films and levels from the CD, so keep it on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=CyberMage: Darklight Awakening

  [drives]
  C=~/game-files/cybermage/installed
  D=~/game-files/cybermage/cybermage.cue cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\CM\CM_HI.EXE CALL INSTALL
  C:
  CD \CM
  CM
  ```

* **Descent**: keep `cycles=auto`, the default. A high fixed `cycles`
  runs it faster than the display's refresh rate, and it plays badly
  there.
* **Descent, Descent 2 and Comanche 3** on a VFX1 headset, and Quake
  1.08, which hasn't been tried: the table in
  [the VFX1 headset](../CONFIGURATION.md#the-vfx1-headset) has each
  one's start command and settings, and [docs/vfx1.md](vfx1.md) their
  resolutions.
* **Dominus** (U.S. Gold CD): the CD image on D:, whose audio tracks are
  the music, and an empty folder as C:. The first start runs the CD's
  `INSTALL.EXE` with its defaults, which installs to `C:\DOMINUS`. For
  the sound, run `INSTALL.EXE` in `C:\DOMINUS` once, pick Setup Sound
  Source and choose Sound Blaster. The install needs a Rust-DOS with the
  fix for
  [#1210](https://github.com/dividebysandwich/rust-dos/issues/1210),
  without which the installer ends with "Dominus Installation FAILED".
  Later starts run `DOM.BAT`, which starts the game through DOS/4G
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start),
  [CD images](../CONFIGURATION.md#cd-images)):

  ```ini
  [game]
  name=Dominus

  [emulator]
  machine=svga_s3
  memsize=16

  [sound]
  sbtype=sb16
  sbbase=220
  irq=7
  dma=1
  hdma=5
  opl=opl3

  [drives]
  C=~/game-files/dominus/installed
  D=~/game-files/dominus/Dominus.cue cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\DOMINUS\LOADER.EXE INSTALL.EXE
  C:
  CD \DOMINUS
  DOM
  ```

* **Doom and Heretic** over a LAN or a serial line:
  [playing over a LAN](../CONFIGURATION.md#playing-over-a-lan) and
  [serial and modem games](../CONFIGURATION.md#serial-and-modem-games).
* **Druid: Daemons of the Mind**: the CD image goes on D:, and C: is an
  empty folder before the first start. The CD's `INSTALL` installs the game
  into `C:\DRUID`, which `game=` below names, and then asks for the music
  and sound cards: the Sound Blaster 16 for both. The game reads its data
  from the CD, so keep it on D:. With a build older than 2026-12-01 the
  installer skips its music card page and the game has no music
  ([#2623](https://github.com/dividebysandwich/rust-dos/issues/2623)): run
  `D:\DRUID\SETSOUND.EXE` from `C:\DRUID` after installing ([running the
  setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Druid: Daemons of the Mind

  [drives]
  C=~/game-files/druid/installed
  D=~/game-files/druid/druid.cue cdrom

  [launch]
  game=C:\DRUID\DRUID.EXE
  installer=D:\INSTALL
  ```

* **The Jungle Book** (Virgin, 1994) on the AdLib Gold: its setup's
  port is the card's sample port, the card's base + 4, and the game
  reads it as digits 0-9 only (38C reads as 38h). The 380 it offers
  would be a card at 37Ch, which can't be. Put the card at 380h
  (`adlibgold=true`, `adlibgoldbase=380`) and enter 384 in `INSTALL`
  (or `AGOLD 384 7 1` in `JUNGLE.CFG`). The game sends its music to the
  FM chip at 388h, which rust-dos keeps there with the card moved.
* **Kaiser Deluxe** (Linel's German CD edition): the CD image on D: and
  an empty folder as C:. The first start runs the CD's `INSTALL`, which
  copies `KAISER.EXE` and `CONFIG.CFG` to `C:\KAISER`; the game reads
  the rest from the CD, so keep it on D:. The installer's default sound
  choice is "4) no card": pick 1 (Sound Blaster 16), then 220h and IRQ
  7, which the profile's `[sound]` sets up
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Kaiser Deluxe

  [emulator]
  machine=svga_s3
  memsize=16

  [sound]
  sbtype=sb16
  sbbase=220
  irq=7
  dma=1
  hdma=5
  opl=opl3

  [drives]
  C=~/game-files/kaiser-deluxe/installed
  D=~/game-files/kaiser-deluxe/disc.iso cdrom

  [launch]
  game=C:\KAISER\KAISER.EXE
  installer=D:\INSTALL
  ```

* **Knights of Xentar** (CD): the CD image goes on D:, and C: is an empty
  folder before the first start. The CD's `INSTALL` installs the game into
  its default folder, `C:\GAMES\XENTAR`, which `game=` below names; pick the
  Sound Blaster Pro at 220h, DMA 1, IRQ 7, and Wide Screen. The menus take
  the mouse, and a right click closes a menu ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Knights of Xentar

  [drives]
  C=~/game-files/knights-of-xentar/installed
  D=~/game-files/knights-of-xentar/xentar.iso cdrom

  [launch]
  game=C:\GAMES\XENTAR\KX.EXE
  installer=D:\INSTALL
  ```

* **Lands of Lore: Guardians of Destiny** (3dfx, `LOLG.EXE`):
  `voodoo=true` and `cpu=pentium`, and acceleration on in the game's
  options (`Acceleration_Toggle=On` in `OPTIONS.INI`). It loads 3dfx's
  `GLIDE2X.OVL`, which the settings window's Emulator page downloads
  onto Z: for the card picked. On a Voodoo2 (`voodoo_model=voodoo2`) it
  takes the Voodoo2's overlay: with a Voodoo Graphics `GLIDE2X.OVL`
  beside the game, rust-dos asks which one the game gets
  ([`voodoo_glide_file`](../CONFIGURATION.md#emulator)). Pick the
  Voodoo2's: the other finds no card, and the game stops with a page
  fault.
* **King's Quest, Ultima and other early CGA games**: their composite
  colours need `machine=cga`; `composite` and `composite_era` keep their
  defaults, `auto` and `old`
  ([`[emulator]`](../CONFIGURATION.md#emulator)).
* **Screamer 2** (GOG): a
  [game profile](../CONFIGURATION.md#game-profiles) for the 3dfx
  version, `S2_3DFX.EXE`, as a file in the `games` folder (such as
  `games/screamer2-3dfx.conf`), with C: and the CUE sheet's path
  changed to where GOG installed the game:

  ```ini
  [game]
  name=Screamer 2 (3dfx)
  overlay=true

  [emulator]
  cpu=pentium
  voodoo=true

  [drives]
  C="C:\GOG Games\Screamer 2"
  D="C:\GOG Games\Screamer 2\GAME.DAT" cdrom

  [autoexec]
  C:
  DEL GLIDE2X.OVL
  S2_3DFX
  ```

  `GAME.DAT` is the CUE sheet of the disc image `GAME.GOG`, with the CD
  music ([CD images](../CONFIGURATION.md#cd-images)). The memory (16 MB
  on a Pentium) and the Sound Blaster 16 at 220h, IRQ 7, DMA 1 and 5,
  which the game's setup has, are rust-dos's defaults and left out. The
  game draws with 3dfx's `GLIDE2X.OVL`, which the settings window's
  Emulator page downloads onto Z: once
  ([3dfx Voodoo Graphics](../CONFIGURATION.md#3dfx-voodoo-graphics)).
  `DEL` hides the `glide2x.ovl` in GOG's folder, the Glide of GOG's
  DOSBox, which works only there and would be found first: with
  `overlay=true` the file stays in GOG's folder untouched. The SVGA
  version's profile is the same without `voodoo=true` and `DEL`, and
  runs `START65H`.
* **Tomb Raider's 3D patches** (in `3DPATCH` on the Tomb Raider Gold
  CD), each copied into the game's folder:
  * 3dfx (`3DFX\TOMB.EXE`): `voodoo=true`, `cpu=pentium`
    ([3dfx Voodoo Graphics](../CONFIGURATION.md#3dfx-voodoo-graphics)).
  * Voodoo Rush (`VOORUSH\TOMB.EXE`): `voodoo=true` and 3dfx's
    `GLIDE2X.OVL`, which the settings window downloads onto Z:.
  * Vérité (`RENDVRT`): copy `Tomb.exe` and `spd3d.uc`, renaming the
    executable so the 2D one stays; `machine=svga_verite`,
    `cpu=pentium`, `memsize=32`
    ([Rendition Vérité](../CONFIGURATION.md#rendition-vérité)).
  * PowerVR (`PWRVR\TOMBPCX2.EXE`): `powervr=pcx2`, `cpu=pentium`,
    `memsize=32` (it wants 20 MB free); `TOMBPCX1.EXE` is the same with
    `powervr=pcx1`, and each tells you if the card is the other one
    ([PowerVR PCX1 and PCX2](../CONFIGURATION.md#powervr-pcx1-and-pcx2)).
    F1 and F2 change the resolution, F3 shows it and the frame rate, F4
    shows or hides the PowerVR logo (in the full game only), Z and X
    zoom the camera in and out. F8 switches to single buffering, which
    can be 4 or 5 frames a second faster, going back to 640x480 as it
    does.
  * The versions' saved games share the names `SAVEGAME.x` but don't
    load in each other: one way round the game loads to a black screen,
    the other way it quits with an error about GetHeight.
    [Issue #38](https://github.com/dividebysandwich/rust-dos/issues/38)
    has `TOMBPCX2.EXE` (v2.1e and v2.0e) changed to save as
    `SAVEPCX2.x`, and Unfinished Business's PowerVR version changed to
    save as `SVUBPX.x`, so they can share a folder with the others.
* **Ultimate Domain** (Microids CD): the CD image on D: (the game reads
  its films and speech from it) and an empty folder as C:. The first
  start runs the CD's `INSTALL.BAT`, which asks only for the drive and
  the folder: give drive C and the folder `DOMAIN`. Later starts run
  `ULTIMATE.BAT` in `C:\DOMAIN`
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Ultimate Domain

  [drives]
  C=~/game-files/ultimate-domain/installed
  D="~/game-files/ultimate-domain/Ultimate Domain.cue" cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\DOMAIN\DOMAIN.EXE CALL INSTALL.BAT
  C:
  CD \DOMAIN
  ULTIMATE
  ```

* **Utopia: The Creation of a Nation** (Gremlin's CD release): the CD
  image on D:, and an empty folder as C:. The CD's `INSTALL.EXE` only
  shows the manual and says to run `INSTALL1 D C`, so the first start
  runs that, which copies the game to `C:\UTOPIA`. `CALL` brings the
  profile back once the batch file ends, and the game starts. It asks
  for the graphics card, the music and the language at every start:
  answer 1 (VGA), 2 (AdLib) and 1 (English). The AdLib music plays on
  the Sound Blaster 16's OPL3
  ([`[sound]`](../CONFIGURATION.md#sound)).

  ```ini
  [game]
  name=Utopia: The Creation of a Nation

  [emulator]
  machine=svga_s3
  memsize=16

  [sound]
  sbtype=sb16
  sbbase=220
  irq=7
  dma=1
  hdma=5
  opl=opl3

  [drives]
  C=~/game-files/utopia/installed
  D=~/game-files/utopia/disc.cue cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\UTOPIA\UTOPIA.EXE CALL INSTALL1 D C
  C:
  CD \UTOPIA
  UTOPIA
  ```

* **vQuake** (1.07 beta 5 with its `spd3d.uc`, or 1.08 beta 1, copied
  into the Quake folder): `machine=svga_verite`, `dpmi=false` (it needs
  the CWSDPMI it brings), `cpu=pentium`, `memsize=32`, and `-nocdaudio`
  unless the CD is mounted
  ([Rendition Vérité](../CONFIGURATION.md#rendition-vérité)).
* **Wolf** (the CD): the CD image on D: and an empty folder as C:. The
  first start runs the CD's `INSTALL.BAT`, which starts the installer
  in the CD's `WOLF` folder; install to `C:\WOLF`, the folder `game=`
  below names. Later starts run `WOLF.EXE` there, with the CD in D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Wolf

  [drives]
  C=~/game-files/wolf/installed
  D="~/game-files/wolf/Wolf (USA).cue" cdrom

  [launch]
  game=C:\WOLF\WOLF.EXE
  installer=D:\INSTALL.BAT
  ```

* **Z** (the Bitmap Brothers' CD): the CD image on D: and an empty
  folder as C:. The first start runs the CD's DOS `INSTALL`: pick
  Install Z with the target `C:\Z`, which the profile expects. Its
  sound setup, `SETSOUND.EXE`, picks the cards: Sound Blaster 16 for
  digital audio and General MIDI (or Sound Blaster 16 FM) for music.
  Without a `DIG.INI` its lists open at Gravis UltraSound, at the end,
  and Up reaches the Sound Blaster drivers. Run `SETSOUND` in `C:\Z`
  again to change them. Every start runs `Z.BAT`, which starts
  `ZED.EXE /CD:D` and needs the CD on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Z

  [drives]
  C=~/game-files/z/installed
  D=~/game-files/z/z.cue cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\Z\ZED.EXE INSTALL
  C:
  CD \Z
  Z
  ```

## Windows games on the built-in Windows

[Windows games](../CONFIGURATION.md#windows-games) and
[when a game doesn't run](../CONFIGURATION.md#when-a-game-doesnt-run) cover
the settings most games need: `cpu=pentium_ii` for an invalid opcode,
`windows_version=98se` when a message names the version, more `memsize` when
it runs out. `windows_color_depth` and `windows_resolution` are in
[`[emulator]`](../CONFIGURATION.md#emulator).

These games draw a 640x480 screen, which the 800x600 desktop shows inside a
black border; `windows_resolution=640x480` makes them fill the screen:
Autobahn Raser II, Civilization II: Test of Time, CyberStorm 2: Corporate
Wars, Great Adventures by Fisher-Price: Pirate Ship, The Magic School Bus
Explores the Human Body, the Ocean and the Solar System, Schoolhouse Rock!
America Rock, and Smart Steps 1st to 4th Grade.

* **Adrenix** (the European CD, version 1.04): the CD image on D:, and
  an empty folder as C:. The first start runs the CD's InstallShield
  setup: the Full install into `C:\Program Files\Adrenix`, without
  DirectX. Later starts run `ADRENIXD.EXE`, the Direct3D build, which
  needs a 3dfx card here: it finds no Direct3D device without one
  ([#911](https://github.com/dividebysandwich/rust-dos/issues/911)).
  `ADRENIX.EXE` is the software build. The options offer only 640x480,
  the game's own limit
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Adrenix
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/adrenix/installed
  D=~/game-files/adrenix/disc.cue cdrom

  [launch]
  game=C:\Program Files\ADRENIX\ADRENIXD.EXE
  installer=D:\SETUP.EXE
  ```

* **Age of Empires: Gold Edition**: the disc image goes on D:, and C: is an
  empty folder before the first start. The disc's `AOESETUP.EXE` runs on the
  built-in Windows: pick the Full installation into its default folder,
  which `game=` below names. Builds from before 2026-12-01 show its licence
  page empty and loop after the setup ends; use a newer one. On a Voodoo3
  the game plays random maps and the campaign ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Age of Empires: Gold Edition
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  windows_version=98se

  [drives]
  C=~/game-files/age-of-empires-gold/installed
  D=~/game-files/age-of-empires-gold/aoe.cue cdrom

  [launch]
  game=C:\PROGRA~1\MICROS~1\AGEOFE~1\EMPIRES.EXE
  installer=D:\AOESETUP.EXE
  ```

* **Aliens versus Predator** (US CD): disc 1's image goes on D:, and C:
  is an empty folder before the first start. The disc's `SETUP.EXE`
  runs on the built-in Windows: pick the Full Installation, High
  Quality Sound, and no Mplayer or DirectX. Disc 2 is the music CD,
  which the game plays from while it runs, so the profile puts it in D:
  with `MOUNT` once the setup is done. The Build 98 patch (American
  Release Patch 1) has no setup: copy its files over the installed ones
  in `C:\Program Files\Fox\Aliens versus Predator`
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Aliens versus Predator
  windows=builtin

  [emulator]
  windows_version=98se
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128

  [drives]
  C=~/game-files/aliens-versus-predator/installed
  D=~/game-files/aliens-versus-predator/avp1.cue cdrom

  [autoexec]
  SET TEMP=C:\
  D:
  IF NOT EXIST C:\PROGRA~1\FOX\ALIENS~1\AVP.EXE SETUP.EXE
  MOUNT -u D
  MOUNT D ~/game-files/aliens-versus-predator/avp2.cue
  C:
  CD \PROGRA~1\FOX\ALIENS~1
  AVP.EXE
  ```

* **Beasts and Bumpkins**: the disc image goes on D:, and C: is an empty
  folder before the first start. The disc's `SETUP.EXE` runs on the built-in
  Windows: English, drive C:, the default folder `\Beasts and Bumpkins\`,
  which `game=` below names. Answer No when it offers DirectX 3: DirectX 3's
  setup crashes on the built-in Windows
  ([#1298](https://github.com/dividebysandwich/rust-dos/issues/1298)). The
  game reads its videos and CD music from the disc, so keep it on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Beasts and Bumpkins
  windows=builtin

  [emulator]
  machine=svga_toadforce
  windows_version=98se

  [drives]
  C=~/game-files/beasts-and-bumpkins/installed
  D=~/game-files/beasts-and-bumpkins/beasts-and-bumpkins.cue cdrom

  [launch]
  game=C:\BEASTS AND BUMPKINS\BEASTS.EXE
  installer=D:\SETUP.EXE
  ```

* **Beetle Crazy Cup** (also sold as Beetle Buggin'): the CD image on D:
  and an empty folder as C:. The first start runs the CD's `SETUP.EXE`,
  which installs to `C:\Beetle Crazy Cup`; later starts run
  `beetle.exe` there
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)). The
  menus take the highlighted letter keys.

  ```ini
  [game]
  name=Beetle Crazy Cup
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/beetle-crazy-cup/installed
  D=~/game-files/beetle-crazy-cup/Beetle.cue cdrom

  [launch]
  game=C:\Beetle Crazy Cup\beetle.exe
  installer=D:\SETUP.EXE
  ```

* **Biosys**: both CD images on D:, the Setup CD first, and an empty
  folder as C:. The first start runs the Setup CD's InstallShield
  setup; the Normal install goes to
  `C:\Program Files\Jumpstart Solutions\Biosys`, and the setup doesn't
  ask for the Data CD. At each start the game finds the Setup CD in the
  drive and shows "Insert the program CD-ROM": press Ctrl+F4 to put in
  the Data CD, pick `[-d-]` in the dialog's list, which selects the last
  drive, Z:, and press OK
  ([#1236](https://github.com/dividebysandwich/rust-dos/issues/1236);
  [running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Biosys
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/biosys/installed
  D=~/game-files/biosys/disc1/Biosys.cue ~/game-files/biosys/disc2/Biosys.cue cdrom

  [launch]
  game=C:\Program Files\JUMPSTART SOLUTIONS\BIOSYS\BIOSYS.EXE
  installer=D:\SETUP.EXE
  ```

* **Sid Meier's Civilization II** (the 1996 CD, a Windows 3.1 game):
  the CD image on D: and an empty folder as C:. The first start runs the
  CD's `SETUP.EXE`: take the full install, and accept the WinG and Video
  for Windows 1.1e installs it offers, since the game plays its movies
  through Video for Windows. It installs to `C:\MPS\CIV2`. The game
  plays CD music, so keep the CD on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Sid Meier's Civilization II
  windows=builtin

  [emulator]
  cpu=pentium
  memsize=32
  windows_version=98se

  [drives]
  C=~/game-files/civilization-2/installed
  D=~/game-files/civilization-2/civ2.cue cdrom

  [launch]
  game=C:\MPS\CIV2\CIV2.EXE
  installer=D:\SETUP.EXE
  ```

* **Sid Meier's Civilization II: Multiplayer Gold Edition**: the disc image
  goes on D:, and C: is an empty folder before the first start. The disc's
  `SETUP.EXE` (InstallShield 5) runs on the built-in Windows and installs
  into its default folder, which `game=` below names. At Finish, leave the
  Indeo drivers ticked: the setup then runs the Indeo setup, which the
  game's movies need. The game reads its movies and CD music from the disc,
  so keep it on D: ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Civilization II: Multiplayer Gold Edition
  windows=builtin

  [emulator]
  windows_version=98se
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64

  [drives]
  C=~/game-files/civilization-2-mge/installed
  D=~/game-files/civilization-2-mge/civ2-mge.cue cdrom

  [launch]
  game=C:\Program Files\MicroProse Software\Civilization II Multiplayer Gold Edition\civ2.exe
  installer=D:\SETUP.EXE
  ```

* **CyberStorm 2: Corporate Wars** (version 1.0): the disc image goes on D:,
  and C: is an empty folder before the first start. The disc's `SETUP.EXE`
  (InstallShield) runs on the built-in Windows: pick the Large Install into
  its default folder, `C:\SIERRA\STORM`, which `game=` below names. Answer
  Yes to the sound and MIDI tests, No to replacing the read-only
  `oleaut32.dll` and `olepro32.dll` (and don't ask again), No to the
  MindSpring shortcut, Register Later, and restart later ([running the setup
  on first start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=CyberStorm 2: Corporate Wars
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/cyberstorm-2/installed
  D=~/game-files/cyberstorm-2/cyberstorm-2.cue cdrom

  [launch]
  game=C:\SIERRA\STORM\STORM.EXE
  installer=D:\SETUP.EXE
  ```

* **Cyberswine**: at the display setting QUALITY=4 the film's player
  runs out of texture descriptors in scene 95 and stops, on a real PC
  too. The game fix `cyberswine-texture-leak` lets it play to the end
  ([game fixes](../CONFIGURATION.md#game-fixes)).

  The CD image goes on D: and an empty folder as C:. The first start
  runs the CD's `SETUP.EXE`, which installs the player to `C:\BDE`;
  when it offers DirectX, skip it ([runtimes a setup
  offers](builtin-windows.md#runtimes-a-setup-offers)). Later starts run
  `C:\BDE\PROJECTOR.EXE`
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)). The
  game fix applies by itself.

  ```ini
  [game]
  name=Cyberswine
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  windows_version=98se

  [drives]
  C=~/game-files/cyberswine/installed
  D=~/game-files/cyberswine/Cyberswine.cue cdrom

  [launch]
  game=C:\BDE\Projector.exe
  installer=D:\SETUP.EXE
  ```

* **Deadlock II: Shrine Wars**: the CD image on D: and an empty folder
  as C:. The first start runs the CD's `SETUP\SETUP.EXE` (InstallShield
  5) into its default folder, `C:\Program Files\Accolade\Deadlock II`.
  Take the Maximum setup type, and skip DirectX 5 and NetAccolade. The
  game looks for its CD at the start and reads some of its files from
  it, so keep it on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Deadlock II: Shrine Wars
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/deadlock-2/installed
  D=~/game-files/deadlock-2/deadlock2.cue cdrom

  [launch]
  game=C:\Program Files\Accolade\Deadlock II\DEADLOCK.EXE
  installer=D:\SETUP\SETUP.EXE
  ```

* **Delta Force**: the CD image on D: and an empty folder as C:. The
  first start runs the setup in the CD's `DFSETUP` folder, which
  installs to `C:\Program Files\NovaLogic\Delta Force`; later starts run
  `DF.EXE` there
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)). The
  game draws with its own software renderer.

  ```ini
  [game]
  name=Delta Force
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/delta-force/installed
  D="~/game-files/delta-force/Delta Force (USA).cue" cdrom

  [launch]
  game=C:\Program Files\NOVALOGIC\DELTA FORCE\DF.EXE
  installer=D:\DFSETUP\SETUP.EXE
  ```

* **Demolition Racer** (the European CD): the CD image on D: and an
  empty folder as C:. The first start runs the CD's `SETUP.EXE`:
  Typical, into the default folder, and No when it offers DirectX 7.0a.
  It also installs the Windows Media Audio runtime, which the game needs
  to start. At 1024x768 the default renderer, OpenGL where the window
  has it, holds races at 41 to 60 frames a second, and
  `voodoo_renderer=software` at 8 to 28
  ([#2766](https://github.com/dividebysandwich/rust-dos/issues/2766);
  [running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Demolition Racer
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/demolition-racer/installed
  D=~/game-files/demolition-racer/demolition-racer.cue cdrom

  [launch]
  game=C:\Program Files\Infogrames\Demolition Racer\DR.exe
  installer=D:\SETUP.EXE
  ```

* **Diablo** (the 2000 rerelease on CD): the CD image on D:, and an empty
  folder as C:. The first start runs the CD's `SETUP.EXE`: Install Diablo,
  Agree to the licence, and the folder `C:\Diablo`, which `game=` names. It
  asks for no key. Later starts run the game. Show Credits in its menu ends
  at once: it wants a TrueType Times New Roman
  ([#1337](https://github.com/dividebysandwich/rust-dos/issues/1337);
  [running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Diablo
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/diablo/installed
  D=~/game-files/diablo/disc.cue cdrom

  [launch]
  game=C:\Diablo\Diablo.exe
  installer=D:\SETUP.EXE
  ```

* **Drakan: Order of the Flame**: the CD image on D: and an empty folder
  as C:. The first start runs the CD's `SETUP\SETUP.EXE` (InstallShield
  5) into its default folder, `C:\Program Files\Psygnosis\Drakan`. The
  DirectPlay 6.1a installer that the setup starts fails ("Error loading
  advpack.dll",
  [#691](https://github.com/dividebysandwich/rust-dos/issues/691)); the
  single-player game doesn't need it. Later starts run the game
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Drakan: Order of the Flame
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/drakan/installed
  D=~/game-files/drakan/drakan.cue cdrom

  [launch]
  game=C:\Program Files\PSYGNOSIS\DRAKAN\DRAKAN.EXE
  installer=D:\SETUP\SETUP.EXE
  ```

* **The Elder Scrolls Adventures: Redguard** (US discs, the 3Dfx version):
  disc 1's image goes on D:, and C: is an empty folder before the first
  start. The disc's `SETUP.EXE` (InstallShield 5) runs on the built-in
  Windows: pick the 3Dfx version's button on Select Version, and the default
  folder, which `game=` below names. On Choose Destination Location, Enter
  does nothing; click Next
  ([#2276](https://github.com/dividebysandwich/rust-dos/issues/2276)). The
  game plays its movies and music from disc 2, so the profile puts it in D:
  with `MOUNT` once the setup is done. `REDGUARD.EXE` is the launcher: Play
  Redguard starts the 3Dfx version, which runs under DOS/4GW on the Voodoo
  Graphics card ([3dfx Voodoo
  Graphics](../CONFIGURATION.md#3dfx-voodoo-graphics), [running the setup on
  first start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=The Elder Scrolls Adventures: Redguard
  windows=builtin

  [emulator]
  windows_version=98se
  voodoo=true
  cpu=pentium
  memsize=32

  [drives]
  C=~/game-files/redguard/installed
  D=~/game-files/redguard/disc1.cue cdrom

  [autoexec]
  D:
  IF NOT EXIST C:\PROGRA~1\REDGUARD\REDGUARD.EXE SETUP.EXE
  MOUNT -u D
  MOUNT D ~/game-files/redguard/disc2.cue
  C:
  CD \PROGRA~1\REDGUARD
  REDGUARD.EXE
  ```

* **Enemy Infestation**: the profile in
  [a profile to start from](../CONFIGURATION.md#a-profile-to-start-from)
  installs it with its InstallShield 5 setup and runs it. For a CD
  copied to a folder, give the drive the label `EI` ([the CD's drive
  letter and label](../CONFIGURATION.md#the-cds-drive-letter-and-label)).
* **Evil Islands: Curse of the Lost Soul** (GOG): `builtin_windows=true`,
  `machine=svga_toadforce` ([ToadForce](../CONFIGURATION.md#toadforce))
  and a processor with MMX, `cpu=pentium_mmx` or later; on the default
  486 it stops with "MMX required in this version". GOG's installer
  keeps eight of the game's settings files (`keyboard.ini`, `movie.ini`
  and the `lights*.ini` files) in `gog-support\1457950224\app\config`;
  copy them into the game's `config` folder. Without them the islands
  and the menu have no daylight, only the light of fires, and the intro
  videos don't play. The game needs no registry keys: it starts at
  800x600 in 16 bits without them, and its Options set the rest. On the
  ToadForce it plays the first island, and saves and loads.
* **Fields of Fire: War Along the Mohawk**: `windows_resolution=800x600`,
  the default, for the setup as well as the game, which checks the desktop's
  size; the profile's line keeps it over a `640x480` the configuration file
  may have. The disc image goes on D:, and C: is an empty folder before the
  first start. The disc's `SETUP.EXE` (InstallShield) runs on the built-in
  Windows: pick the Complete install into its default folder, which `game=`
  below names, and untick the readme and DirectX 5 at the end
  ([running the setup on first start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Fields of Fire: War Along the Mohawk
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se
  windows_resolution=800x600

  [drives]
  C=~/game-files/fields-of-fire/installed
  D=~/game-files/fields-of-fire/fields-of-fire.cue cdrom

  [launch]
  game=C:\Program Files\EMPIRE INTERACTIVE\FIELDS OF FIRE\FOF.EXE
  installer=D:\SETUP.EXE
  ```

* **Future Cop: L.A.P.D.**: `windows_color_depth=16` and
  `windows_resolution=800x600`. The menu draws in a window, in the desktop's
  format, and its picture loader takes only 16 bits a pixel: on a deeper
  desktop, such as the 32 bits of the
  [ToadForce](../CONFIGURATION.md#toadforce)'s, the game closes after the
  intro. The menu's window is 640x480, which with its frame doesn't fit a
  640x480 desktop. The disc image goes on D:, and C: is an empty folder
  before the first start. Pick Install on the disc's menu and keep the
  Typical install into its default folder, which `game=` below names, then
  pick Quit on the disc's menu: the profile goes on and starts the game. The
  installer's 3D Setup picks the software renderer for a card it doesn't
  know. For Direct3D, add the lines `C:`,
  `CD "\Program Files\Electronic Arts\Future Cop"` and `SETUP\3DSETUP.EXE`
  to the profile's `[autoexec]` for one start, pick "Direct3D Device 1" and
  accept the warning
  ([running the setup on first start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Future Cop: L.A.P.D.
  windows=builtin

  [emulator]
  machine=svga_toadforce
  cpu=pentium_ii
  memsize=128
  windows_version=98se
  windows_color_depth=16
  windows_resolution=800x600

  [drives]
  C=~/game-files/future-cop/installed
  D=~/game-files/future-cop/future-cop.cue cdrom

  [autoexec]
  SET TEMP=C:\

  [launch]
  game=C:\Program Files\Electronic Arts\Future Cop\FCopLAPD.exe
  installer=D:\AUTORUN.EXE
  ```

* **Galapagos** (Anark): the CD image on D: and an empty folder as C:.
  The first start runs the CD's `SETUP.EXE`: the Standard type into
  `C:\Galapagos`, with its DirectX 5 step. Every start then runs the
  game's launcher, where Display Device picks the renderer: No Hardware
  Acceleration draws in software on the profile's S3, and on a Voodoo3
  (`machine=svga_voodoo3`) Primary Display Driver draws with Direct3D.
  Esc pauses the game and opens its menus
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Galapagos
  windows=builtin

  [emulator]
  machine=svga_s3
  cpu=pentium_ii
  windows_version=98se

  [drives]
  C=~/game-files/galapagos/installed
  D=~/game-files/galapagos/galapagos.cue cdrom

  [launch]
  game=C:\Galapagos\Galapagos.exe
  installer=D:\SETUP.EXE
  ```

* **GeoSafari Animals**: `windows_color_depth=8`. The CD image on D: and an
  empty folder as C:. The first start runs the CD's `SETUP.EXE`: press
  Enter to keep the folder it suggests, `G_Safari`. It then installs
  QuickTime 2.1.1, which plays the game's films, and Acrobat Reader 3.0,
  which opens its guide and activity sheets; install both. Its warning
  that Windows must be restarted after Acrobat Reader can be closed with
  OK, without a restart. Later starts run `GEOANMLS.EXE` in
  `C:\G_SAFARI`
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)). Print
  in the Glossary needs a printer output
  ([`[printer]`](../CONFIGURATION.md#printer)).

  ```ini
  [game]
  name=GeoSafari Animals
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  windows_version=98se
  windows_color_depth=8

  [printer]
  output=pdf

  [drives]
  C=~/game-files/geosafari-animals/installed
  D=~/game-files/geosafari-animals/GSA.ISO cdrom

  [launch]
  game=C:\G_SAFARI\GEOANMLS.EXE
  installer=D:\SETUP.EXE
  ```

* **Glover**: the CD image on D: and an empty folder as C:. The first
  start runs the CD's `SETUP.EXE`, which installs to
  `C:\Program Files\Hasbro Interactive\Glover`; later starts run
  `GLOVER.EXE` there
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)). On
  the built-in Windows it needs none of the driver steps of [its
  Windows image entry](#windows-games-on-a-windows-95-or-98-image).

  ```ini
  [game]
  name=Glover
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  cycles=max
  windows_version=98se

  [drives]
  C=~/game-files/glover/installed
  D=~/game-files/glover/GLOVER.iso cdrom

  [launch]
  game=C:\PROGRA~1\HASBRO~1\GLOVER\GLOVER.EXE
  installer=D:\SETUP.EXE
  ```

* **Grom**: `builtin_windows=true` and `machine=svga_toadforce`
  ([ToadForce](../CONFIGURATION.md#toadforce)). It stops at start with
  an assertion (`screen.Init`) when Direct3D lists no 32-bit texture
  format. A Voodoo3 (`svga_voodoo3`) lists none, as the real card
  didn't, so Grom doesn't run on it. On the ToadForce, at 800x600 in
  16 bits, it reaches its main menu and the tutorial level. Its Wise
  setup runs (tested with the minimum installation). It is on two CDs;
  list both images on the drive line and press Ctrl+F4 when the setup
  asks for the second ([running the
  setup](../CONFIGURATION.md#running-the-setup-on-first-start)).
* **Hardcore 4x4** (the European CD): the CD image on D: and an empty
  folder as C:. The first start runs the CD's `SETUP.EXE` into its
  default folder, `C:\Program Files\Gremlin Interactive\Hardcore 4x4`.
  Later starts run `4X4.EXE`. For the 3dfx version, pick 3DFX
  ACCELERATOR in Options, Game Setup, Screen Resolution, on a Voodoo
  Graphics or a Voodoo3. Quitting a race from its pause menu can stop
  the game with a divide error on a fast PC, a real one too; the game
  fix `hardcore-4x4-quit-fade` stops that and applies by itself ([game
  fixes](../CONFIGURATION.md#game-fixes)). No official patch of the
  game is known.

  ```ini
  [game]
  name=Hardcore 4x4
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/hardcore-4x4/installed
  D=~/game-files/hardcore-4x4/disc.cue cdrom

  [launch]
  game=C:\Program Files\Gremlin Interactive\Hardcore 4x4\4x4.exe
  installer=D:\SETUP.EXE
  ```

* **Impossible Creatures** (GOG release, 1.1 patch 3 hotfix): copy
  the installed game's folder to
  `C:\Program Files\Microsoft Games\Impossible Creatures`, where the
  profile below starts it ([copying an installed
  game](../CONFIGURATION.md#copying-an-installed-game)). It starts
  without its registry keys. It draws with Direct3D 8, and its own list
  of cards (`Drivers\spdx8_config.txt`) turns 32-bit colour off on a
  Voodoo3, so give it a [ToadForce](../CONFIGURATION.md#toadforce):

  ```ini
  [game]
  name=Impossible Creatures
  windows=builtin

  [emulator]
  machine=svga_toadforce
  cpu=pentium_iii
  memsize=256
  windows_version=98se

  [drives]
  C=~/game-files/impossible-creatures/installed

  [launch]
  game=C:\Program Files\Microsoft Games\Impossible Creatures\IC.exe
  ```

* **Interstate '76** (Activision's two CDs): both images on D:, disc 1
  first, and an empty folder as C:. The first start runs disc 1's setup:
  Recommended, the folder it offers
  (`C:\Program Files\Activision\Interstate76`), its DirectX 3 step,
  which ends with the setup saying it is complete, and Register Later.
  Later starts run the game. Missions read disc 2: press Ctrl+F4 when
  the game asks for it, and leave it in, as the CD music plays from it.
  The game runs full screen only: its window mode wants a 256-colour
  desktop and quits after the intro. The default keys drive with the
  keypad's arrows; the grey arrows look around
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Interstate '76
  windows=builtin

  [emulator]
  machine=svga_s3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/interstate-76/installed
  D=~/game-files/interstate-76/disc1.cue ~/game-files/interstate-76/disc2.cue cdrom

  [launch]
  game=C:\Program Files\Activision\Interstate76\I76.EXE
  installer=D:\SETUP.EXE
  ```

* **Iron Helix**: `windows_color_depth=8` (256 colours).
* **Jane's AH-64D Longbow Gold** (Origin's three CDs): install the
  official 1.04F patch, `LBG104E.EXE`, before playing. Version 1.03F,
  the one on the discs, can stop with a black screen when a film
  starts. The three images go on D:, disc 1 first, and an empty folder
  as C:; the first start runs the setup ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)). Then,
  from the host's shell in C:'s `JANES\LBGOLD`, run `rust-dos run
  LBG104E.EXE` and `rust-dos run PATCH.EXE` ([DOS tools from the
  host's shell](../CONFIGURATION.md#running-dos-tools-from-the-hosts-shell)).
  When the game asks for another CD, Ctrl+F4 changes the disc:

  ```ini
  [game]
  name=Jane's AH-64D Longbow Gold
  windows=builtin

  [emulator]
  machine=svga_s3
  cpu=pentium
  memsize=32
  windows_version=98se

  [drives]
  C=~/game-files/longbow-gold/installed
  D=~/game-files/longbow-gold/disc1.cue ~/game-files/longbow-gold/disc2.cue ~/game-files/longbow-gold/disc3.cue cdrom

  [launch]
  game=C:\JANES\LBGOLD\LBWIN.EXE
  installer=D:\SETUP.EXE
  ```

* **Jeff Wayne's The War of the Worlds**: both discs' images on D:,
  disc 1 first, and an empty folder as C:. The first start runs disc
  1's `SETUP.EXE` (InstallShield 5) into its default folder,
  `C:\Program Files\Jeff Wayne's 'The War Of The Worlds'`
  (`C:\PROGRA~1\JEFFWA~1`). The game plays the side of the disc in D:
  when `WOW.EXE` starts: disc 1 the Human campaign, disc 2 the Martian
  one. Ctrl+F4 changes the disc when the game asks for the other
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Jeff Wayne's The War of the Worlds
  windows=builtin

  [emulator]
  machine=svga_toadforce
  toadforce_renderer=opengl
  cpu=pentium_ii
  memsize=128
  cycles=max
  windows_version=98se

  [drives]
  C=~/game-files/war-of-the-worlds/installed
  D=~/game-files/war-of-the-worlds/disc1.cue ~/game-files/war-of-the-worlds/disc2.cue cdrom

  [launch]
  game=C:\Program Files\JEFF WAYNE'S 'THE WAR OF THE WORLDS'\WOW.EXE
  installer=D:\SETUP.EXE
  ```

* **Leadfoot: Stadium Off Road Racing** (Ratbag's CD): the CD image on
  D:, and an empty folder as C:. The first start runs the CD's setup
  (InstallShield 6): the Full install, into the folder it offers. It
  registers the Indeo 5 codec of the intro films with the built-in
  `REGSVR32.EXE`. Later starts run the game's launcher, where Direct3D
  and Glide both work
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Leadfoot: Stadium Off Road Racing
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/leadfoot/installed
  D=~/game-files/leadfoot/disc.iso cdrom

  [launch]
  game=C:\Program Files\Ratbag\Leadfoot\Leadfoot.exe
  installer=D:\SETUP.EXE
  ```

* **MageSlayer** (the CD, with CD music): the CD image (its CUE sheet,
  with the audio tracks) on D:, and an empty folder as C:. The first
  start runs the CD's setup into `C:\Program Files\MageSlayer`; cancel
  the DirectX setup it opens at the end. Later starts run the game. In
  Direct3D on a 3dfx card the console's text can't be read with Blit
  Overlays on Auto: set it to On
  ([#2536](https://github.com/dividebysandwich/rust-dos/issues/2536);
  [running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=MageSlayer
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  windows_version=98se

  [drives]
  C=~/game-files/mageslayer/installed
  D=~/game-files/mageslayer/disc.cue cdrom

  [launch]
  game=C:\Program Files\MageSlayer\mageslay.exe
  installer=D:\SETUP.EXE
  ```

* **The Magic School Bus Explores the Solar System** (Microsoft Home,
  Windows 3.1 CD): `windows_color_depth=8`. The CD image on D: and an empty
  folder as C:. The first start runs the CD's `SETUP.EXE`, which
  installs to `C:\MSKIDS\MSBSOLAR`; later starts run `MSBSOLAR.EXE`
  there
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=The Magic School Bus Explores the Solar System
  windows=builtin

  [emulator]
  cpu=pentium_ii
  windows_version=98se
  windows_color_depth=8

  [drives]
  C=~/game-files/magic-school-bus-solar-system/installed
  D=~/game-files/magic-school-bus-solar-system/MSBSOLAR.cue cdrom

  [launch]
  game=C:\MSKIDS\MSBSOLAR\MSBSOLAR.EXE
  installer=D:\SETUP.EXE
  ```

* **MechCommander** (the US CD): the CD image on D:, and an empty folder
  as C:. The first start runs the CD's `AUTORUN.EXE`: pick Install, and
  go through the InstallShield setup with its install options as they
  are. Answer "Register Later" to MicroProse's registration, accept
  DirectPlay 5.0a's question and its licence, and restart later when it
  asks. Later starts run the game. The sound can break up while a
  campaign or a mission loads
  ([#1359](https://github.com/dividebysandwich/rust-dos/issues/1359)),
  and serial and modem games don't work
  ([#1358](https://github.com/dividebysandwich/rust-dos/issues/1358);
  [running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=MechCommander
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/mechcommander/installed
  D=~/game-files/mechcommander/disc.cue cdrom

  [launch]
  game=C:\Program Files\FASAINTERACTIVE\MECHCMDR\MECHCMDR.EXE
  installer=D:\AUTORUN.EXE
  ```

* **Men in Black: The Game**: the disc image goes on D:, and C: is an empty
  folder before the first start. The disc's `SETUP.EXE` (InstallShield) runs
  on the built-in Windows: pick Maximum, into the default folder `C:\Program
  Files\Men In Black`, which `game=` below names. The game reads its movies
  from the disc, so keep it on D:. Their volume can't be changed in the game
  ([#2563](https://github.com/dividebysandwich/rust-dos/issues/2563))
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Men in Black: The Game
  windows=builtin

  [emulator]
  windows_version=98se
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64

  [drives]
  C=~/game-files/men-in-black/installed
  D=~/game-files/men-in-black/men-in-black.cue cdrom

  [launch]
  game=C:\Program Files\Men In Black\MIB.exe
  installer=D:\SETUP.EXE
  ```

* **Monopoly** (Westwood's CD-ROM version, 1995): the CD image goes on D:,
  and C: is an empty folder before the first start. The CD's `SETUP.EXE`
  runs on the built-in Windows and installs into its default folder,
  `C:\WESTWOOD\MONOPOLY`, which `game=` below names. Keep the default
  options. Answer No when it asks to overwrite the WinG files, and Cancel
  when it offers the Doggie and Freecell sample games: the built-in Windows
  has WinG and runs Win32s programs. At "Setup Complete", pick Return to
  Windows; the profile then starts the game. Click the board to leave the
  intro's attract loop ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Monopoly
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  windows_version=98se

  [drives]
  C=~/game-files/monopoly/installed
  D=~/game-files/monopoly/monopoly.cue cdrom

  [launch]
  game=C:\WESTWOOD\MONOPOLY\MONOPOLY.EXE
  installer=D:\SETUP.EXE
  ```

* **Moto Racer**: `windows_color_depth=16`; it checks the desktop's depth
  before it sets its own mode. For its 3D races, `machine=svga_voodoo3`.
  Start the GOG release's `game.EXE` without the `-FrameRateMax60` parameter
  that GOG's `motoracer.ini` adds: the game stops at "Unknown parameter"
  with it. *Play Link* races between instances in a
  [LAN room](../CONFIGURATION.md#directplay-games-on-the-built-in-windows)
  over the IPX connection, the only one the game takes; it lists the TCP/IP
  one but ignores it, on Windows too.
* **Myth: The Fallen Lords**: `machine=svga_toadforce`
  ([ToadForce](../CONFIGURATION.md#toadforce)). The CD image on D: and
  an empty folder as C:. The first start runs the CD's `SETUP.EXE`:
  keep `C:\Program Files\Myth_TFL`, pick the Large setup type, which
  leaves the films on the CD, and decline DirectX 5. That installs 1.0,
  which draws in software only. For the OpenGL renderer, update it with
  Bungie's 1.3 patch (`Myth I Patch.exe`) and then Project Magma's
  unofficial 1.5 (`MythTFL_15_Update.exe`, with the components it
  offers); both installers run on the built-in Windows. 1.5 keeps the
  1.3 program as `Myth_TFL_old.exe`. Later starts run `MYTH_TFL.EXE`,
  with the CD in D: for the films
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Myth: The Fallen Lords
  windows=builtin

  [emulator]
  machine=svga_toadforce
  renderer=opengl
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/myth-the-fallen-lords/installed
  D="~/game-files/myth-the-fallen-lords/Myth - The Fallen Lords.cue" cdrom

  [launch]
  game=C:\Program Files\MYTH_TFL\MYTH_TFL.EXE
  installer=D:\SETUP.EXE
  ```

* **Myth II: Soulblighter**, updated to Project Magma's 1.8.5: the CD
  image on D: and an empty folder as C:. The first start runs the CD's
  `SETUP\SETUP.EXE` (InstallShield 5): Large Install into the default
  folder, `C:\Program Files\Myth II`. Put Bungie's 1.3 patch
  (`patch 1.3.exe`) and Project Magma's 1.8.5 installer
  (`Myth2_185.exe`) in the folder that is C: before the first start:
  the profile runs them by their DOS names, `PATCH1~1.EXE` and
  `MYTH2_~1.EXE`, in that order, after the setup, and both run on the
  built-in Windows. The 1.8.5 installer keeps the old program as
  `Myth II old.exe`, and its `Myth II.exe` has the short name
  `MYTHII~3.EXE`, which the `IF` lines look for and later starts run.
  The cutscenes stay on the CD, so keep it on D:. The overhead map is
  drawn smaller with Direct3D or OpenGL than with the software renderer
  ([#1047](https://github.com/dividebysandwich/rust-dos/issues/1047))
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Myth II: Soulblighter
  windows=builtin

  [emulator]
  machine=svga_toadforce
  toadforce_renderer=opengl
  cpu=pentium_ii
  memsize=128
  cycles=max
  windows_version=98se

  [drives]
  C=~/game-files/myth-2/installed
  D=~/game-files/myth-2/myth2.cue cdrom

  [autoexec]
  D:
  CD \SETUP
  IF NOT EXIST C:\PROGRA~1\MYTHII~1\UNINST.ISU SETUP.EXE
  C:
  CD \PROGRA~1\MYTHII~1
  IF NOT EXIST MYTHII~3.EXE C:\PATCH1~1.EXE
  IF NOT EXIST MYTHII~3.EXE C:\MYTH2_~1.EXE
  MYTHII~3.EXE
  ```

* **Myth III: The Wolf Age**: the disc image goes on D:, and C: is an empty
  folder before the first start. The disc's `INSTALL\SETUP.EXE`
  (InstallShield 6) runs on the built-in Windows: pick Typical, into the
  default folder, which `game=` below names, and untick GameSpy Arcade. It
  then starts QuickTime 5's installer: pick Recommended, and English for its
  licence, which it offers in Dutch first
  ([#1478](https://github.com/dividebysandwich/rust-dos/issues/1478)). The
  setup's Finish button opens the disc's DemoShield browser; close it. The
  game reads its movies and speech from the disc, so keep it on D:. The
  official 1.0.2 patch, `myth3patch102.exe`, runs on the built-in Windows.
  FlyingFlip's 1.3.1 update has no setup: copy its `Myth3.exe` over
  `MYTH3.EXE`, and its `ffPatch.tag` into the game's `PLUGINS` folder; in
  `PATCHES` or `TAGS` the game doesn't load it ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Myth III: The Wolf Age
  windows=builtin

  [emulator]
  machine=svga_toadforce
  toadforce_renderer=opengl
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/myth-3/installed
  D=~/game-files/myth-3/myth-3.cue cdrom

  [launch]
  game=C:\Program Files\MUMBOJUMBO\MYTH III - THE WOLF AGE\MYTH3.EXE
  installer=D:\INSTALL\SETUP.EXE
  ```

* **Need for Speed Underground 2** (the 2004 CDs): `machine=svga_toadforce`,
  `cpu=pentium_iii` and `memsize=256`, with disc 2's image on D:, as
  that is the disc that the game asks for. It reads the first track's
  pregap when it starts, and the default `cd_pregap=auto` gives it the
  answer it needs, as it does for The Sims 2. The arrow keys and Enter
  work the menus and drive the car:

  ```ini
  [drives]
  C=~/game-files/nfs-underground-2/installed
  D="~/game-files/nfs-underground-2/disc 2.cue" cdrom
  ```

* **Nocturne**: both discs' images go on D:'s line, disc 1 first, and C: is
  an empty folder before the first start. The disc's `SETUP.EXE`
  (InstallShield 5) runs on the built-in Windows: pick Typical, into the
  default folder, which `game=` below names. When it asks for disc 2, press
  Ctrl+F4. Put disc 1 back with Ctrl+F4 before you leave the setup's last
  page: the game starts right after it, from disc 1. The game has SafeDisc
  1, so the image has to be one of the whole disc, such as a BIN and CUE
  ([copy-protection.md](copy-protection.md)). On the ToadForce it plays
  under 20 frames a second at 800x600 ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Nocturne
  windows=builtin

  [emulator]
  machine=svga_toadforce
  toadforce_renderer=opengl
  cpu=pentium_ii
  memsize=256
  cycles=max
  windows_version=98se

  [drives]
  C=~/game-files/nocturne/installed
  D=~/game-files/nocturne/disc1.cue ~/game-files/nocturne/disc2.cue cdrom

  [launch]
  game=C:\Program Files\TERMINAL REALITY\NOCTURNE\NOCTURNE.EXE
  installer=D:\SETUP.EXE
  ```

* **Omikron: The Nomad Soul** on an S3 with a Voodoo2 (`machine=svga_s3`,
  `voodoo=true`, `voodoo_model=voodoo2`): `windows_color_depth=16`. The game
  sets 640x480 in 16 bits on the Voodoo2 and plays its movies through
  DirectShow, which takes its picture format from the S3's desktop. That
  desktop stays at 32 bits, the S3's default, and the movies show as stripes
  and colour noise. Windows 98 SE with an S3 Trio64 and a Voodoo2 also
  reports the display at 32 bits while the Voodoo2's mode is set. On
  `svga_voodoo3` and `svga_toadforce` the game sets its 16-bit mode on the
  display card itself, which DirectShow then reads, so the movies play
  without the setting.
* **Outlaw Racers** (Sold Out Software's CD of 1999): the CD image on
  D:, and an empty folder as C:. The first start runs the CD's
  installer, `D:\DATA\SOLDSET.EXE`, into the folder it offers
  (`C:\Outlaw Racers`). It needs no registry keys. Then the profile runs
  `ORCONFIG` once, while the game has no `config.dat`: choose Hardware
  Acceleration for the Voodoo3, as the game's default is software.
  Later starts run the game
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Outlaw Racers
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/outlaw-racers/installed
  D=~/game-files/outlaw-racers/disc.cue cdrom

  [autoexec]
  IF NOT EXIST C:\OUTLAW~1\OR.EXE D:\DATA\SOLDSET.EXE
  C:
  CD \OUTLAW~1
  IF NOT EXIST CONFIG.DAT ORCONFIG.EXE
  OR.EXE
  ```

* **Phoenix: Deep Space Resurrection** (Team17's two CDs): both images
  on D:, disc 1 first, and an empty folder as C:. The first start runs
  disc 1's InstallShield setup into the folder it offers
  (`C:\Team17\Phoenix`); answer No when it offers DirectMedia and
  DirectX 7. It doesn't ask for disc 2. Later starts run
  `Alternity.exe`, the game itself, on the
  [ToadForce](../CONFIGURATION.md#toadforce)
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Phoenix: Deep Space Resurrection
  windows=builtin

  [emulator]
  machine=svga_toadforce
  toadforce_renderer=opengl
  cpu=pentium_ii
  memsize=128
  cycles=max
  windows_version=98se

  [drives]
  C=~/game-files/phoenix/installed
  D=~/game-files/phoenix/disc1.cue ~/game-files/phoenix/disc2.cue cdrom

  [launch]
  game=C:\TEAM17\PHOENIX\Alternity.exe
  installer=D:\SETUP.EXE
  ```

* **Prince of Persia 3D**: `machine=svga_voodoo3`, `cpu=pentium_ii`,
  `memsize=128`. After the game, its setup offers QuickTime 4, DirectX
  6.1 and Windows Media Player 6. Install QuickTime, which plays the
  game's movies; without it the game skips them. Skip the other two
  ([runtimes a setup
  offers](builtin-windows.md#runtimes-a-setup-offers)).
* **Project IGI: I'm Going In** (the European rerelease CD): the CD image
  goes on D:, and C: is an empty folder before the first start. The CD's
  `SETUP.EXE` (Installer VISE) runs on the built-in Windows: pick English,
  and the default folder, which `game=` below names. On a Voodoo3 the game
  plays at 800x600; the ToadForce offers only 640x480 ([running the setup on
  first start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Project IGI: I'm Going In
  windows=builtin

  [emulator]
  windows_version=98se
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128

  [drives]
  C=~/game-files/project-igi/installed
  D=~/game-files/project-igi/project-igi.cue cdrom

  [autoexec]
  SET TEMP=C:\

  [launch]
  game=C:\Program Files\Eidos Interactive\Project IGI\pc\IGI.exe
  installer=D:\SETUP.EXE
  ```

* **Rage of Mages** (GOG): `cpu=pentium_ii`. The game needs a Pentium; on
  the default 486 the map's unexplored areas show dark blue instead of
  black. Copy the game's folder into a folder of drive C:, such as
  `C:\ALLODS`; at the drive's root it stops at start with an error. Leave
  out GOG's DirectDraw wrapper (`ddraw.dll` and `aqrit.cfg`). Move the
  `Allods` folder, which holds the disc's `MUSIC.RES` and video files, into
  a folder mounted as a CD drive ([`[drives]`](../CONFIGURATION.md#drives)),
  so that it is `D:\ALLODS`. The game reads both places from
  `HKEY_LOCAL_MACHINE\Software\1C\Allods` in a [`.reg`
  file](../CONFIGURATION.md#registry-keys): `"INSTALLDIR"="C:\\ALLODS"`,
  without a backslash at the end, and `"CD"="D:\\"`. Start it with
  `ROM.EXE -1024` (or `-800`) for 1024x768 (800x600); with neither it
  runs at 640x480.
* **Rage of Mages II: Necromancer** (GOG): `cpu=pentium_ii`. On the default
  486, `cycles=auto` holds the game at about 30000 in a mission, where it
  draws 4 to 12 frames a second. Copy the game's folder into a folder of
  drive C:, such as `C:\RAGE2` (any name works, as long as the keys below
  name it). The game reads its folders from
  `HKEY_LOCAL_MACHINE\Software\Rage of Mages 2` in a [`.reg`
  file](../CONFIGURATION.md#registry-keys): `"INSTALLDIR"="C:\\RAGE2"` and
  `"CD"="C:\\RAGE2"`. GOG's folder holds the disc's files, so no CD drive is
  needed. Without `CD` the game says "Incorrect CD or no CD detected" and
  offers only to join a multiplayer game. Start it with `ALLODS2.EXE -1024`
  (or `-800`) for 1024x768 (800x600); with neither it runs at 640x480.
* **Rage Rally** (the 2002 Lithuanian CD): the CD image on D: and an
  empty folder as C:. The first start runs the CD's `SETUP.EXE`
  (InstallShield 7 with Windows Installer), which installs to
  `C:\Program Files\Rage Software\Rage Rally` and writes the game's
  registry keys. Later starts run `RALLY.EXE` there; the first one asks
  for a player name
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Rage Rally
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/rage-rally/installed
  D="~/game-files/rage-rally/Rage Rally.iso" cdrom

  [launch]
  game=C:\Program Files\Rage Software\Rage Rally\rally.exe
  installer=D:\SETUP.EXE
  ```

* **Rent-A-Hero** (the European release on two CDs): both images on D:,
  disc 1 first, and an empty folder as C:. The first start runs disc
  1's `SETUP\SETUP.EXE` (InstallShield 5) into its default folder,
  `C:\Program Files\neoSoftware\Rent-A-Hero`. Ctrl+F4 changes the disc
  when disc 2 is asked for
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Rent-A-Hero
  windows=builtin

  [emulator]
  machine=svga_s3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/rent-a-hero/installed
  D=~/game-files/rent-a-hero/disc1.cue ~/game-files/rent-a-hero/disc2.cue cdrom

  [launch]
  game=C:\Program Files\NEOSOFTWARE\RENT-A-HERO\Rent-A-Hero.exe
  installer=D:\SETUP\SETUP.EXE
  ```

* **Sanity: Aiken's Artifact**: `machine=svga_toadforce`
  ([ToadForce](../CONFIGURATION.md#toadforce)). The CD image on D: and
  an empty folder as C:; it is a SafeDisc disc, so use an image that
  keeps what the protection checks
  ([copy-protection.md](copy-protection.md)). The first start runs the
  CD's `SETUP.EXE`: pick the Full install, which goes to
  `C:\Program Files\Fox\Sanity`, and decline DirectX. Later starts run
  the launcher, `sanity.exe` in the install's `lithtech` folder; its
  Launch Sanity button starts the game
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Sanity: Aiken's Artifact
  windows=builtin

  [emulator]
  machine=svga_toadforce
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/sanity/installed
  D="~/game-files/sanity/Sanity - Aiken's Artifact.cue" cdrom

  [launch]
  game=C:\Program Files\Fox\Sanity\lithtech\sanity.exe
  installer=D:\SETUP.EXE
  ```

* **Shipwreckers!** (Psygnosis CD): it needs a 3D card, and plays on the
  Voodoo3 (`machine=svga_voodoo3`); on a plain SVGA card it says the 3D
  acceleration is insufficient, as on a real one. The CD image on D:
  and an empty folder as C:. The first start runs the CD's `SETUP.EXE`:
  Typical, into the default folder,
  `C:\Program Files\Psygnosis\Shipwreckers!`. The game plays its films
  from the CD, so keep it on D:
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Shipwreckers!
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  windows_version=98se

  [drives]
  C=~/game-files/shipwreckers/installed
  D=~/game-files/shipwreckers/shipwreckers.cue cdrom

  [launch]
  game=C:\Program Files\Psygnosis\Shipwreckers!\Sw.exe
  installer=D:\SETUP.EXE
  ```

* **The Sims 2** (the 2004 US CDs): `machine=svga_toadforce`,
  `cpu=pentium_iii` and `memsize=256`. Disc 1's image goes on D:. The
  game reads the first track's pregap when it starts, which an image of
  its disc doesn't keep, and the default `cd_pregap=auto` gives it the
  answer it needs. With `cd_pregap=zeros`, `SIMS2.EXE` ends with a page
  fault before its first window
  ([#2925](https://github.com/dividebysandwich/rust-dos/issues/2925);
  [CD images](../CONFIGURATION.md#cd-images)):

  ```ini
  [drives]
  C=~/game-files/the-sims-2/installed
  D="~/game-files/the-sims-2/disc 1.cue" cdrom
  ```

* **Sorry!** (Hasbro Interactive's CD): the CD image on D:, and an empty
  folder as C:. The first start runs the CD's InstallShield 3 setup,
  `D:\SETUP\SETUP.EXE`. Take Next on its pages: the folder it offers
  (`C:\Program Files\Hasbro Interactive\Sorry!`) is the one the `IF` line
  checks, and the program folder's list shows a lone "!"
  ([#2264](https://github.com/dividebysandwich/rust-dos/issues/2264)). Press
  OK at the performance test and leave the mouse and keyboard alone for its
  thirty seconds, then OK at "Setup is complete". A RUNDLL message, "Error
  in advpack.dll, Missing entry: LaunchINFSection", comes from DirectX 5's
  DirectPlay setup
  ([#2271](https://github.com/dividebysandwich/rust-dos/issues/2271)): press
  OK, as the game uses the built-in DirectPlay. The setup asks for no
  restart and offers no DirectX choice. The game then starts, and later
  starts go straight to it. It starts from the CD's `SORRY!` folder, the
  working folder of the shortcut the setup makes, which `[launch]` can't
  say, so the profile writes its commands in `[autoexec]` ([running the
  setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Sorry!
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/sorry/installed
  D=~/game-files/sorry/disc.iso cdrom

  [autoexec]
  D:
  CD \SETUP
  IF NOT EXIST "C:\Program Files\Hasbro Interactive\Sorry!\Play.exe" SETUP.EXE
  CD \SORRY!
  "C:\Program Files\Hasbro Interactive\Sorry!\Play.exe"
  ```

* **Star Trek: Deep Space Nine: The Fallen**:
  `machine=svga_toadforce`
  ([ToadForce](../CONFIGURATION.md#toadforce)), with a Rust-DOS from 2
  December 2026 or later
  ([#2756](https://github.com/dividebysandwich/rust-dos/pull/2756)):
  an older one stops at start with `!GAutoRegister`. The CD image on D:
  and an empty folder as C:. The first start runs the CD's `SETUP.EXE`,
  which installs to `C:\Program Files\DS9TheFallen`; later starts run
  `DS9.EXE` in its `system` folder
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Star Trek: Deep Space Nine: The Fallen
  windows=builtin

  [emulator]
  machine=svga_toadforce
  memsize=512
  cycles=max
  renderer=opengl
  voodoo=true
  voodoo_model=voodoo2
  voodoo_scale=2
  voodoo_msaa=2
  fps_cap=auto
  windows_version=98se
  windows_resolution=1024x768

  [drives]
  C=~/game-files/ds9-the-fallen/installed
  D=~/game-files/ds9-the-fallen/StarTrekDeepSpaceNine-TheFallen-Win95-Eng.iso cdrom

  [launch]
  game=C:\Program Files\DS9TheFallen\system\DS9.exe
  installer=D:\SETUP.EXE
  ```

* **Stratosphere: Conquest of the Skies** (the English CD): the CD image on
  D:, and an empty folder as C:. The first start runs the CD's setup,
  `D:\SETUP\SETUP.EXE`: the Maximum Install (327 MB) into `C:\Program
  Files\Stratosphere`, which `game=` names. Later starts run the game, which
  reads the CD as D: ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Stratosphere: Conquest of the Skies
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/stratosphere/installed
  D=~/game-files/stratosphere/disc.cue cdrom

  [launch]
  game=C:\Program Files\STRATOSPHERE\STRAT.EXE
  installer=D:\SETUP\SETUP.EXE
  ```

* **Sub Culture** (US CD, 3dfx version): the CD image goes on D:, and C: is
  an empty folder before the first start. The CD's
  `INSTALL\WINDOWS\SETUP.EXE` (InstallShield 3) runs on the built-in
  Windows: pick the full installation, with the Windows 95, 3dfx and
  Direct3D versions, into the default folder, which `game=` below names.
  Criterion's patch `SCPATCH.EXE` updates the CD's 1.14 to 1.16 and runs on
  the built-in Windows. The profile starts the Glide version, `SC3DFX.EXE`;
  `SC.EXE` and `SCD3D.EXE` are the software and Direct3D ones. The game
  plays its CD music from the disc, so keep it on D: ([running the setup on
  first start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Sub Culture
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  voodoo_renderer=opengl
  cpu=pentium_ii
  memsize=128
  cycles=max
  windows_version=98se

  [drives]
  C=~/game-files/sub-culture/installed
  D=~/game-files/sub-culture/sub-culture.cue cdrom

  [launch]
  game=C:\Program Files\CRITERION STUDIOS\SUB CULTURE\SC3DFX.EXE
  installer=D:\INSTALL\WINDOWS\SETUP.EXE
  ```

* **Test Drive 4**: update it to version 1.2 with its patch,
  TD42UP.EXE, which runs on the built-in Windows. The game fix
  `td4-intro-camera` then keeps the race camera behind the car at any
  frame rate ([game fixes](../CONFIGURATION.md#game-fixes)). On 1.0,
  which the fix doesn't patch, a fast machine starts each race with the
  camera just above the car: press F4 five times to get the chase view
  back, or set `voodoo_fps_cap=30`.

  The CD image goes on D: and an empty folder as C:. The first start
  runs the CD's `SETUP.EXE`, which installs to
  `C:\Program Files\Test Drive 4`; later starts run the 3dfx version,
  `TD4_3DFX.EXE`, there
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)). Copy
  `TD42UP.EXE` into that folder after the install, and for one start
  add the lines `C:`, `CD "\Program Files\Test Drive 4"` and
  `TD42UP.EXE` to the profile's `[autoexec]`.

  ```ini
  [game]
  name=Test Drive 4
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  voodoo_renderer=opengl
  cpu=pentium_ii
  memsize=64
  windows_version=98se

  [drives]
  C=~/game-files/test-drive-4/installed
  D=~/game-files/test-drive-4/TestDrive4.cue cdrom

  [launch]
  game=C:\Program Files\TEST DRIVE 4\TD4_3DFX.EXE
  installer=D:\SETUP.EXE
  ```

* **Timon & Pumbaa's Jungle Games** (a Windows 3.1 game):
  `windows_color_depth=8`. The CD image on D: and an empty folder as C:. The
  first start runs the CD's `SETUP.EXE`: pick Full, then Quick, which
  installs to `C:\DISNEY\JUNGLE`, and answer its MIDI test. The setup
  also puts the game's Hyena font in `C:\WINDOWS\SYSTEM`
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Timon & Pumbaa's Jungle Games
  windows=builtin

  [emulator]
  cpu=pentium_ii
  windows_version=98se
  windows_color_depth=8

  [drives]
  C=~/game-files/timon-and-pumbaa/installed
  D=~/game-files/timon-and-pumbaa/jungle.cue cdrom

  [launch]
  game=C:\DISNEY\JUNGLE\jungle.exe
  installer=D:\SETUP.EXE
  args=C:\DISNEY\JUNGLE\JUNGLE.BIN
  ```

* **The Tone Rebellion**: the CD image on D: and an empty folder as C:.
  The first start runs the CD's `SETUP\SETUP.EXE` (InstallShield 5)
  into its default folder, `C:\Program Files\Tone`. The CD has version
  1.16E; to update it to 1.31E, the last patch, copy `Float.exe` from
  the publisher's English 1.31 patch over `C:\PROGRA~1\TONE\FLOAT.EXE`,
  as the patch's readme says. The game plays its music and intro from
  the CD, so keep it on D:. Ctrl+X leaves the game and keeps it, and
  Resume Game on the title screen brings it back
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=The Tone Rebellion
  windows=builtin

  [emulator]
  machine=svga_toadforce
  toadforce_renderer=opengl
  cpu=pentium_ii
  memsize=128
  cycles=max
  windows_version=98se

  [drives]
  C=~/game-files/tone-rebellion/installed
  D=~/game-files/tone-rebellion/tone-rebellion.cue cdrom

  [launch]
  game=C:\Program Files\TONE\FLOAT.EXE
  installer=D:\SETUP\SETUP.EXE
  ```

* **Tribal Rage** (the CD, patched to 1.02): the CD image on D:, and an
  empty folder as C:. The first start runs the CD's InstallShield 3
  setup: Complete, into the folder it offers (`C:\Tribal Rage`). The
  install points the game's data path at D: (in
  `C:\WINDOWS\TribalRage.ini`), so keep the CD there. Then update the
  game to 1.02: quit it, copy the patch's `TR_102.EXE` into the C:
  folder, and for one start add the lines `C:`, `CD "\Tribal Rage"` and
  `\TR_102.EXE` to the profile's `[autoexec]`, which run it from the
  game's folder. Later starts run the game on the
  [ToadForce](../CONFIGURATION.md#toadforce)
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Tribal Rage
  windows=builtin

  [emulator]
  machine=svga_toadforce
  toadforce_renderer=opengl
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/tribal-rage/installed
  D=~/game-files/tribal-rage/disc.cue cdrom

  [launch]
  game=C:\TRIBAL RAGE\TribalRage.exe
  installer=D:\SETUP.EXE
  ```

* **Wages of War**: `windows_color_depth=8`; it says it must run with 256
  colours and stops on the default desktop, which has more. Its setup
  (InstallShield 3's 32-bit engine) runs, and its archives also unpack
  ([installer archives](#installer-archives)).

  The CD image goes on D: and an empty folder as C:. The first start
  runs the setup in the CD's `SETUP` folder, which installs to
  `C:\Program Files\Wages of War`; later starts run `WOW.EXE` there
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=Wages of War
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se
  windows_color_depth=8

  [drives]
  C=~/game-files/wages-of-war/installed
  D=~/game-files/wages-of-war/WagesOfWar.iso cdrom

  [launch]
  game=C:\Program Files\WAGES OF WAR\WOW.EXE
  installer=D:\SETUP\SETUP.EXE
  ```

* **WarGames** (US CD, v1.01): Direct3D on a Voodoo3. The disc image goes on
  D:, and C: is an empty folder before the first start. The disc's
  `SETUP.EXE` (InstallShield 5) runs on the built-in Windows and installs
  into `C:\WARGAMES`, which `game=` below names. A click on the minimap
  doesn't move the view
  ([#782](https://github.com/dividebysandwich/rust-dos/issues/782))
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)).

  ```ini
  [game]
  name=WarGames
  windows=builtin

  [emulator]
  machine=svga_voodoo3
  cpu=pentium_ii
  memsize=128
  windows_version=98se

  [drives]
  C=~/game-files/wargames/installed
  D=~/game-files/wargames/wargames.cue cdrom

  [launch]
  game=C:\WARGAMES\WARGAMES.EXE
  installer=D:\SETUP.EXE
  ```

* **Warhammer: Shadow of the Horned Rat** (the Windows 95 version):
  its battles load Reality Lab's renderers (`RLFRM256.DLL` and the
  rest of the game's `RL\SOFT` folder) from `RL\SOFT` in the system
  folder. For a [copied
  installation](../CONFIGURATION.md#copying-an-installed-game), copy
  the game's `RL\SOFT` to `C:\WINDOWS\SYSTEM\RL\SOFT`. Without them the
  game crashes when a battle starts.
* **Xenocracy**: its hardware check looks for `GLIDE2X.DLL`, which is
  there only with a 3dfx card: `voodoo=true`, or
  `machine=svga_voodoo3` or `svga_banshee`
  ([the system folder](builtin-windows.md#the-system-folder)).
* **Zanzarah: The Hidden Portal**: `builtin_windows=true` and
  `machine=svga_toadforce` ([ToadForce](../CONFIGURATION.md#toadforce)).
  It reads its DDS textures only when Direct3D lists a compressed (DXT)
  texture format. Without one it reads BMP files, and its BMP reader
  crashes when a level loads. A Voodoo3 (`svga_voodoo3`) lists no DXT
  format, as the real card didn't, so Zanzarah doesn't run on it. On
  the ToadForce, at 640x480 in 16 bits, it loads a save and plays in
  the Fairy Garden.
* **Zax: The Alien Hunter**: the CD image on D: and an empty folder as
  C:. The game's SecuROM checks the disc, so use an image that keeps
  what it checks ([copy-protection.md](copy-protection.md)). The first
  start runs the CD's Inno Setup, `Install Zax.exe` (`INSTAL~1.EXE`),
  into its default folder, `C:\Program Files\Zax`. Its licence and
  information pages show blank boxes
  ([#1492](https://github.com/dividebysandwich/rust-dos/issues/1492)),
  but it installs all the same. Answer "I already have DirectX 8", and
  untick Launch Zax at the end. The game asks for the CD key when it starts
  ([running the setup on first
  start](../CONFIGURATION.md#running-the-setup-on-first-start)):

  ```ini
  [game]
  name=Zax: The Alien Hunter
  windows=builtin

  [emulator]
  machine=svga_toadforce
  windows_version=98se

  [drives]
  C=~/game-files/zax/installed
  D=~/game-files/zax/zax.cue cdrom

  [launch]
  game=C:\Program Files\ZAX\ZAX.EXE
  installer=D:\INSTAL~1.EXE
  ```

* **SafeDisc and SecuROM games**: use an image of the disc that keeps
  what the protection checks. An ISO fails SafeDisc's check, and an
  image without DPM data SecuROM 4.8's, as on Windows 98.
  [copy-protection.md](copy-protection.md) has the image each
  protection needs and the tools that make it.

### Games in other languages

A game translated for a Windows of another language may need that
Windows' locale, `windows_locale` in
[`[emulator]`](../CONFIGURATION.md#emulator). The built-in Windows is a
US English one unless the setting says otherwise.

Set it when a game's text shows as question marks, accented Latin
letters where another alphabet belongs (any Cyrillic or Greek text
comes out as a run like `Ñòàðò`), or the wrong letters with diacritics
(Central European, Turkish and Baltic text). That happens in what
Windows draws for the game: its launcher or setup, dialogs, message
boxes, menus and window titles. Text a game draws with its own fonts
usually shows right under any locale, so a game can have an unreadable
launcher and readable menus.

The locale of each language, by the group of languages that shares a
code page:

* **Baltic**: Estonian `et-EE`, Latvian `lv-LV`, Lithuanian `lt-LT`.
* **Central European**: Croatian `hr-HR`, Czech `cs-CZ`, Hungarian
  `hu-HU`, Polish `pl-PL`, Romanian `ro-RO`, Serbian in Latin script
  `sr-Latn-YU`, Slovak `sk-SK`, Slovenian `sl-SI`.
* **Cyrillic**: Belarusian `be-BY`, Bulgarian `bg-BG`, Russian
  `ru-RU`, Serbian in Cyrillic script `sr-Cyrl-YU`, Ukrainian `uk-UA`.
* **Greek**: `el-GR`.
* **Turkish**: `tr-TR`.
* **Western European**: Danish `da-DK`, Dutch `nl-NL`, English
  `en-GB` and `en-US`, Finnish `fi-FI`, French `fr-FR`, German
  `de-DE`, Italian `it-IT`, Norwegian `nb-NO`, Portuguese `pt-BR` and
  `pt-PT`, Spanish `es-ES`, Swedish `sv-SE`. Their letters are in the
  default locale's code page, so their games' text shows right under
  `en-US` too; their own locale gives their dates, numbers and
  language id.

A locale of the wrong group shows the game's text as described above.
One of the right group but another language shows the text right, with
that language's month names and date and number formats, and a game
that picks its language by the system's language id may pick the wrong
one or English.

Languages of these code pages without a locale of their own (Catalan,
Icelandic, Macedonian, the regional forms of German, French and
Spanish, and others) take the nearest one of their group: a Macedonian
game's text shows right under any Cyrillic locale.

Japanese, Chinese and Korean games
([#1017](https://github.com/dividebysandwich/rust-dos/issues/1017)),
and Hebrew and Arabic ones
([#1018](https://github.com/dividebysandwich/rust-dos/issues/1018)),
have no locale yet. Run those on a
[Windows 95 or 98 image](#windows-games-on-a-windows-95-or-98-image) of
that language.

The almanac carries the setting, so a game with a report gets its
locale as a game starts.

### Installer archives

These games' InstallShield archives were unpacked by
[`rust-dos unpack`](../CONFIGURATION.md#unpacking-installer-archives),
which reads them as a profile's
[`[install]` section](../CONFIGURATION.md#unpacking-the-installer) does,
with every file the same as Unshield's or idecomp's:

* **Oni** (Europe): three cabinet sets (`data1`, `_sys1`, `_user1`).
  Some paths hold one file per language; unpack those by file group.
* **Railroad Tycoon II** (USA): `_SETUP.1`.
* **Rent-A-Hero** (Europe): `data1.cab`, which holds the header, and
  `_sys1.cab`.
* **Wages of War**: `_SETUP.1` and five `.Z` archives.
* **WarGames** (USA) v1.01: `data1.cab` and `_sys1.cab`, with
  `compression=markers` (`--old-compression` for `rust-dos unpack`).
* **Magic: The Gathering - Battlegrounds**: its cabinets have a major
  version 7 header, which the reader refuses.

## Windows games on a Windows 95 or 98 image

[docs/win9x-howto.md](win9x-howto.md) says how to make the image and
which drivers to install, and [3dfx.md](3dfx.md) which 3dfx card a game
needs.

* **Anachronox**: mount disc 2 while you play. Its SafeDisc check reads
  disc 2, as its readme says, and with disc 1 it says it can't find the
  CD ([copy-protection.md](copy-protection.md) has the image it needs).
* **Expendable**: Windows 98 SE on a Voodoo Graphics card,
  `voodoo=true`, `machine=svga_s3virge`, `cpu=pentium_ii`,
  `memsize=128`, and `DisplayDriver [1]` in its `config.txt`
  ([3dfx Voodoo Graphics](../CONFIGURATION.md#3dfx-voodoo-graphics)).
* **Glover**: on a Voodoo3 (`machine=svga_voodoo3`), install the driver
  from 3dfx's Voodoo3 driver CD 1.2 (`3dfx32v3.dll` 4.11.01.1151), not
  the later 1.07.00. With 1.07.00 the picture flickers: about half the
  frames show only the background colour, and the LOADING text is
  missing. 4.11.01.1151 draws it correctly with DirectX 6.1 or 7. It
  was checked only with the driver files of the CD's driver folder
  (`3dfx32v3.dll`, `3dfx16v3.drv`, `3dfxv3.vxd` and the rest) copied over
  those of 1.07.00, installed first as
  [the Voodoo3 driver](win9x-howto.md#the-voodoo3-driver) says; the CD's
  own `Voodoo3.inf` hasn't been tried. On the built-in Windows Glover
  needs neither.
* **GLQuake with the shareware data**: shareware Quake reads no files
  from subfolders outside its pak, so GLQuake can't read what it caches
  in `id1\glquake` and rebuilds its palette table at every start. The
  progress window it shows takes the focus from the full-screen game,
  which stays minimised on the taskbar: Alt+Tab brings it back. A pak
  with the table doesn't help, since shareware Quake refuses "modified
  games". The registered data has neither problem.
* **Incoming** (GOG release): run it without GOG's wrapper DLLs. On a
  Voodoo3 with the 1.07.00 driver it needs DirectX 7
  ([3dfx Voodoo3 and
  Banshee](../CONFIGURATION.md#3dfx-voodoo3-and-banshee)).
* **Moto Racer** (GOG release, `game.EXE`): play it on [the built-in
  Windows](#windows-games-on-the-built-in-windows). On a Voodoo3 image,
  install the driver from 3dfx's Voodoo3 driver CD 1.2 (`3dfx32v3.dll`
  4.11.01.1151), copied over 1.07.00 as for Glover above: with 1.07.00
  the bikes and riders draw as flat white shapes.
* **Oni**: on a Voodoo3, take away a MiniGL `opengl32.dll` from its
  folder. On a Voodoo2, copy `3DFXVGL.DLL` into its folder as
  `OPENGL32.DLL` ([OpenGL games under
  Windows](../CONFIGURATION.md#opengl-games-under-windows)).
* **Quake III Arena** on a Voodoo2: `r_glDriver 3dfxvgl` ([OpenGL games
  under Windows](../CONFIGURATION.md#opengl-games-under-windows)).
* **SubCulture** (3dfx version): Windows 95, `voodoo=true`,
  `machine=svga_s3`, `memsize=64`, `cpu=pentium`. It installs from its
  CD in the image's CD-ROM drive and plays its CD music
  ([3dfx Voodoo Graphics](../CONFIGURATION.md#3dfx-voodoo-graphics)).
* **Wipeout for 3D Rage**: `machine=svga_ati_3drage` and ATI's driver
  4.35 with one line added to its INF
  ([ATI 3D RAGE](../CONFIGURATION.md#ati-3d-rage)).

# Game compatibility notes

## The almanac first

[almanac.rust-dos.com](https://almanac.rust-dos.com) collects players'
reports of the settings games run well with. Rust-DOS asks it in two
ways:

* In the settings window (**Ctrl+F12**), on the Emulator page, *Fetch
  settings from Almanac* lists the games it has for the program started
  last, or for a name you type, and Enter puts the settings of the one
  you pick in place. *Report settings to Almanac* tells it how a game
  played with the settings as they are, which helps the next player.
* With `almanac_auto=true` in
  [`[emulator]`](../CONFIGURATION.md#emulator), a program started from
  the prompt waits a moment while Rust-DOS asks, and starts with the
  settings the almanac recommends; yours come back when it ends. A game
  that has a [game profile](../CONFIGURATION.md#game-profiles) and is
  started from it runs with the profile's settings, and Rust-DOS doesn't
  ask the almanac for it.

A report can also be sent from the host's command line, without starting
the emulator: `rust-dos report` sends the settings a configuration or a
game profile would start the game with
([Reporting a game to the almanac](../CONFIGURATION.md#reporting-a-game-to-the-almanac)).

Rust-DOS finds a game in the almanac by the name, size and checksums of the
program file started last: at its prompt, or on the built-in Windows from
Explorer, a game's launcher or its autorun. `almanac_auto` takes the
settings of a game only when the checksums match, and asks only for programs
started at the prompt. The almanac carries the machine's settings only: the
graphics card, processor, speed, memory, DPMI, the DOS and Windows versions,
the Windows desktop's colour depth (`win32_depth`), size (`win32_desktop`)
and system locale (`win32_locale`), the 3D cards and what draws them
(OpenGL or software), the sound cards, the joystick and the disks'
speeds.

A version a report adds is filed under its program's platform: DOS, Windows
3.1 (an NE file) or Windows 95/98 (a PE file). An installer (`SETUP.EXE`,
`INSTALL.EXE`) leaves the platform open, as a Windows 95 game often comes
with a Windows 3.1 setup. For a Windows version the almanac recommends
`win32=true` even before anyone has reported on it, so with `almanac_auto` a
Windows game started at the prompt runs on the built-in Windows rather than
as its DOS stub, which only says it needs Windows. A report that sets
`win32` itself wins.

Reporting a game as new by a name the almanac has already sends the report
to that game, with a version for the program if the game hasn't one with its
file. Fetching, the notes of the reports the settings come from show under
the game picked: what players wrote, red reports' too, newest first.

## What this page adds

What the almanac can't carry:

* files to copy or remove, drivers, command-line switches and install
  steps;
* settings outside its list, such as `win32_dlls` and `win32_trace`;
* limits that are known;
* games on a Windows 95 or 98 disk image. There the game is started by
  the Windows inside the image, not at Rust-DOS's prompt, so Rust-DOS
  never sees which program runs and can't look it up;
* the program a launcher on the built-in Windows starts. The almanac
  knows a game by the program started at the prompt, so a game whose
  launcher starts the real program is filed under the launcher.

Where an entry also names settings the almanac takes, they can be
fetched from it or reported to it like any other.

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
* **Bao Xiao San Guo Zhi** (`SANGO.EXE`): `pit2_gate_at_start=true` in
  its profile; [`[sound]`](../CONFIGURATION.md#sound) says why.
* **BloodNet** (GOG): GOG's `.bdn` file mounts as a CUE sheet
  ([CD images](../CONFIGURATION.md#cd-images)).
* **Descent**: keep `cycles=auto`, the default. A high fixed `cycles`
  runs it faster than the display's refresh rate, and it plays badly
  there.
* **Descent, Descent 2 and Comanche 3** on a VFX1 headset, and Quake
  1.08, which hasn't been tried: the table in
  [the VFX1 headset](../CONFIGURATION.md#the-vfx1-headset) has each
  one's start command and settings, and [docs/vfx1.md](vfx1.md) their
  resolutions.
* **Doom and Heretic** over a LAN or a serial line:
  [playing over a LAN](../CONFIGURATION.md#playing-over-a-lan) and
  [serial and modem games](../CONFIGURATION.md#serial-and-modem-games).
* **The Jungle Book** (Virgin, 1994) on the AdLib Gold: its setup's
  port is the card's sample port, the card's base + 4, and the game
  reads it as digits 0-9 only (38C reads as 38h). The 380 it offers
  would be a card at 37Ch, which can't be. Put the card at 380h
  (`adlibgold=true`, `adlibgoldbase=380`) and enter 384 in `INSTALL`
  (or `AGOLD 384 7 1` in `JUNGLE.CFG`). The game sends its music to the
  FM chip at 388h, which rust-dos keeps there with the card moved.
* **Lands of Lore: Guardians of Destiny** (3dfx, `LOLG.EXE`):
  `voodoo=true` and `cpu=pentium`, and acceleration on in the game's
  options (`Acceleration_Toggle=On` in `OPTIONS.INI`). It loads 3dfx's
  `GLIDE2X.OVL`, which the settings window's Emulator page downloads
  onto Z: for the card picked. On a Voodoo2 (`voodoo_model=voodoo2`) it
  takes the Voodoo2's overlay: a Voodoo Graphics `GLIDE2X.OVL` beside
  the game finds no card, and the game stops with a page fault.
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
* **vQuake** (1.07 beta 5 with its `spd3d.uc`, or 1.08 beta 1, copied
  into the Quake folder): `machine=svga_verite`, `dpmi=false` (it needs
  the CWSDPMI it brings), `cpu=pentium`, `memsize=32`, and `-nocdaudio`
  unless the CD is mounted
  ([Rendition Vérité](../CONFIGURATION.md#rendition-vérité)).

## Windows games on the built-in Windows

[Windows games](../CONFIGURATION.md#windows-games) and
[when a game doesn't run](../CONFIGURATION.md#when-a-game-doesnt-run)
cover the settings most games need: `cpu=pentium_ii` for an invalid
opcode, `win32_version=98se` when a message names the version, more
`memsize` when it runs out. `win32_depth` and `win32_desktop` are in
[`[emulator]`](../CONFIGURATION.md#emulator).

* **Cyberswine**: at the display setting QUALITY=4 the film's player
  runs out of texture descriptors in scene 95 and stops, on a real PC
  too. The game fix `cyberswine-texture-leak` lets it play to the end
  ([game fixes](../CONFIGURATION.md#game-fixes)).
* **Enemy Infestation**: the profile in
  [a profile to start from](../CONFIGURATION.md#a-profile-to-start-from)
  installs it with its InstallShield 5 setup and runs it. For a CD
  copied to a folder, give the drive the label `EI` ([the CD's drive
  letter and label](../CONFIGURATION.md#the-cds-drive-letter-and-label)).
* **Evil Islands: Curse of the Lost Soul** (GOG): `win32=true`,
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
* **Grom**: `win32=true` and `machine=svga_toadforce`
  ([ToadForce](../CONFIGURATION.md#toadforce)). It stops at start with
  an assertion (`screen.Init`) when Direct3D lists no 32-bit texture
  format. A Voodoo3 (`svga_voodoo3`) lists none, as the real card
  didn't, so Grom doesn't run on it. On the ToadForce, at 800x600 in
  16 bits, it reaches its main menu and the tutorial level. Its Wise
  setup runs (tested with the minimum installation). It is on two CDs;
  list both images on the drive line and press Ctrl+F4 when the setup
  asks for the second ([running the
  setup](../CONFIGURATION.md#running-the-setup-on-first-start)).
* **Iron Helix**: `win32_depth=8` (256 colours).
* **Moto Racer**: `win32_depth=16`; it checks the desktop's depth before
  it sets its own mode. For its 3D races, `machine=svga_voodoo3`. Start
  the GOG release's `game.EXE` without the `-FrameRateMax60` parameter
  that GOG's `motoracer.ini` adds: the game stops at "Unknown parameter"
  with it. *Play Link* races between instances in a [LAN
  room](../CONFIGURATION.md#directplay-games-on-the-built-in-windows)
  over the IPX connection, the only one the game takes; it lists the
  TCP/IP one but ignores it, on Windows too.
* **Omikron: The Nomad Soul** on an S3 with a Voodoo2 (`machine=svga_s3`,
  `voodoo=true`, `voodoo_model=voodoo2`): `win32_depth=16`. The game sets
  640x480 in 16 bits on the Voodoo2 and plays its movies through
  DirectShow, which takes its picture format from the S3's desktop. That
  desktop stays at 32 bits, the S3's default, and the movies show as
  stripes and colour noise. Windows 98 SE with an S3 Trio64 and a
  Voodoo2 also reports the display at 32 bits while the Voodoo2's mode is
  set. On `svga_voodoo3` and `svga_toadforce` the game sets its 16-bit
  mode on the display card itself, which DirectShow then reads, so the
  movies play without the setting.
* **Prince of Persia 3D**: `machine=svga_voodoo3`, `cpu=pentium_ii`,
  `memsize=128`. After the game, its setup offers QuickTime 4, DirectX
  6.1 and Windows Media Player 6. Install QuickTime, which plays the
  game's movies; without it the game skips them. Skip the other two
  ([runtimes a setup
  offers](builtin-windows.md#runtimes-a-setup-offers)).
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
* **Test Drive 4**: update it to version 1.2 with its patch,
  TD42UP.EXE, which runs on the built-in Windows. The game fix
  `td4-intro-camera` then keeps the race camera behind the car at any
  frame rate ([game fixes](../CONFIGURATION.md#game-fixes)). On 1.0,
  which the fix doesn't patch, a fast machine starts each race with the
  camera just above the car: press F4 five times to get the chase view
  back, or set `voodoo_fps_cap=30`.
* **Wages of War**: `win32_depth=8`; it says it must run with 256
  colours and stops on the default desktop, which has more. Its setup
  (InstallShield 3's 32-bit engine) runs, and its archives also unpack
  ([installer archives](#installer-archives)).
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
* **Zanzarah: The Hidden Portal**: `win32=true` and
  `machine=svga_toadforce` ([ToadForce](../CONFIGURATION.md#toadforce)).
  It reads its DDS textures only when Direct3D lists a compressed (DXT)
  texture format. Without one it reads BMP files, and its BMP reader
  crashes when a level loads. A Voodoo3 (`svga_voodoo3`) lists no DXT
  format, as the real card didn't, so Zanzarah doesn't run on it. On
  the ToadForce, at 640x480 in 16 bits, it loads a save and plays in
  the Fairy Garden.
* **SafeDisc and SecuROM games**: use an image of the disc that keeps
  what the protection checks. An ISO fails SafeDisc's check, and an
  image without DPM data SecuROM 4.8's, as on Windows 98.
  [copy-protection.md](copy-protection.md) has the image each
  protection needs and the tools that make it.

### Games in other languages

A game translated for a Windows of another language may need that
Windows' locale, `win32_locale` in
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
locale with `almanac_auto`.

### Installer archives

These games' InstallShield archives were unpacked by
[`rust-dos unpack`](../CONFIGURATION.md#unpacking-installshield-installers),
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

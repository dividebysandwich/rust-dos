# Rust-DOS as a libretro core

Rust-DOS runs in [RetroArch](https://www.retroarch.com/) and the other
[libretro](https://www.libretro.com/) frontends as the core `rust_dos_libretro`.
It is the same emulator as the Rust-DOS program, with the frontend's window,
sound, gamepads, save states and RetroAchievements. It is also how Rust-DOS
runs on Android phones and tablets: in RetroArch for Android, with the core
from the `-libretro-android-` zip (see [Installing](#installing)).

For a handheld, [handhelds.md](../docs/handhelds.md) says which file to take,
which games suit the device, and which settings to change.

## Installing

Take the `rust-dos-<version>-libretro-<system>.zip` for your system from the
[releases page](https://github.com/dividebysandwich/rust-dos/releases), and
copy:

* `rust_dos_libretro.so` (Linux), `.dll` (Windows) or `.dylib` (macOS) into
  the frontend's cores folder (in RetroArch, *Settings → Directory → Cores*);
* `rust_dos_libretro.info` into its info folder (*Core Info*).

On Linux with a glibc from 2.35 to 2.38, such as Ubuntu 22.04, which some
ARM handhelds run, take the zip whose name ends in `-compat`. The others
don't load there, and RetroArch's log says
``version `GLIBC_2.39' not found``. With a glibc older than 2.35, the
`-compat` one doesn't load either. The zips for Linux need a 64-bit
RetroArch.

On a Linux distribution with musl instead of glibc (Alpine, postmarketOS),
take the zip whose name ends in `-musl`: a RetroArch built for musl can't
load the others.

On Android, take the `-libretro-android-<abi>.zip` for the device
(`arm64-v8a` on most phones and tablets, `armeabi-v7a` on 32-bit ones,
`x86_64` for emulators and Chromebooks), copy `rust_dos_libretro_android.so`
to the device and install it in RetroArch with *Load Core → Install or
Restore a Core*.

To build it yourself you need Rust only (no SDL):

```sh
cd libretro
cargo build --release
retroarch -L target/release/librust_dos_libretro.so <content>
```

On Linux with musl, set `RUSTFLAGS="-C target-feature=-crt-static"` first:
rustup's Rust links statically there, which can't make a core.

The libretro buildbot builds the core for RetroArch's *Online Updater* from
[.gitlab-ci.yml](../.gitlab-ci.yml): Windows, Linux, macOS, iOS and tvOS,
Android and webOS. The dynamic recompiler is there on x86-64 and AArch64;
on 32-bit ARM the interpreter runs everything, as it does where the system
allows no JIT (iOS and tvOS without a debugger's), which the core says as it
starts.

## Content

| Content | What the core does |
|---|---|
| none (*Start Core*) | starts at the prompt; C: is an empty folder, `saves/rust-dos/drive_c` |
| a folder | C: is the folder. With a `rust-dos.conf` in it, it is a [game package](../GAME-PACKAGES.md): a profile is made of it in `saves/rust-dos/games` the first time, with its settings, drives, manuals and `[autoexec]`, and what the game writes goes to `saves/rust-dos/saves/<name>` (unless its `[game]` has `overlay=false`). A GOG install or a folder of DOSBox configurations is imported as a game profile |
| `.exe`, `.com`, `.bat` | C: is the program's folder, and the program runs |
| `.dosc` | its game's `.dosz` (or `.zip`) beside it, with the `.dosc` over it (see [Packages made for DOSBox](../GAME-PACKAGES.md#packages-made-for-dosbox)) |
| `.zip`, `.dosz`, `.7z` | a [game package](../GAME-PACKAGES.md): C:, read from the archive where it is, with a profile in `saves/rust-dos/games` made the first time and found after (made again when its configuration changes), from its `rust-dos.conf` if it has one; else it starts its one program, if it has one. What the game writes goes to `saves/rust-dos/saves/<name>` |
| `.conf` | a [game profile](../CONFIGURATION.md#game-profiles), launched; a DOSBox configuration is imported as one first |
| floppy image (`.img`, `.ima`, `.vfd`, `.86f`, …) | A:, with the prompt at A: |
| CD image (`.iso`, `.cue`, `.chd`) | D:, with the prompt at D: |
| hard disk image (`.img`, `.vhd`, `.hdd`) | C:. The image is left as it is: its changes go to a delta file in `saves/rust-dos/saves/<name>`, so one Windows install can be the base of many games (see [`-overlay`](../CONFIGURATION.md#mounting-drives)) |
| `.m3u` | a list of disk images for one drive: the first goes in, the frontend's *Disc Control* changes them (see [Changing discs](#changing-discs)) |

`saves/rust-dos` is the core's folder in the frontend's save directory.
With RetroArch's *Sort Saves into Folders by Core Name*, the directory it
hands over is that folder already, and the core uses it as it is rather
than making a `rust-dos` folder in it; one made there by an older core,
with games in it, is still used.

On Android, content from folders RetroArch reaches through the system's file
picker (Storage Access Framework, `saf://` and `content://` paths) works
through the frontend's file access (VFS): folders as C:, disk and CD images,
archives and `rust-dos.conf` files. DOS sees the files there without their
dates, and renaming a file there copies it.

With the core option **Boot disk images**, floppy and hard disk images start
from their boot sector (`BOOT`) instead, for systems such as Windows 95 and
self-booting games.

A DOSBox `GAME.conf` beside `GAME.zip` or `GAME.dosz`, even one with only
an `[autoexec]`, is imported into the game's profile with the archive as C:
before its commands: `REMOUNT C D` moves the game to D:,
`SUBST` makes one of its folders a drive, and an `IMGMOUNT C` or `BOOT` of an
operating system's image beside it, or named from the OS images folder, takes
C:. `[rust-dos] os=win98se` in it starts the game in that system, as the
**Boot OS** option does. A `GAME.dosc` and the `DOS.YML` in either are used too
(see [Packages made for DOSBox](../GAME-PACKAGES.md#packages-made-for-dosbox)).
A package with launch configurations opens the settings window on the ways to
start it (pick with the D-pad, A to start). A game's gamepad mapping plays on
the first port, its action wheel included (see [Controls](#controls)).

**OS images (optional).** You usually don't need one. DOS games run on
the core's own DOS, and Windows 95, 98 and 3.1 games run on the built-in
Windows (see [Windows games](#windows-games)), with no operating system
installed anywhere. Skip this part unless a game doesn't run that way,
or you know it has to run under the real system.

If you do need one: an OS image is a hard disk image with an operating
system already installed on it, such as Windows 98 SE, and the core can
start a game inside that system instead of on its own DOS. Making the
image means installing the system on it first, as
[win9x-howto.md](../docs/win9x-howto.md) describes. Then:

* Put the image in the `rust-dos/os` folder inside the frontend's system
  folder (in RetroArch, *Settings → Directory → System/BIOS*), for
  example `system/rust-dos/os/win98se.img`. `.img`, `.vhd` and `.ima`
  files are found there.
* The core option **Boot OS** (*System*) lists the images there by file
  name, without the extension: `win98se.img` shows as `WIN98SE`. The
  list is read when the core loads, so reload the core after adding an
  image.
* With an image chosen, loading a game's zip, `.dosz` or folder boots
  that system from the image as C: (`BOOT -l C`) and puts the game on
  D:. The game gets a profile as any package does, with the drives of
  its [`automount` folder](../GAME-PACKAGES.md#the-automount-folder).
* A game with a configuration of its own (a `rust-dos.conf` or
  `dosbox.conf` in it, or a DOSBox `GAME.conf` beside `GAME.zip`)
  ignores **Boot OS** and runs as its configuration says. So do an
  `.exe` loaded directly and disk images loaded as content.
* The image file itself is never written. What the system and the game
  change on C: (a game installed from D: to C:, saved settings) goes to
  a delta file for that game in `saves/rust-dos/saves/<name>`. One
  installed image serves every game, and each game sees only its own
  changes.

At the prompt, `REMOUNT WIN98SE C` (or `IMGMOUNT C WIN98SE`) mounts an
image from that folder by its name.

### Changing discs

RetroArch's *Disc Control* (in the Quick Menu while a game runs) changes
the disc without a keyboard: *Eject Disc*, pick the number under *Current
Disc Index*, *Insert Disc*. It has the images of

* an `.m3u`, or the floppy or CD image that you loaded as content,
* or else of a drive with a list of images, such as one that the game's
  profile mounts:

  ```ini
  [drives]
  D="Game (Disc 1).cue" "Game (Disc 2).cue"
  ```

  With several such drives, it is the one that was mounted, read or
  changed last.

A list that you change while the game runs, in the settings window or with
`MOUNT`, shows up there too. *Load New Disc* puts another image in the
drive, and adds it to the drive's list: a CD in the CD-ROM drive, a floppy
in the floppy drive. It stays there until you close the content.

RetroArch remembers the disc that was in, and the core puts it in again as
the game starts the next time. If the game needs disc 1 to start, put that
in before you quit, or use *Restart*, which starts with disc 1. Only the
discs of the `.m3u` and of the profile's `[drives]` are put in again: not
one from *Load New Disc*, nor those of a list that a command mounts later
or of a game that asks how to start it.

## Windows games

Windows 95 and 98 games, and Windows 3.1 programs, usually need no operating
system image. The core has the built-in Windows: KERNEL32, USER32, GDI32,
DirectX and the other system DLLs are written into the emulator, as its DOS
is, so a Windows game starts from the DOS prompt like a DOS game, with no
Windows files. It starts when a Windows program runs: load the game's
`.exe`, folder or archive as content. The core option **Built-in Windows**
(*System*), `builtin_windows` in the `[emulator]` section of `rust-dos.conf`
and `windows=builtin` in a game profile's `[game]` turn it on from the
start, or off. A GOG install whose launcher starts a Windows program gets
such a profile when it is imported. The core options **Windows version**,
**Windows language**, **Windows resolution** and **Windows color depth** set
`windows_version`, `windows_locale`, `windows_resolution` and
`windows_color_depth` ([CONFIGURATION.md](../CONFIGURATION.md#emulator)); a
change takes effect for the next Windows program that starts when none runs.
[builtin-windows.md](../docs/builtin-windows.md) says how to use it and
install a game from its CD,
[compatibility.md](../docs/compatibility.md#windows-games-on-the-built-in-windows)
lists the games known to run, and
[Windows games](../CONFIGURATION.md#windows-games) in CONFIGURATION.md has a
profile to start from.

Booting an installed Windows 95 or 98 from an OS image with **Boot OS**
(see [Content](#content)) is the fallback. Use it for a game the
built-in Windows doesn't run yet (it stops with a message naming the
function it lacks), or when the game has to behave exactly as on real
Windows: the built-in DLLs cover what the tested games call, and
[What differs from Windows 98](../docs/builtin-windows.md#what-differs-from-windows-98)
lists where they behave differently. The image needs Windows installed
in it first, as [win9x-howto.md](../docs/win9x-howto.md) describes.

## Settings

Settings come in layers, each over the one before:

1. Rust-DOS's defaults;
2. `rust-dos.conf` in the frontend's system folder, in `system/rust-dos/`
   (or `system/` itself), with every setting of
   [CONFIGURATION.md](../CONFIGURATION.md) and `[drives]` and `[autoexec]`;
3. the core options (*Quick Menu → Core Options*), each of which leaves the
   setting to `rust-dos.conf` until it is changed;
4. the content's own profile or `rust-dos.conf`.

The core options are in five groups: *System*, *Video*, *Audio*, *Input*
and *Advanced*, which has what few games need: the sound cards' ports,
IRQs and DMA channels, the ToadForce's memory, gamma and identity, and
the built-in Windows' color depth. A card's options show only while the
machine has that card, as the layers above give it or an option just
changed in the menu does: the ToadForce's with the ToadForce, the 3dfx
OpenGL options with a 3dfx card, the Vérité's with the Vérité, the Sound
Blaster's and the Ultrasound's with those cards, and the built-in
Windows' unless it is off. A frontend without core options of version 2,
or one that can't call the core back to show and hide them, shows them
all.

Before 1.11.0 the built-in Windows' options had other keys, which the
frontend saves their values under: `rust_dos_win32`,
`rust_dos_win32_version`, `rust_dos_win32_locale`, `rust_dos_win32_desktop`
and `rust_dos_win32_depth` are now `rust_dos_builtin_windows`,
`rust_dos_windows_version`, `rust_dos_windows_locale`,
`rust_dos_windows_resolution` and `rust_dos_windows_color_depth`. A value
saved under an old key carries over: the core moves it to the new key,
which the frontend then saves, unless the new key has a value of its own.
A frontend that can't set an option keeps the value under the old key, and
the core still reads it from there. The old keys are hidden from the menu.
A frontend without core options of version 2 starts the new keys at their
defaults. The core also gives `rust-dos.conf` and the profiles the new
names of the settings, as
[CONFIGURATION.md](../CONFIGURATION.md#the-built-in-windows) says.

A SoundFont (`soundfont=`) is set in `rust-dos.conf`; a relative path is
relative to its folder, so the file can be put beside it, and a path can start
with one of
[RetroArch's folders](#the-same-configuration-on-windows-and-android).
The Roland MT-32 (`midisynth=mt32`) finds its ROMs in a `mt32-roms` folder of
the system directory or of its `rust-dos` folder, by their contents, or in
the folder that `mt32roms=` names. It also needs munt's library
(`libmt32emu`) on the system.
The Roland Sound Canvas (`midisynth=sc55`) finds its ROMs in a `sc55-roms`
folder of the system directory or of its `rust-dos` folder, by their contents
(zip archives too); the core doesn't download them. An `ultrasnd` folder in
either, with `ULTRASND.INI` and the `MIDI` folder of your own copy of the
Ultrasound's software, takes the place of the built-in patches.

The settings window (**Ctrl+F12**, `DOSCONFIG` at the prompt, or **L3+R3** on
the gamepad) is there too: F2 saves into `rust-dos.conf`, or into the game's
profile while one plays. Hardware changes wait for the program running to end,
as in the program; the memory size (`memsize`) changes when the content starts
again.

### Settings from the Almanac

The core can look a game up in the [Rust-DOS
Almanac](https://almanac.rust-dos.com), as the program does, and offer the
settings, the gamepad mapping and, on a device with a touchscreen, the touch
settings that players reported for it. It asks once whether it may: the
first game that would be looked up waits with a window, which has what is
sent. Nothing is sent before you go on from it. Your answer goes into
`rust-dos.conf` as `almanac_auto_lookup`, or without that file into the file
`asked` in the core's folder in the save directory. The core option
*Automatic almanac lookup* changes it, and goes before the file. With Esc (B
on the gamepad) you are asked again after the frontend was restarted.

When the almanac has something for a game, a window shows what would
change:

* **Apply** keeps the settings and starts the game with them. For a game
  with a profile they go into the profile, and for a program loaded by
  itself (`.exe` or `.com`) into the file `almanac-answers` in the core's
  folder in the save directory. The next start has them and sends nothing.
  Your own gamepad mapping and touch settings always go before the
  almanac's.
* **Not now** asks again after the frontend was restarted.
* **Never for this game** is kept for this game, and **Turn off automatic
  almanac lookup** for all of them, in the core option too if you had set
  it.

The game waits at most three seconds for the almanac, and any key, button,
click or touch ends the wait. Without a connection it starts with your
settings, and no other game waits until the frontend is restarted.

Not looked up are:

* a game whose configuration has [known-good
  settings](../CONFIGURATION.md#known-good-settings) that still match;
* a copy [sold with
  Rust-DOS](../CONFIGURATION.md#shipping-rust-dos-with-a-game), whose
  configuration says `version_check=never` or
  `almanac_auto_lookup=never`;
* disk images and batch files (`.bat`);
* a game whose commands don't name its program, at its first start only:
  the core notes in the profile which program ran.

Loading a save state while a game waits ends the wait, and the question
comes with the next start. The frontend's run-ahead, preemptive frames and
netplay use states from the start on, so with any of them on you aren't
asked, and no new settings are used: start a game once without them.
Settings that a game has from the almanac already stay.

The frontend sizes its rewind buffer as a game is loaded. When **Apply**
gives the game more memory, its states no longer fit there, and rewinding
works again from the next start.

The core asks the frontend for OpenGL when it looks a game up, as the
settings can bring a 3D card. Once it has sent a request, or you want to be
asked another time, it stays in memory until the frontend is closed.

### The same configuration on Windows and Android

RetroArch's folders are in different places on a PC and on a phone. A path
in a configuration can start with the folder's name instead, and the core
puts in the folder that this RetroArch has:

| Name | The folder, in RetroArch's *Settings → Directory* |
|---|---|
| `${RETROARCH_SYSTEM}` | *System/BIOS* |
| `${RETROARCH_ROMS}` | *File Browser*: set it to your ROMs folder on each device. While it isn't set, a line that uses the name does nothing, and the log says so |

The name comes first in the path, in capitals, and `/` works on every
system. Take these folders, the same on both devices:

```
system/                    RetroArch's System/BIOS folder
    awe32.raw
    FatBoy-v0.790.sf2
    mt32-roms/             the MT-32's ROMs
        MT32_CONTROL.ROM
        MT32_PCM.ROM
    sc55-roms/             the Sound Canvas's ROMs
    rust-dos/
        rust-dos.conf      your settings for every game
roms/                      RetroArch's File Browser folder
    dos/
        Monkey Island.zip
        Monkey Island.conf
    Manuals/
        Monkey Island.pdf
```

**For every game**, name the files once in `system/rust-dos/rust-dos.conf`.
The games' own configurations then don't have to:

```ini
[sound]
awe32rom=${RETROARCH_SYSTEM}/awe32.raw
soundfont=${RETROARCH_SYSTEM}/FatBoy-v0.790.sf2
mt32roms=${RETROARCH_SYSTEM}/mt32-roms
sc55roms=${RETROARCH_SYSTEM}/sc55-roms
```

`awe32rom`, `mt32roms` and `sc55roms` can be left out here: the core looks for
`awe32.raw` and the folders `mt32-roms` and `sc55-roms` in the system folder by
itself.

**For one game**, a [game profile](../CONFIGURATION.md#game-profiles) such as
`roms/dos/Monkey Island.conf`, which you load as the content, can pick
another synthesizer, SoundFont or manual. Its settings go over those of
`rust-dos.conf`:

```ini
[game]
name=The Secret of Monkey Island
manual=${RETROARCH_ROMS}/Manuals/Monkey Island.pdf|Manual

[sound]
midisynth=soundfont
soundfont=${RETROARCH_SYSTEM}/FatBoy-v0.790.sf2

[drives]
C="Monkey Island.zip"

[autoexec]
C:
MONKEY
```

`Monkey Island.zip` has no folder in front, so it is the one beside the
`.conf`. The names work in `[drives]` too, here for a CD:

```ini
[drives]
C="Monkey Island.zip"
D="${RETROARCH_ROMS}/dos/Monkey Island.cue"
```

In `[drives]`, a path with a space needs quotes. In `[sound]` and `[game]`,
paths have none, with a space or without.

**In a package**, the `rust-dos.conf` inside a game's folder or archive can
use the names for `soundfont`, `awe32rom`, `mt32roms`, `sc55roms` and
`manual` only, and for files in these folders. Everything else in it stays in
the game's own folder
([Configurations that come with a
game](../CONFIGURATION.md#configurations-that-come-with-a-game)).

The program for Windows, Linux and macOS has none of these folders. It
leaves out a line with one of the names, and prints a warning.

## The 3dfx Voodoo with OpenGL

With the core option **3dfx Voodoo** on and **3D renderer** set to Auto (the
default) or OpenGL, the frontend's OpenGL draws the card's picture, as the
program's window does: at **3dfx OpenGL scale** times its resolution
(`voodoo_scale`), with **3dfx OpenGL antialiasing** (`voodoo_msaa`) and
**3dfx OpenGL dithering** (`voodoo_dither`, the card's dither pattern, on by
default). That needs RetroArch's `glcore` or `gl` video driver: OpenGL 3, or
OpenGL ES 3 as RetroArch has on Android. With another driver, such as
`vulkan`, RetroArch switches to one of them for the core where **Allow Cores
to Switch the Video Driver** is on, under **Settings > Core**. The renderer
is picked when content is loaded; without such a driver, or with **3D
renderer** set to Software, the software renderer draws the card. Where
there is no such driver, a message says so: at each start with **3D
renderer** on OpenGL, and with Auto once, until OpenGL has drawn again. It
names that setting where RetroArch answers that it can't switch. RetroArch
gives a core OpenGL only as content is loaded: after turning that setting
on, or changing **3D renderer** from Software, load the content again, as a
restart of the game isn't enough. With OpenGL ES, antialiasing takes the
pixels' resolved colours where a draw blends, as on a desktop driver without
`GL_ARB_sample_shading`. A Voodoo3 or Banshee (`machine=svga_voodoo3` or
`svga_banshee`) is drawn the same way, the core option **3dfx Voodoo**
aside: the renderer composes its whole desktop, with the video overlay and
the hardware cursor, and does the card's 2D operations on the GPU, as in the
program's window. Save states and the settings window work as with the
software renderer; while the settings window or the performance overlay is
open, the card's picture is the software one.

Each mode of the card that a game draws with gets a shader of its own,
which a slow graphics chip draws faster. The game can pause for a moment
when a mode comes in for the first time, as the frontend's driver compiles
it then. The finished shaders are kept in `saves/rust-dos/shaders`, and the
next start loads them before the game draws. If RetroArch ends twice in a
row while shaders are made or loaded, the core takes that for a crash of the
graphics driver and makes none until the driver or the core changes. The
folder can be deleted, and the core then tries again.

## The ToadForce with OpenGL

With `machine=svga_toadforce`, the frontend's OpenGL draws the ToadForce's
triangles, as the program's window does, unless `renderer` is `software`
(the core option **3D renderer** set to Software). That needs desktop OpenGL
3.2 or OpenGL ES 3.0, as RetroArch has on Android, through the same video
drivers; the core asks for it when content with a ToadForce is loaded.
Without it the card draws on the processor, which a 3D game at a high
resolution doesn't keep up with, and a message says so where **3D renderer**
is OpenGL. A 16- or 32-bit picture is shown from the GPU's copy when that
has all of it, and is read back into the card's memory while the settings
window, the performance overlay, the action wheel or a monochrome monitor
needs it. Other pictures, save states and the program's own reads of card
memory are read back too, as is everything the GPU has before the frontend
takes its OpenGL context away.

The core options **ToadForce memory**, **ToadForce OpenGL scale**,
**ToadForce gamma** and **ToadForce identity** (*Advanced*) set
`toadforce_memory`, `toadforce_scale`, `toadforce_gamma` and
`toadforce_identity`.

## Sound cards

The core options under *Advanced* set the Sound Blaster's port, IRQ, DMA
and high DMA (`sbbase`, `irq`, `dma` and `hdma`) and the Gravis
Ultrasound's port, IRQ and DMA (`gusbase`, `gusirq` and `gusdma`), for
a game whose setup only offers other values. A change takes effect when
no program runs.

## Controls

* **Keyboard**: every key of a PC keyboard. RetroArch's hotkeys take some
  keys first; turn on *Game Focus* (Scroll Lock by default) to give the whole
  keyboard to DOS. The keyboard layout DOS types with is the core option
  *Keyboard layout* (US by default).
* **Mouse**: RetroArch's mouse is the DOS mouse (*Mouse speed* scales it).
  With *Right stick moves the mouse*, the gamepad's right stick moves it and
  R2 and L2 are its buttons.
* **Direct touch** (*Automatic* by default): for a touchscreen and games in
  which you point at things, such as adventures, strategy and management
  games. Tap to left-click instead of using the frontend's relative mouse.
  Move the finger to drag, for a selection box, a slider or an item: the
  left button goes down where the finger first touched, and comes up where
  it lifts. A drag that leaves the picture goes on at its edge. A finger
  that moves less than a fortieth of the picture still taps. Put a second
  finger down within 100 ms to right-click at the first finger's position.
  The right button stays down until both fingers lift. Otherwise a long
  press holds the left button. With *Direct touch: long press* on *Right
  click*, it right-clicks after half a second instead, and the second finger
  has that long too. A second tap close to the first and within 300 ms of it
  clicks in the same place, for a double-click. While the option is *On*,
  *Right stick moves the mouse* does nothing. *Automatic* is off unless the
  device has a touchscreen and the game's profile has
  [`[touch]`](../CONFIGURATION.md#touchscreens) settings, or you took them
  from the almanac. The long press has an *Automatic* of its own. To have it
  in one game without a profile, choose *Manage Core Options → Save Game
  Options* in RetroArch's core options before you turn it on. Choose *On,
  hide pointer* to hide the pointer the core draws, which includes one that
  a game gives its Direct3D 8 or 9 device, but not one the game draws
  itself. It is for programs that ask the mouse driver or the built-in
  Windows where the pointer is. Leave it off for a system started from a
  disk image, such as Windows 98, and for games that steer by the mouse's
  motion: they only see how far the mouse moved, so their pointer doesn't
  land under the finger.
* **Gamepads**: the gamepad in port 1 is what *Quick Menu → Controls →
  Port 1 Controls → Device Type* says:
  * *Automatic* (the default) plays with the game's [gamepad
    mapping](../CONFIGURATION.md#gamepad-mappings) if it has one. In other
    games it presses the PC's keys, as *Gamepad as keyboard* does, until the
    game reads the joystick. Then it is the joystick, and the buttons a
    joystick doesn't have keep their keys: Start is Enter and Select Esc, so
    you can still open the game's menu, and Y Space and X Shift while there
    are two joysticks (see below). It presses keys again a second after
    the game stops reading the joystick. **Gamepad** on the settings window's
    Emulator page makes it always the one or the other. That is `pad=joystick`
    or `pad=keys` in the `[joystick]` section of `rust-dos.conf` or of a
    game's profile.
  * *Gamepad (game port joystick)* is always the joystick: the left stick
    or the D-pad, and B and A as its two buttons. The others press no keys.
  * *Gamepad as keyboard* always presses keys, those of the game's gamepad
    mapping or else these: the D-pad and the left stick are the cursor
    keys, B Ctrl, A Alt, Y Space, X Shift, Start Enter, Select Esc, L and R
    Page Up and Page Down, L2 Tab and R2 Backspace. Pick it if the D-pad does
    nothing on *Automatic*: some games read the joystick all the time, even
    when it is off in their options.

  RetroArch forgets the device type unless you save it: *Quick Menu →
  Controls → Manage Remap Files* has *Save Game Remap File* for the game and
  *Save Core Remap File* for all games. The gamepad in port 2 is the second
  joystick, or a keyboard with those keys if you set it so. The game port has
  that joystick without a second gamepad too, and with two joysticks each has
  two buttons. Set port 2's device type to *None* to give the first one the
  right stick too, and Y and X as buttons 3 and 4.

  RetroArch also plays port 1 with some of the keyboard's keys, and keeps
  those keys from DOS: X is the RetroPad's A and the right Shift its Select,
  so they press Alt and Esc where the gamepad presses keys. Turn on *Game
  Focus* to play or type with the keyboard: then each key is only itself.
* **Ctrl+F4** puts the next disk in the drives mounted from lists of images.
* **Ctrl+Shift+M** shows the running game's manuals and extras (its
  profile's `manual=` lines and `saves/rust-dos/games/<name>.extras`) over
  the picture.
* **Ctrl+Shift+F12** shows the performance overlay.

The program's save state, fast forward, rewind, pause and recording hotkeys
are the frontend's own here.

## Save states and RetroAchievements

Save states hold the whole machine, as the program's do, and the frontend
keeps them; rewind works through them. Files on the host and in disk images
aren't part of a state.

A state loads only into a machine with the memory it was saved with. The
core refuses any other, and its message names both sizes: set the core
option **Memory (restart)** to the state's size and start the content
again. An older state of a Windows game with no memory size set can have 16
or 32 MB, where the game now gets 64 MB.

RetroAchievements are the frontend's: the core gives it the MS-DOS memory
map the DOS achievement sets read, with the game's memory at address 0. The frontend knows DOS games by
their `.zip` or `.dosz` archive, so load them that way for their
achievements. The Rust-DOS program's own RetroAchievements client isn't in
the core.

## What isn't in the core

* The program's CRT shaders (the frontend has shaders of its own).
* MIDI out of the host's MIDI ports (`midisynth=host`).
* The debug server.
* The check for a newer version of Rust-DOS, *Fetch settings from Almanac*
  and *Report settings to Almanac*.

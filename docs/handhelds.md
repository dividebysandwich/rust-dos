# Rust-DOS on a handheld

On a handheld, Rust-DOS runs as a core in
[RetroArch](https://www.retroarch.com/). This page says which file to take,
which games suit which device, and which settings to change. The core's
[README](../libretro/README.md) has every detail.

* [Install the core](#install-the-core)
* [Add your games](#add-your-games)
* [Which games fit your device](#which-games-fit-your-device)
* [Settings that matter](#settings-that-matter)
* [Playing with the buttons](#playing-with-the-buttons)
* [Playing with a touchscreen](#playing-with-a-touchscreen)
* [Saving and switching off](#saving-and-switching-off)
* [Without a connection](#without-a-connection)

## Install the core

Take the file for your device from the
[releases page](https://github.com/dividebysandwich/rust-dos/releases):

| Device | File |
|---|---|
| Android | `-libretro-android-arm64-v8a.zip` |
| Android, 32-bit | `-libretro-android-armeabi-v7a.zip` |
| Linux with glibc 2.39 or newer, such as the RG Vita Pro's own system | `-libretro-linux-aarch64.zip` |
| Linux with glibc 2.35 to 2.38, such as the RG35XX Pro's own system | `-libretro-linux-aarch64-compat.zip` |

If you don't know the glibc version, try the first Linux file. When the core
doesn't load and RetroArch's log says ``version `GLIBC_2.39' not found``,
take the one that ends in `-compat`.

* **On Linux,** copy `rust_dos_libretro.so` into RetroArch's cores folder and
  `rust_dos_libretro.info` into its core info folder. *Settings → Directory*
  names both (*Cores* and *Core Info*). On the RG Vita Pro, put both files in
  `/storage/cores`: RetroArch shows it as `/tmp/cores`.
* **On Android,** copy `rust_dos_libretro_android.so` to the device, and in
  RetroArch choose *Load Core → Install or Restore a Core*.

The Linux files need a 64-bit RetroArch. The RG35XX Pro's own system needs a
start file for that.

### The RG35XX Pro's own system

The system's menu starts a 32-bit RetroArch, which can't load the core.
There is a 64-bit one beside it, `retroarch64`, and a small file in the
menu's *PORTS* list starts a game with it:

1. On the SD card, make the folder `rust-dos` in `Roms/PORTS`. Copy
   `rust_dos_libretro.so` from the `-compat` zip and your game's zip into
   it.
2. Save these lines as a text file in `Roms/PORTS`, with the game's name and
   the ending `.sh`, such as `Doom.sh`. Put the name of your zip after
   `game=`: one without `$` or quotation marks. The lines must end as on
   Linux (LF), which Notepad++ and VS Code can set.

   ```sh
   #!/bin/sh
   # Plays a game with Rust-DOS in the system's 64-bit RetroArch.
   game="Doom.zip"

   folder="$(cd "$(dirname "$0")" && pwd)/rust-dos"
   # That RetroArch needs the newer of the system's two SDL2 libraries,
   # the last one here.
   mkdir -p /tmp/rust-dos-lib
   for sdl in /usr/lib/aarch64-linux-gnu/libSDL2-2.0.so.0.*; do
     ln -sf "$sdl" /tmp/rust-dos-lib/libSDL2-2.0.so.0
   done
   export LD_LIBRARY_PATH=/tmp/rust-dos-lib
   # Settings of its own, so that the other RetroArch keeps its settings.
   settings="$folder/retroarch.cfg"
   [ -f "$settings" ] || cp /.config/retroarch/retroarch.cfg "$settings"
   exec /mnt/vendor/deep/retro/retroarch64 -c "$settings" \
     -L "$folder/rust_dos_libretro.so" "$folder/$game"
   ```

3. Restart the device: the menu reads its list only when it starts. The game
   is under *RA Game → PORTS*.

For another game, put its zip into `rust-dos` too, copy the start file under
another name, change `game=`, and restart the device. These games have
RetroArch settings of their own, in `rust-dos/retroarch.cfg`. If they are
too quiet, look at the line `audio_volume` there.

### The RG Vita Pro's own system

Start your games from the device's *Ports* list: the launcher sets the
processor, the memory and the graphics chip to full speed for them.
RetroArch from the tools menu can run at lower clocks than a game from this
list, which makes heavy 3D games slower. Each game needs a small start file:

1. In the `ports` folder of your games (`/storage/roms/ports` on the
   device), make the folder `rust-dos`. Copy `rust_dos_libretro.so` and your
   game's zip into it. The start file uses this copy of the core, and the
   one in `/storage/cores` is for games that you load in RetroArch itself.
   When you update Rust-DOS, replace both.
2. Save these lines as a text file in `ports`, with the game's name and the
   ending `.sh`, such as `Doom.sh`. Put the name of your zip after `game=`:
   one without `$` or quotation marks. The lines must end as on Linux (LF),
   which Notepad++ and VS Code can set.

   ```sh
   #!/bin/bash
   # Plays a game with Rust-DOS in RetroArch.
   game="Doom.zip"

   source /etc/profile
   # The device's buttons to end a game end RetroArch.
   set_kill set "retroarch"
   folder="$(cd "$(dirname "$0")" && pwd)/rust-dos"
   /usr/bin/retroarch --appendconfig /usr/config/retroarch/retroarch64bit-append.cfg \
     -L "$folder/rust_dos_libretro.so" "$folder/$game"
   ```

3. Restart the device, so that the launcher reads its list again.

If you set *CPU SCALING GOVERNOR* for a game or a system in the device's
menu, choose `performance` or leave it unset: `ondemand` and the saving
modes slow the memory down too, and heavy 3D games with it.

A game started this way uses the settings of the device's RetroArch. Its
saves go into the folder `rust-dos` too, [beside the
zip](#saving-and-switching-off).

## Add your games

Put each game in a zip of its own. The first start makes a profile for it,
which keeps the game's settings. What the game saves goes to [a folder of
its own](#saving-and-switching-off), and the zip stays as it is. Leave the
zip in its place and with its name: a zip that was moved or renamed starts
without its saves and settings. You can also load a game's `.exe` from a
folder. It then saves into that folder, and has no settings of its own.

* **To try a game,** choose the core with *Load Core*, then the zip with
  *Load Content*.
* **To have your games in a list,** use *Import Content → Manual Scan*: pick
  the folder with your zips and Rust-DOS as the core.

The first game waits at a question: whether Rust-DOS may look games up in
the [Almanac](#without-a-connection). The line is ticked, which means yes.
For no, press A on it to take the tick away. Then go down to *Go on* and
press A. With B the game starts, and you are asked again after RetroArch was
restarted.

If a zip has more than one program and Rust-DOS doesn't know which to start,
you get the DOS prompt. Type the program's name with the [on-screen
keyboard](#playing-with-the-buttons), or put a `rust-dos.conf` with the
start command into the zip. [Game packages](../GAME-PACKAGES.md) shows how,
also for games with a CD. Do it before you change the game's settings or
buttons: with a new `rust-dos.conf`, the profile is made anew.

Windows 95 and 98 games need no Windows: Rust-DOS has its own. Install the
game with Rust-DOS on a PC, where a mouse and a keyboard are at hand, as
[the
tutorial](../TUTORIALS.md#a-windows-95-or-98-game-installed-from-its-cd-image)
shows, but without the line `overlay=true`. For the handheld, zip what is in
the folder that is the game's drive C:. That zip needs:

* `REGISTRY.REG`, which Windows games keep their settings in. It is in that
  folder.
* A [`rust-dos.conf`](../GAME-PACKAGES.md) with the `[emulator]` lines of
  the game's profile and, in `[autoexec]`, the commands that start the game.
  Without it you get the DOS prompt.

## Which games fit your device

**A small device** with four Cortex-A53 cores, such as the RG35XX Pro, is for
DOS games. Many 2D games run at full speed: platformers, pinball, adventures
and shoot-'em-ups. Early 3D is the limit. Doom draws about 31 pictures a
second, where a fast PC draws 35. DOS Quake draws about 11. Windows 3D games
such as Quake II are too slow to play.

**A stronger device** with fast cores, such as the RG Vita Pro (Rockchip
RK3576), also plays 3D games for Windows and 3dfx cards from the late 1990s.
Quake II at 640x480 draws about 32 pictures a second, and Test Drive 4 about
20 in a race. The heaviest games of those years, such as Carmageddon II, are
still too much.

## Settings that matter

Open RetroArch's *Quick Menu → Core Options*. Leave everything as it is
until a game gives you a reason. A change counts for all games, unless you
choose *Manage Core Options → Save Game Options* first. If it does nothing
in a game, that game has a setting of its own, from the Almanac or from the
settings window. Change it there: press L3 and R3 together, and X to save.

### Speed

**CPU speed** (*System*) decides how fast the emulated PC is.

* **Auto** is the right start. You have it until you change something: the
  menu shows it as *rust-dos.conf's*. It finds the speed that the game
  needs.
* **A fixed number** helps if sound breaks up because the game asks for more
  than the device has. Try 10000, then 8000, then 5000. The game draws fewer
  pictures, but it runs in time and sounds right. The settings window takes
  any number: on the RG35XX Pro, Realms of Chaos goes from about 90% of its
  speed to 99% at 6000. Too low a number makes a 3D game jerky: at 20000,
  Doom draws 12 pictures a second there.
* **A range** suits a game whose speeds you know. Type `auto 10000-60000` in
  the settings window: the game runs at the higher number, or at the most
  your device holds under it. RetroArch's sound has to be on for that. If
  the device can't hold the lower number, the game runs in slow motion: try
  **Auto** there.

If a game stays slow or its sound keeps breaking up, whatever you set, the
device is too slow for it. Lower the details and the resolution in the
game's own options. If that isn't enough, choose another game. When games of
the same age run well on your device, please [report
it](https://github.com/dividebysandwich/rust-dos/issues).

### Picture

* **A 3D card:** a 3D game needs one in the emulated PC, which has none at
  first. Turn on *3dfx Voodoo* for a DOS game with a 3dfx version, or choose
  a card as *Display adapter* for a Windows game. [3dfx cards](3dfx.md) says
  which. The options for a card show only while the PC has it.
* **Video driver:** nothing to change, `vulkan` included. The graphics chip
  draws 3D games through OpenGL ES 3, and RetroArch switches to a driver
  that has it when such a game starts. If 3D games are much slower than you
  expect, check that *Allow Cores to Switch the Video Driver* (*Settings →
  Core*) is on: without it, the processor draws them. After you turn it on,
  load the game again. *Restart* isn't enough.
* **3D renderer:** leave it on its default. *Software* makes the processor
  draw. Where the processor has to draw all the same, a message says so and
  names the setting above if that is why: once with the default, and at each
  start with *OpenGL*.
* **3dfx OpenGL scale:** set it to 1x. The default of 2x draws four times as
  many pixels, and a 640x480 screen can't show them. On a sharper screen, go
  back to 2x for a game that has speed to spare.
* **3dfx OpenGL antialiasing** and **ToadForce OpenGL scale:** leave them off
  and at 1x.
* **Resolution:** 640x480 in the game is enough for a small screen, and
  faster than 800x600. Text and small buttons are also easier to see and to
  hit.

The first time that a 3D game shows something new, it can pause for a
moment. With a 3dfx card, the next start doesn't.

### Sound

If sound crackles though the game runs at full speed, raise *Audio Latency
(ms)* in RetroArch's audio settings in steps of 16. The higher it is, the
later sound comes. When the game itself is too slow, this doesn't help: lower
the speed as above.

### What to leave off

* **Run-ahead and preemptive frames:** they save and load the whole PC again
  and again while you play.
* **Rewind:** it keeps copying the PC's memory, 64 MB or more in a Windows
  game.
* **CPU core: Interpreter:** much slower. Use it only for a game that fails
  with *Auto*.
* **RetroArch's shaders:** they take time on the graphics chip that a 3D game
  needs.

## Playing with the buttons

You don't have to set anything up. In a game played with the keyboard, the
buttons press keys:

| Button | Key |
|---|---|
| D-pad, left stick | Arrow keys |
| Start, Select | Enter, Esc |
| B, A | Ctrl, Alt |
| Y, X | Space, Shift |
| L, R | Page Up, Page Down |
| L2, R2 | Tab, Backspace |

When a game reads the joystick, the pad becomes the joystick, and Start and
Select still are Enter and Esc. If the D-pad does nothing, choose *Quick
Menu → Controls → Port 1 Controls → Device Type → Gamepad as keyboard*.
RetroArch keeps that choice only if you save it: *Controls → Manage Remap
Files → Save Game Remap File*.

**A mapping of its own** suits a game that needs other keys. Press L3 and R3
together to open the settings window, go to *Emulator → Map the gamepad's
buttons*, pick a button's row and press A to choose its key. X saves the
mapping for this game. Some games come with one, or the
[Almanac](#without-a-connection) offers it.

**The action wheel** puts more keys on one button, such as a shooter's
weapons. Give a button the action *Action wheel* and fill in the wheel's
rows below. In the game, hold the button, point with the left stick, and let
go. [Gamepad mappings](../CONFIGURATION.md#gamepad-mappings) has an example.

**The on-screen keyboard** types a name, a command or a rare key. Hold
Select and R for a second to open it. B closes it. The D-pad moves, A
presses the key, Y is Space, X Backspace and Start Enter. R turns to the F
keys.

**The mouse:** turn on the core option *Right stick moves the mouse*. R2 is
then the left button and L2 the right one. *Mouse speed* makes it faster or
slower.

**To quit,** save in the game, then choose *Quick Menu → Close Content*.
`EXIT` at the DOS prompt does the same.

## Playing with a touchscreen

The RG Vita Pro and Android devices have a touchscreen, the RG35XX Pro
doesn't. Without one, play mouse games with the right stick, as above.

With the core option **Direct touch** (*Input*), the mouse pointer goes where
you touch. On *Automatic*, it is on for a game whose profile turns it on, or
whose Almanac settings do once you take them, and off for the others. *On*
and *Off* go before both.

| Finger | What the mouse does |
|---|---|
| Tap | Left click |
| Two quick taps in the same place | Double-click |
| Second finger down right after the first | Right click where the first finger is |
| Hold | Holds the left button |
| Touch and move | Drags with the left button: a selection box, a slider, an item |

**Turn it on** for adventures, strategy and management games, and other games
where you point at things. *On, hide pointer* also hides the pointer that
Rust-DOS draws. Many games draw their own, which stays.

**Leave it off** for games that steer by the mouse's movement, such as
shooters, and for a Windows or DOS started from a disk image. The pointer
doesn't land under your finger there. With *On*, the right stick doesn't
move the mouse. With *Automatic*, a stick that you made the mouse still
does, and a touch switches back to tapping.

To keep your choice for one game, choose *Manage Core Options → Save Game
Options* in the core options, then set it.

To share your choice with other players, write it into the [`[touch]`
section](../CONFIGURATION.md#touchscreens) of the game's profile and [report
the game on the Almanac's
website](compatibility.md#sharing-your-settings) with that file. A choice
that you made only in RetroArch's core options isn't reported.

### A strategy game

1. Turn on *Direct touch* for this game, as above, if the Almanac didn't.
2. If you hold the device with both hands, set *Direct touch: long press* to
   *Right click*. One thumb then selects with a tap and gives orders with a
   long press. Start your drags without waiting: a finger that rests for
   half a second before it moves clicks right.
3. In the game, choose 640x480, so that units are large enough to hit.
4. Select one unit with a tap, and several by dragging a box around them.
5. Move the view with the D-pad, if the game scrolls with the arrow keys, or
   drag on the small map. In games that scroll at the screen's edge, drag a
   finger over the edge of the picture: the view scrolls until you tap
   somewhere. The drag also draws a selection box, and the tap clicks. So
   select your units after you have scrolled, and if the left button gives
   orders, start the drag where the box catches none of them.
6. For a hotkey, open the on-screen keyboard and tap the key, or put it on a
   button with a mapping.

## Saving and switching off

* **The game's own saves** are written while the game saves. Then close the
  game, or shut the device down from its menu. Cutting the power right after
  a save can lose it.
* **A system started from a disk image,** such as Windows 98, has to be shut
  down first, as on a real PC.
* **Save states** (*Quick Menu → Save States*) keep the whole PC at that
  moment, in RetroArch's save states folder. What you did since the last one
  is lost when you switch off. A state loads only with the memory size it was
  saved with, so save in the game too.

The games' saves and profiles are in the folder `rust-dos` in RetroArch's
saves folder, or in the core's own folder if RetroArch sorts saves by core.
The RG Vita Pro's own settings put that folder beside the zip instead. For
games started from *Ports*, it is the folder that the zip is in: `games` and
`saves` there hold them. Back up that folder and the states. For a game that
you load as an `.exe`, back up its own folder too.

## Without a connection

Everything works offline. The core sends nothing before it has asked you.

The first game that it could look up brings a question: may Rust-DOS ask the
[Almanac](https://almanac.rust-dos.com) for settings that other players
reported? The window shows what would be sent. If you say yes, a game waits
at most three seconds for the answer, and any button ends the wait. When the
Almanac has something for the game, a second window shows it, and *Apply*
keeps it for this game. Without a connection the game starts with your
settings. The core option *Automatic almanac lookup* changes your answer
later.

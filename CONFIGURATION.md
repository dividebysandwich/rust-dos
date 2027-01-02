# Configuring Rust-DOS

Rust-DOS takes its settings from a configuration file, from the settings
window while it runs (Ctrl+F12), and from game profiles for games that need
settings of their own. This page is the reference, to look settings up in.
To get a game running, start with the [README](README.md#start-here) and the
[tutorials](TUTORIALS.md), which have whole configurations to copy.
[REFERENCE.md](REFERENCE.md) describes the DOS prompt, the keys and save
states.

## Settings most often changed

Most games need none of these. When one needs something, it is usually one
of them:

| Setting | Section | What it changes |
|---|---|---|
| `scale`, `fullscreen` | `[emulator]` | The window's size, or fullscreen ([the window and the picture](#the-window-and-the-picture)) |
| `aspect`, `filter`, `upscaler`, `shader` | `[emulator]` | How the picture is scaled up: its shape, how sharp its pixels are, smoothed pixel art, and a CRT look ([the window and the picture](#the-window-and-the-picture), [pixel art upscalers](#pixel-art-upscalers), [CRT shaders](#crt-shaders)) |
| `cycles` | `[emulator]` | The emulated CPU's speed: `auto` (the default), `max` or a number ([processor and speed](#processor-and-speed)) |
| `cpu`, `memsize` | `[emulator]` | The processor and the memory. Windows games want `cpu=pentium_ii` ([processor and speed](#processor-and-speed), [memory](#memory)) |
| `machine` | `[emulator]` | The video card the game finds ([choosing a video card](#choosing-a-video-card)) |
| `voodoo` | `[emulator]` | Adds a 3dfx Voodoo for DOS games' 3dfx versions ([3dfx settings](#3dfx-settings)) |
| `voodoo_renderer`, `toadforce_renderer`, `voodoo_scale`, `toadforce_scale` | `[emulator]` | Whether your CPU or your graphics card draws the 3D of a 3dfx card (the add-on Voodoo, a Voodoo3 or a Banshee) or of a ToadForce, and how sharp its picture is ([choosing a renderer](#choosing-a-renderer)) |
| `fps_cap` | `[emulator]` | The most frames a second a game shows ([frame rate cap](#frame-rate-cap)) |
| `sbtype`, `midisynth`, `soundfont` | `[sound]` | The sound card and what plays MIDI music ([`[sound]`](#sound)) |
| `master`, `sb`, `fm`, `midi` | `[mixer]` | Volumes ([`[mixer]`](#mixer)) |
| `C=`, `D=` | `[drives]` | The folders and images the game's drives are ([`[drives]`](#drives), [mounting drives](#mounting-drives)) |

## Contents

* Basics: [the configuration file](#configuration-file), where it is and
  what it looks like, [the settings window](#settings-window) and [the
  on-screen keyboard](#on-screen-keyboard).
* The picture: [video and rendering](#video-and-rendering), which explains
  the video card the game sees, what draws its picture on your computer and
  how the window shows it; [video cards](#video-cards), each card in detail;
  the [frame rate cap](#frame-rate-cap), [pixel art
  upscalers](#pixel-art-upscalers) and [CRT shaders](#crt-shaders).
* [Settings reference](#settings-reference): every setting in
  [`[emulator]`](#emulator), [`[sound]`](#sound), [`[mixer]`](#mixer),
  [`[joystick]`](#joystick), [`[network]`](#network), [`[serial]`](#serial),
  [`[phonebook]`](#phonebook), [`[printer]`](#printer),
  [`[achievements]`](#achievements), [`[shell]`](#shell), [`[vr]`](#vr),
  [`[vfx1]`](#vfx1), [`[hotkeys]`](#hotkeys), [`[drives]`](#drives),
  [`[autoexec]`](#autoexec) and [`[launch]`](#launch).
* Games: [game profiles](#game-profiles), [Windows games](#windows-games),
  [game fixes](#game-fixes) and [RetroAchievements](#retroachievements).
* Drives: [mounting drives](#mounting-drives), [CD images](#cd-images),
  [disk images](#disk-images), [disk speed and
  noises](#disk-speed-and-noises), and [booting a disk
  image](#booting-a-disk-image) such as Windows 95 or 98.
* Network: [networking at a glance](#networking-at-a-glance), which says
  what the IPX driver, rooms, relays and the network card each do; [playing
  over a LAN](#playing-over-a-lan), [serial and modem
  games](#serial-and-modem-games) and [a relay on a
  server](#a-relay-on-a-server).
* [3D scene and VR](#3d-scene-and-vr): the picture on a screen in a Blender
  scene, in the window or in a VR headset.
* [Command-line options](#command-line-options), [what Rust-DOS
  sends](#what-rust-dos-sends) over the internet, and [shipping Rust-DOS
  with a game](#shipping-rust-dos-with-a-game).

## Configuration file

rust-dos reads a DOSBox-style configuration file. It uses the first file it
finds, and never merges files:

1. The file given with `-c/--config FILE`. If that file doesn't exist,
   rust-dos exits with an error.
2. `rust-dos.conf` in the current working directory.
3. `rust-dos.conf` in the directory holding the rust-dos executable. Put one
   there to keep the log, shell history and downloaded ROMs beside the
   executable. For a shared library across configurations, see
   [Portable mode](#portable-mode).
4. `rust-dos.conf` in the per-user configuration directory:

   | Platform | Directory |
   |---|---|
   | Linux | `~/.config/rust-dos/` (or `$XDG_CONFIG_HOME/rust-dos/`) |
   | Linux, the Flatpak | `~/.var/app/io.github.dividebysandwich.rust-dos/config/rust-dos/` |
   | macOS | `~/Library/Application Support/rust-dos/` |
   | Windows | `%APPDATA%\rust-dos\` |

If none of these exists, rust-dos writes a commented template (a copy of
[`rust-dos.conf.example`](rust-dos.conf.example)) to the per-user directory.
The template changes nothing until you edit it. `--no-config` ignores all
configuration files.

```ini
[emulator]
scale=2
cycles=auto

[drives]
C=~/dos
A=~/dos/floppy floppy -label DISK1
D="~/dos/My CD" cdrom -label GAMECD

[autoexec]
@ECHO OFF
D:
```

Mistakes in the file are printed as warnings; the emulator still starts.

### Your own configuration file

Your own file is the one beside the executable (in [portable
mode](#portable-mode), the one in its data folder), or without it the
per-user one. A few settings are read from there only, whichever file the
others come from, so a game's configuration can't set them:

* `print_command` and `open_with` of [`[printer]`](#printer) and `mt32lib`
  of [`[sound]`](#sound), which start a program of your computer or load a
  library;
* `guest_mounts` of [`[emulator]`](#emulator), which lets batch files and
  programs mount any folder;
* `hostaccess` of [`[network]`](#network), and the numbers of
  [`[phonebook]`](#phonebook) that may call this computer.

In another file they do nothing, and with `--no-config` they are off.
Rust-DOS warns of them, of `hostaccess` only if it starts with that file.
The libretro core's own file is the one in the frontend's system folder,
unless that is in the game's folder.

### A setting's value, its default, or nothing

For each setting, a file says one of three things:

* `cycles=20000`: this value. It stays when a later Rust-DOS has another
  default, also if you chose the value that is the default today
  (`cycles=auto`).
* `cycles=default`: the default of the Rust-DOS that runs, whatever that
  is. In a game's profile it stands over what your configuration says, and
  it takes back a line above it in the same file.
* No line: the file says nothing. A game's profile then leaves the setting
  to your configuration, and your configuration leaves it to the default.

Every setting takes `default`, except those where the word is a value of
its own: paths and names (such as `soundfont`, `capture_dir` and `room`)
and the prompt's colors (`prompt_color` and the others), for which
`default` is the screen's own. Those take an empty value instead:
`soundfont=` is the default, over your configuration too. `game_fixes`
takes both. Write `game_fixes=` in a file that Rust-DOS 1.11.0 reads too:
with `game_fixes=default` it looks for a fix of that name and doesn't
start.

The settings window writes `default` for what you haven't chosen. Files
that Rust-DOS 1.11.0 and earlier saved have the default's value there
instead, and don't say which of them you chose. Rust-DOS takes the values
in your configuration that equal the default for ones you didn't choose if
there are 100 or more of them, and writes `default` for them the next time
you save. That counts for `cd_pregap=zeros` too, the default of those
versions. If you want one of them to stay, choose it again.

### Configurations that come with a game

A game's folder or archive can have a configuration of its own. A
`rust-dos.conf` found in the working directory, a [game
package](GAME-PACKAGES.md) and an imported game can use only what is in
their own folder or archive: the drives and `-overlay` folders of
`[drives]`, the images of a `BOOT` line in `[autoexec]`, and settings such
as `docpath` and `soundfont`. In the libretro core, its `soundfont`,
`awe32rom`, `mt32roms`, `sc55roms` and `manual` can also be in [RetroArch's
folders](libretro/README.md#the-same-configuration-on-windows-and-android),
written with their names, such as `${RETROARCH_SYSTEM}/General.sf2`. The
systems in your `os` folder are allowed by name, but not with `-inplace`.
One that is a folder or a floppy image has to be mounted with `-ro` or
`-overlay`, unless the game's changes are kept apart (`overlay=true`).
`launcher=` in `[game]`, which reads another configuration, isn't used. A
`.dosz` can go over another `.dosz` beside it; for an archive with another
ending, Rust-DOS asks.

`MOUNT` in its `[autoexec]` or in a batch file of the game follows the
rules in [What programs can mount](#what-programs-can-mount). The `MOUNT`
lines of a DOSBox configuration become drives as it is imported, so they
are checked here. The game profiles in a `games` folder beside a
`rust-dos.conf` in the working directory keep to that directory as the
file does. A game that you import there, or whose drives you allow, uses
them until you close Rust-DOS; with `--config rust-dos.conf` they are
always used. Save states and the list of installed games name folders of
your computer too. While Rust-DOS runs with such a file, they are in
`folders` beside your own configuration, in a folder for each working
directory, and are there again when you start in the same one. If saves
from an earlier version lie beside the file, a message says how to use
them.

A game can write to its own disk images and to the sheets of its CD
images. If one of them starts to use a file in another folder after you
imported the game (an image that takes its data from there, or a sheet
through a link), Rust-DOS names the file and asks before the game starts.
So it does if a `BOOT` line names a file of your computer that you weren't
asked about. If you say no, the game doesn't start. A yes is kept in the
game's profile (`parents=` in `[game]`, with `|` between several), and you
are asked again only about other files. With `--hidden` nobody can answer,
and the game doesn't start.

A message over the picture and the log name each line that isn't used. If
you trust the file, allow it:

* For a `rust-dos.conf` in the working directory, name it:
  `rust-dos --config rust-dos.conf`. A file named this way may use any
  folder.
* For a game's drives, answer the question that Rust-DOS asks as you
  import the game or drop it onto the window. It lists each drive with its
  full folder and whether the game may change files there. Leaving them
  out is the default. A game that can't start without what was left out,
  its C: or the disk that its `BOOT` line starts, asks again at each start.
* On the command line, `--import PATH` with `--hidden` lists the drives
  and leaves them out; `--allow-outside-drives` allows them. A game given
  as `PATH` alone with `--hidden` starts without them too, unless its C:
  or the disk it boots is among them.
* In a game's profile (`games/<name>.conf`), a line that was left out
  starts with `#outside `. Take that away to use the line.

DOSBox's own configuration (`dosbox.conf` and such files in the folder
where DOSBox, DOSBox Staging or DOSBox-X keeps your settings) is yours:
its drives are imported without a question.

Your own files, and one named with `--config`, can mount any folder, a
whole drive of your computer included: `C=C:\` in `[drives]` makes your
C: the emulated C:, to read and write. A program can then change
everything on that drive that you can, apart from Rust-DOS's own files.

A batch file or shortcut that comes with a game and starts Rust-DOS
itself is a program on your computer like any other, and nothing here
limits it.

Programs in the emulated machine can't change Rust-DOS's own files, even
where a drive shows them: the executable, the libraries and
`portable.ini` beside it, your configuration files, and what Rust-DOS
keeps beside them: the profiles in the `games` folder, the records of
installed games, the save states, the finished shaders, the downloaded
phone book and the prompt's history. The folder `states` beside a
configuration file in use is Rust-DOS's, and so are `folders` and
`shaders` beside your own: a game that is on a drive with them can't
make or change files there.

### What programs can mount

You can mount any folder and disk image of your computer: in `[drives]`
and `[autoexec]` of your own configuration, in the settings window, and at
the prompt until the first program runs. A program can type and write
batch files as you do. So these mount only what is in the folders and
images that you mounted since Rust-DOS started, or that you allowed for
the game:

* batch files, `C:\AUTOEXEC.BAT` among them;
* the commands of a game's profile, and the `[autoexec]` of a
  `rust-dos.conf` found in the working directory;
* what is typed at the prompt once a program has run, or a save state of
  an earlier start was loaded.

While a game from the Games page or from its package runs, only the
drives mounted for it count: the folder that was C: before isn't open to
it. When it ends, your own drives count again. A save state or a rewind
brings back what the machine could mount when it was saved. If Rust-DOS
was started again since, only the drives of the state count.

If your own `C:\AUTOEXEC.BAT` mounts folders outside C:, put them in your
configuration instead. The message that names the folder also gives the
line for `[drives]` and the file it goes in.

This goes for `MOUNT`, `IMGMOUNT`, `BOOT` and `MAKEIMG`. What you mounted
read-only stays so, however it is mounted again. With your whole C: as
the emulated C:, all of it can be mounted.

A disc that you put in with [Ctrl+F4](#changing-discs) or drop on the
window counts as mounted by you, also in a drive that a batch file
mounted. One that Ctrl+F4 found brings along the files in its folder. If
it needs one elsewhere (its track is a link, or it holds the changes to
another disk), mount it in the settings window, under **Drives**.

Where a game's changes are kept in its saves, so are those to a folder
or an image of it that its batch file mounts by its path on your
computer: in `mounts` there. Without such a place, a mount of a folder
whose changes you keep apart with `-overlay` is read-only, and says so.

The systems in your `os` folder are found by name. A game's changes to an
image go to a file beside it, and those to a system that is a folder to
the game's saves. After a program has run, `COMMIT` doesn't write
changes into these images, since your other games use them too, nor into
an image that you mounted with `-ro` or `-overlay`, or whose changes are
in the game's saves: start Rust-DOS again and type `COMMIT` first.

To use another folder while a program or batch file has the prompt, open
the settings window with **Ctrl+F12** and choose **Drives**, then **+
Mount a drive**. Or put `guest_mounts=anywhere` in `[emulator]` of your
own configuration: it lifts these rules and the one for links below.

A symbolic link or a junction in a mounted folder is followed only if it
leads to a folder that you mounted too, and not from a folder that
programs can write to one you mounted read-only. Programs don't see the
others, and the log names each. The first time that one is asked for by its
name, a message over the picture gives the line for `[drives]` that mounts
the folder it leads to.

`CONFIG -SET` in a batch file can't change settings that name files or
folders of your computer, send printed pages to its printer, or switch
the NE2000 network card on. It says so, and the batch file goes on. Set
`ne2000=true` yourself for a game that needs the card.

## Portable mode

In **Ctrl+F12 > Emulator > Portable mode**, choose **On** and restart.
The choice saves immediately in `portable.ini` beside the executable.
The UI sets `data_dir=portable-data` for a new setup. If a
`rust-dos.conf` already sits beside the executable, the UI keeps that
layout. **Off** renames the marker to `portable.ini.disabled` so turning
it back on restores custom paths. No files are migrated. Normal startup
still looks beside the executable for `rust-dos.conf`.

You can also put an empty `portable.ini` beside the executable before
first use, or pass `--portable` for one run. Rust-DOS reads or creates
`rust-dos.conf` in its data folder, by default beside the executable.
It skips the working directory and the per-user configuration. A
launcher can still pass `-c FILE` to select a machine configuration.
F2 saves changes to that file. The library stays in the data folder.

The Games page, `--game` and `--import` share `games`, `saves` and
`installed` across those launches. The latter holds Windows install
records and shortcut icons. States, logs, history, downloaded resources,
the default run lock, captures and temporary overlays also use the data
folder. Use a writable folder. A failed write never selects AppData as
a fallback. Explicit destinations and writable guest drives still go
where you point them. Keep those inside the collection too. Without a
drive C: setting, the guest can write to the current working directory.
The operating system and graphics drivers can keep their own caches.

To choose a different layout, these optional paths in `portable.ini`
are relative to the executable. Both default to `.`.

```ini
[portable]
data_dir=../data
collection_root=../..
```

`collection_root` gives installed programs and icons stable names based on
the path of their C: folder from that root. Keep the same layout when you
move it. Generated profiles and install records name drives, other discs,
overlays and manuals relative to the file containing them. On a different
volume a relative path is impossible. Rust-DOS warns and keeps the absolute
path. In portable mode relative `capture_dir`, `windows_dll_folder` and
`verite_rom` paths also start at the configuration file's folder.

When a separate launcher configuration is active during a Windows
install, its record and shortcut profile can refer back to that file
with `launcher=` in `[game]`. The profile reads the launcher's machine
settings before applying its own. It uses its own drives and commands
so starting the shortcut does not repeat the installation.

Move the whole tree together. Existing files are not moved automatically.
Check older absolute paths and host paths in scripts yourself. DOS paths
in commands such as `C:\GAME.EXE` stay as written.

## Settings window

Press **Ctrl+F12**, type `DOSCONFIG` at the DOS prompt, hold the right
mouse button still for 1.5 seconds (`mouse_menu_hold`), or hold a
gamepad's Select and Start together for a second (`pad_menu_hold`) to
open the settings window over the running program. The program pauses
while it is open, on every page. On the Mixer page, the last seconds of
each sound source play over again meanwhile, at the volumes you set, so
you hear them change. Space on the Mixer and Stats pages (a gamepad's
Start, or the RetroPad's Y in RetroArch) runs the program behind the
page, to hear it or measure it, and pauses it again; a line at the
bottom of the window says while it runs. With
`pause_in_settings=not_mixer_stats` those two pages run it from the
start, and with `false`, or in a LAN room, it never pauses. Ctrl+F12, Esc or the
pad's hold again closes it.

Tab and Shift+Tab go to the next page and the one before, as do
Ctrl+Right and Ctrl+Left, and Ctrl+Page Down and Ctrl+Page Up; a click
on a page's name goes to it. Up and Down select a setting, Left and
Right change it, Enter lists its values or types one, F1 shows the help
on it, and F2 saves the settings to the configuration file. With Num
Lock off, the keypad's keys work as the keys printed under its digits:
0 is Ins, the point Del, 8, 2, 4 and 6 the arrows, 7 Home, 1 End, 9
Page Up and 3 Page Down. With Num Lock on, they type digits, as a
Mac's keypad, which has no Num Lock, always does.

With the gamepad, the D-pad or the left stick moves through the window,
L and R change the page, and L2 and R2 scroll a page. The face buttons
go by where they are, whatever their labels: the right one chooses (A
on a Nintendo-style pad, B on an Xbox one), the bottom one goes back or
closes, the left one shows the help on what is selected, and the top
one saves (F2). The [on-screen keyboard](#on-screen-keyboard) types
into the window's text fields.

The settings few games need are at the end of a page, under
**More settings**: the sound cards' and the network card's ports, IRQs
and DMA channels, the AWE32's RAM, the 3D cards' identity, memory,
gamma and anisotropic filtering, the Vérité's details, the floppy
controller, the IDE hard disks, Timer 2's gate, the VFX1's port and 3D
BIOS, the built-in Windows' color depth and setup list, the IPX and
Ethernet details, and the serial ports' IRQs and chip. Enter, Right or
a click shows them under that row, and Enter or Left folds them again.
The row counts them and says how many differ from the defaults. Each
page keeps them shown or folded until Rust-DOS quits.

* **Drives:** mount a host directory, a zip or 7z archive, or a disk or
  CD image (Ins), change or swap the one a drive shows (Enter; this is
  how to change discs in the middle of a game), give it another letter
  (**Drive** in the same dialog; see [Another C:](#another-c)), or
  unmount it (Del). **Browse...** picks directories and images, VHDs
  among them, from the host. **Create a disk image...** makes a new,
  empty floppy or hard disk image, as
  [MAKEIMG](#new-disk-images) does, and mounts it on the drive picked (a
  floppy on A: or B:, where free); a hard disk's **Format** makes it a raw
  image or a dynamic (growing) or fixed VHD. B (or
  the mount dialog's **Boot**) [boots](#booting-a-disk-image) the disk
  image of the selected drive now, and the dialog's **Auto-boot** has it
  boot whenever Rust-DOS starts, once saved (F2). Its **Write to** is a
  folder for the changes of a directory, an archive or a disk image
  (`<image>.rdelta` there), which leave it as it is
  ([`-overlay`](#mounting-drives)); such a drive is marked *ovl*. Its
  **IDE slot** puts a hard disk or CD-ROM drive on the IDE channel a
  booted system finds it on ([`-ide`](#booting-a-disk-image)); the first free one
  otherwise. Past the letters, its **Drive** offers the BIOS disk numbers
  0 to 3 (`[drives]` `2=win98.vhd`): an image only the BIOS has, for
  booting, without a DOS drive. They are listed after the lettered drives
  with their BIOS unit (*00h*, *01h*, *80h*, *81h*), and **Create a disk
  image...** can mount a new image on one of its kind.
* **Display:** the scale, fullscreen, fixed aspect ratio, variable
  refresh rate (VRR), the scaling filter, the pixel art upscaler, the CRT
  shader and the monochrome monitor.
* **Emulator:** the CPU speed, rewind, the mouse, gamepad and joystick,
  the Almanac's settings, the video card, the processor, the memory size,
  the capture folder and whether recordings show the settings window and
  the performance overlay, expanded and upper memory and the disk speeds.
  *Edit the [autoexec] commands...* opens the configuration file's
  `[autoexec]` (a game's profile's while it plays) in an editor, comments
  included; F2 writes it into the file, for the next start, and Esc
  leaves the file as it was.
* **Hotkeys:** the [hotkeys](#hotkeys): the profile, and each action
  with its keys, *changed* beside those that differ from the profile's.
  Enter on an action waits for the keys to press for it, with any of
  Ctrl, Alt and Shift; Esc gives up. Ins adds keys beside the ones it
  has, Del leaves it without a key, and R gives it the profile's keys
  again; *Reset every key to the profile's* does that for all of them.
  Keys another action has are given over only after the window asks
  (Enter gives them, Esc waits for other keys). The settings window's
  key can't be one that moves or types in the window (the arrows,
  Enter, a letter without Ctrl or Alt), and no change may leave the
  window without a key while `mouse_menu_hold` is off. *Save as a custom
  profile...* keeps the keys under a name, and *Profile* lists the custom
  profiles after the built-in ones. The keys change at once, and F2
  saves them as `[hotkeys]` lines.
* **Sound:** everything in `[sound]`, and the disk noises. A card's port,
  IRQ and DMA channels share a row: Left and Right move between them, and
  Enter lists the values of the one marked.
* **Mixer:** the volume of each sound source and the master volume
  (`[mixer]`), with a meter of how loud each one plays, and the filters,
  reverb and chorus with their dry/wet mixes.
* **Network:** everything in [`[network]`](#network): the IPX driver, the
  NE2000 network card, and the LAN to join or host at startup.
* **Serial:** everything in [`[serial]`](#serial): what each serial port
  has plugged in and its IRQ, the chip, the serial mouse and the modem's
  TCP calls.
* **Games:** the [game profiles](#game-profiles): Enter launches one, Ins
  makes one from the settings as they are, Del deletes one.
* **States:** the [save state](REFERENCE.md#save-states) slots of the
  game playing, with when each was saved, in which program, and a picture
  of the screen: Enter loads one, Ins saves to one, Del empties one.
  Ctrl+F9 opens the window on this page.
* **Cheats:** finds a game's values in memory, such as its lives or money,
  and changes them. Search for the value the game shows (or for any value,
  when the game shows none, such as an energy bar), close the window and
  play on until it changes, then narrow the addresses down: by the new
  value, or by whether it changed, went up or went down. Once few are
  left, Enter sets one's value, and Ins freezes it: the machine puts the
  value back before every frame until the program ends. Values are 8, 16
  or 32 bits, typed in decimal or hex (`0x1F`, `$1F`, `1Fh`), and the
  search covers conventional memory, or all of it for games with DOS
  extenders.
* **Achievements:** [RetroAchievements](#retroachievements): on or off,
  hardcore mode, logging in, the game's archive, and the game's
  achievements and leaderboards.
* **Stats:** how the machine runs, in two big numbers: **FPS**, the
  frames a second the program draws (a retrace after which the picture
  changed, or for a game that flips pages, each flip), beside the
  display's refresh rate, and **CPU**, how much of one host core the
  emulator takes (yellow from 75%, red from 90%, where it is close to not
  keeping up). Each has a graph of the last 30 seconds, with their
  average, least and most. Below them: the emulated CPU's speed in cycles
  and in millions of instructions a second, the share of them the dynamic
  recompiler ran, the share of the time the CPU sat halted waiting for an
  interrupt, how long drawing the picture takes, and the recompiler's
  translated code. **Ctrl+Shift+F12** (here or while a program runs)
  shows the two numbers and small graphs of them at the bottom right of
  the picture while the window is closed, and hides them again.

Left and Right step a setting through its values, and move a slider (the
volumes, the effects' mixes, the CRT's curvature and glow, the memory size
and the joystick's deadzone) along its bar, as do their ◄ and ►. Enter (or
a click on a setting's value) lists the values to pick from, or types or
picks one: the list takes Up and Down, and a letter jumps to the next
value starting with it. Tab switches pages, and the mouse works too.
**F1** explains the setting under the cursor, or the page or dialog open,
in a short help for getting games going; Up and Down scroll it, and Esc
or F1 closes it. The
display settings, the CPU speed, the disk speeds and noises, the joystick
and the volumes take effect at once. The processor, the video card,
expanded and upper memory and the sound hardware change once no program is
running, so a game isn't left without the card it set up. The memory size
takes effect the next time rust-dos starts.

A setting that nobody chose has *default* beside its value and changes
when a later Rust-DOS has another default. The first entry of a setting's
list is its default, with the value it has now, such as *default (auto)*.
Any other entry stays as you picked it, the default's own value too.
**Del** gives the selected setting its default, and so does Down while you
type a value (on a gamepad, the button for Enter and then Down). Both are
at the bottom of the window to click.

**Games > C** shows the active files, which settings take precedence and
where **F2** (or Ctrl+S) will save. See
[Which settings win and where F2 saves](TUTORIALS.md#which-settings-win-and-where-f2-saves)
for examples. Choosing a file with `-c` selects one base. Starting a
profile merges its settings over its base until the game ends.

While a profile runs, the pages of settings show which values are the
game's own. A value its profile sets is light blue, with *this game*
beside it, and one you changed is amber, with *not saved*, until F2
writes it into the profile. The others come from the base. With such a
setting selected, the line at the bottom says what the base has, and
**R** gives the setting that value. F2 then comments out the setting's
line in the profile, so the game follows the base for it again. **R**
can't undo what another line of the profile does: `windows=builtin`
still sets `builtin_windows`, and `cpu=386` still takes at most 64 MB of the
base's `memsize`. The Hotkeys and Achievements pages don't mark their
rows.

While a profile runs, F2 saves settings you changed to that profile and
leaves its drive list alone. Otherwise F2 saves the settings of every
page and changed drives to the active configuration. Settings missing
from the file get a line with `default`, apart from those that take [an
empty value](#a-settings-value-its-default-or-nothing) for it. Comments,
`[autoexec]` and unchanged command-line options stay as they are. Drives
mounted by startup commands aren't copied into `[drives]`. Portable mode
can rewrite absolute host paths relative to the file.

### On-screen keyboard

Hold the first gamepad's Select and R together for a second
(`pad_keyboard_hold`) to open a PC keyboard over the bottom of the
picture, and again to close it. It types with a gamepad alone: a save's
name, a serial key, a word from the manual, a command at the DOS prompt,
or a key the game's mapping doesn't have. While the settings window is
open, it types into the window's text fields; while the machine is
paused, it types nothing. The libretro core has it too, on its first
port.

* The D-pad or the left stick moves over the keys. The right face
  button presses the selected key and holds it down while the button is
  held, so a game that reads a key held down, and the keyboard's own
  repeat, see it held.
* The bottom face button closes the keyboard, the top one is Backspace,
  the left one Space, and Start Enter.
* Shift, Ctrl, Alt and AltGr latch: pressed on the keyboard, they stay
  down for the next key and come up after it, so Ctrl+C is Ctrl, then C.
  L latches Shift. AltGr types a key's third character, such as a German
  layout's `\` and `@`.
* R, or the keyboard's Fn key, turns to its other page: F1 to F12, the
  cursor block (Ins, Del, Home, End, Page Up and Down), Print Screen,
  Scroll Lock, Num Lock and the keypad.
* L2 moves the keyboard between the bottom and the top of the picture,
  off the part of it that the program asks in.
* A click or a tap on a key presses it, and holds it while the button
  or the finger stays down.

It sends the PC's scan codes, so the machine's `keyboard_layout` makes
the characters, as it does for a real keyboard, and the keys show what
that layout types with them. The pad's buttons don't reach the game
while the keyboard is open, nor after Select and R open or close it
until every button is let go; until the hold opens it, the game sees
both buttons.

## Video and rendering

Three settings groups decide what a game's picture looks like and how fast
it comes. They are independent of each other:

1. The video card the game finds (`machine`, `voodoo`, `powervr`). This is
   emulated hardware, and it decides which screen modes and which 3D
   interfaces the game can use: VGA and VESA modes, Glide, Direct3D or
   OpenGL.
2. What draws that card's 3D on your computer (`voodoo_renderer`,
   `toadforce_renderer`): Rust-DOS's own rasterizer on your CPU, or your
   graphics card through OpenGL.
3. How the window shows the finished picture (`scale`, `aspect`, `filter`,
   `shader` and the others in [the window and the
   picture](#the-window-and-the-picture)).

A different renderer doesn't change what the game finds, and a different
card doesn't change how the window scales the picture. The first two are
the settings changed most. After a table of common cases come [choosing a
video card](#choosing-a-video-card), then [what the game sees and what your
computer does](#what-the-game-sees-and-what-your-computer-does), which
explains how the card and the renderer differ, then [choosing a
renderer](#choosing-a-renderer).

### Settings for common cases

| You want | Set in `[emulator]` |
|---|---|
| A DOS game | Nothing: `machine=svga` and `cycles=auto` are the defaults |
| A DOS game's 3dfx version | `voodoo=true` and `cpu=pentium`, and `voodoo_model=voodoo2` for a game made for the Voodoo2 |
| A Windows 95 or 98 game | `machine=svga_voodoo3` and `cpu=pentium_ii`, with the other settings in [Windows games](#a-profile-to-start-from) |
| A Windows game that needs hardware transform and lighting or 32-bit colour | `machine=svga_toadforce` |
| A sharper 3dfx picture | `voodoo_scale=3` or `4` and `voodoo_msaa=4`, with `voodoo_renderer=auto` (the default) or `opengl` |
| A 3dfx game that runs slowly on a laptop | `voodoo_scale=1`, or `voodoo_renderer=software`; compare them on the Stats page |
| Crisp, even pixels | `filter=sharp` (the default) and `aspect=4:3` |
| The look of a monitor of the time | `shader=crt`, `aperture` or `scanlines`, at `scale=3` or more |
| Smoothed pixel art | `upscaler=xbrz` or `2xsai`, with or without a `shader` |
| An even frame rate without tearing | `vrr=true` on a G-Sync or FreeSync display |

### Choosing a video card

`machine` is the display adapter. Leave it at `svga` for DOS games: nearly
all of them run on it.

| `machine` | What programs find | Use it for |
|---|---|---|
| `svga` (the default) | A VGA with VESA modes up to 1600x1200 and [any you add](#larger-vesa-modes), and 640x400 in truecolour as mode 213h (an OEM mode of S3 cards such as Diamond's Stealth64 Video) | DOS games |
| `vga` | An IBM VGA, without VESA modes | Programs that misbehave when they find VESA modes |
| `ega` | An IBM EGA with an Enhanced Color Display: 16 of 64 colours at 640x350, 60 Hz | Games that look better in their EGA version |
| `cga` | An IBM CGA: 4 colours at 320x200, 2 at 640x200, 60 Hz | Games of the 1980s, with the composite monitor's colours (`composite`) |
| `tandy`, `pcjr` | A Tandy 1000 or an IBM PCjr, with their video and sound chip ([Tandy 1000 and PCjr](#tandy-1000-and-pcjr)) | Games with Tandy or PCjr graphics, such as Sierra's |
| `hercules` | A Hercules Graphics Card on a monochrome monitor: the MDA's text and 720x348 graphics, 50 Hz | Programs for the Hercules |
| `svga_et4000` | A Tseng Labs ET4000AX with 1 MB and a Sierra HiColor DAC ([Tseng ET4000](#tseng-et4000)) | DOS games and Windows 3.x drivers made for it |
| `svga_s3` | An S3 Trio64 on the PCI bus, with its VESA modes, 2D accelerator and hardware cursor | Windows 95 or 98 [booted from a disk image](#booting-a-disk-image) with S3's driver |
| `svga_s3virge`, `svga_s3virgevx` | An S3 ViRGE or ViRGE/VX: the Trio64's registers with the ViRGE's 2D and 3D engines and streams processor ([Direct3D on an S3 ViRGE](#direct3d-on-an-s3-virge)) | Direct3D on a Windows 95 image with S3's driver |
| `svga_voodoo3`, `svga_banshee` | A 3dfx Voodoo3 3000 or Voodoo Banshee with 16 MB: 2D and 3D on one card, with Glide, Direct3D and OpenGL ([3dfx Voodoo3 and Banshee](#3dfx-voodoo3-and-banshee)) | Windows 95 and 98 games, on the built-in Windows or a Windows image. The first card to try for a Windows game |
| `svga_toadforce` | Rust-DOS's own card, of the GeForce's class: 32-bit colour, large textures, hardware transform and lighting, Direct3D 8 ([ToadForce](#toadforce)) | Windows games on the built-in Windows that ask for more than a Voodoo3 has |
| `svga_verite` | A Rendition Vérité V1000 with 4 MB ([Rendition Vérité](#rendition-vérité)) | DOS games' Vérité versions, and the games for Creative's 3D Blaster PCI |
| `svga_ati_3drage`, `svga_ati_3drage2` | An ATI 3D RAGE or 3D RAGE II with 4 MB ([ATI 3D RAGE](#ati-3d-rage)) | Windows images with ATI's drivers, and the games ATI bundled |

`machine` picks the one card that draws the screen. Two more settings add
a 3D card in a slot of its own beside it. These add-on cards draw 3D only
and need the display adapter, as the real boards did:

| Setting | What it adds | Use it for |
|---|---|---|
| `voodoo=true` | A 3dfx Voodoo Graphics, or with `voodoo_model=voodoo2` a Voodoo2 ([3dfx Voodoo Graphics](#3dfx-voodoo-graphics)) | DOS games' 3dfx versions (1996 to 1998), and Windows games that bring their own Glide for these cards |
| `powervr=pcx1` or `pcx2` | A PowerVR PCX1 or PCX2 ([PowerVR PCX1 and PCX2](#powervr-pcx1-and-pcx2)) | DOS games' PowerVR versions |

Which `machine` each add-on card works with:

| `machine` | `voodoo=true` | `powervr` |
|---|---|---|
| `svga`, `svga_s3`, `svga_s3virge`, `svga_s3virgevx`, `svga_verite`, `svga_ati_3drage`, `svga_ati_3drage2`, `svga_toadforce` | Yes | Yes |
| `svga_et4000` | Yes | No: the ET4000 has no linear frame buffer |
| `vga`, `ega`, `cga`, `tandy`, `pcjr`, `hercules` | Yes, though 3dfx games expect a VGA at least | No: these have no VESA modes |
| `svga_voodoo3`, `svga_banshee` | No: the card is a 3dfx card itself, and with both set the machine has the Voodoo3 or Banshee alone | Yes |

The two show their pictures in different ways, which is why they need
different things of `machine`:

* The Voodoo has a picture of its own. The display adapter shows DOS and
  the desktop, and the Voodoo takes over the window while a game draws on
  it, as the real card did through its pass-through cable. Any display
  adapter will do.
* The PowerVR has no picture of its own. It writes each finished frame into
  the display adapter's VESA linear frame buffer, so the adapter needs one.

`voodoo=true` and `powervr` can be set together: each card has its own
slot.

A game draws on a 3D card only once its own setup or command line picks the
card's version, such as its 3dfx version or the card's Direct3D device.
[docs/3dfx.md](docs/3dfx.md) says which 3dfx card a game needs, and
[docs/compatibility.md](docs/compatibility.md) has the settings of the games
tried.

`machine` and the 3D cards take effect at the DOS prompt, so a game isn't
left without the card it set up.

### Larger VESA modes

Some DOS games let you pick any VESA mode the card has, such as those of
the Build engine (Duke Nukem 3D takes `ScreenWidth` and `ScreenHeight` in
`DUKE3D.CFG`) and today's ports of old engines. With `machine=svga` they
find 1280x1024 and 1600x1200. `extra_vesa_modes` adds modes of your sizes
to the card, such as your screen's own:

```ini
[emulator]
extra_vesa_modes=1920x1080
```

| Setting | Values | What it does |
|---|---|---|
| `extra_vesa_modes` | `auto` (default), `none`, or up to 16 sizes with commas between them | The VESA modes beside those up to 1024x768 that DOS programs find. `auto` is 1280x1024 and 1600x1200 on `svga`, and nothing on the other cards. `none` is no extra mode. Sizes are added to those of `auto`; with `none` before them, as in `none,1920x1080`, they are the only ones. `1920x1080` adds the size with 8, 15, 16 and 32 bits a pixel, `1920x1080x16` with 16 alone. From 320x200 to 4096x4096 |
| `vesa_memory` | `auto` (default), 4, 8, 16, 32, 64 | The megabytes of video memory of the VESA modes. A number is what every mode has and what games are told. With `auto` games are told 4, or more where an added size needs it (room for three pictures of the largest, up to 64), and on `svga` a mode over 1024x768 has room for three pictures while it is set |

- If a DOS game stops at its start or draws a garbled picture, try
  `extra_vesa_modes=none`: the game may have room for only a short list of
  modes, or take the largest one it finds. In the game's profile it changes
  only that game, and the [almanac](#emulator) can have it for a game too.
- Programs find the modes by asking the VESA BIOS for its list, as VBE 2.0
  has them do. A program with a list of its own shows no more sizes than it
  knows. For programs that ask for a number, 1280x1024 has the standard's
  (107h and 119h to 11Bh) and 1600x1200 the four after it (11Ch to 11Fh).
  The other sizes have numbers from 140h on.
- With `auto`, 1280x1024 and 1600x1200 have 8, 15 and 16 bits a pixel, as
  far as one picture fits in 4 MB. Put them into `extra_vesa_modes` for 32
  bits. With `vesa_memory=auto` each has room for three pictures to flip
  between, although games are told of 4 MB in all. A program that uses no
  more than it is told of can stop when it draws the second or third: try
  `none` or a `vesa_memory` of 16 then.
- A program can have a limit of its own below the mode's size. The engine of
  Duke Nukem 3D ends at 1600 columns: at 1920x1080 it leaves stray pixels at
  the right and stands still. Give it 1600x900 on a wide screen.
- They work with `machine=svga`, `svga_toadforce`, `svga_voodoo3` and
  `svga_banshee`. The other SVGA cards are copies of chips with 1 or 4 MB
  and don't take more modes: a warning says so. A Voodoo3 can have more
  memory this way than the 16 MB of the real one.
- The modes that programs on the built-in Windows find don't change. With
  `machine=svga` the video memory that DirectDraw gives them does: it is the
  same memory, so more `vesa_memory`, or an added size that `auto` makes
  room for, gives them more too.
- A mode that doesn't fit in a `vesa_memory` you set isn't added, and a
  warning says how much it needs. With `svga_toadforce`, the memory is part
  of `toadforce_memory`, and can be no larger.
- Leave [`aspect`](#the-window-and-the-picture) at `none` for a wide size.
  Another shape, such as `4:3`, stretches these modes too.
- The emulated card takes time for each pixel written, as real ones did.
  On `machine=svga`, 1280x1024, 1600x1200 and the sizes you add are up to
  16 times as fast in this as its other modes (4 times for a program that
  writes one or two bytes at a time), or a picture of 1920x1080 in 32 bits
  would take half a second.
- 1920x1080 has almost seven times the pixels of 640x480, and a program
  that draws them on the processor needs about as much more of it. Raise
  `cycles`, or pick a smaller size, if a game is slow.

Both take effect at the DOS prompt. A save state brings the modes and the
memory of the machine that saved it. One from a Rust-DOS without these
settings has the modes up to 1024x768 alone, until the program in it ends.

### What the game sees and what your computer does

A game only ever talks to the emulated card. Take GLQuake on the [built-in
Windows](#windows-games) with `machine=svga_voodoo3`:

* GLQuake draws with OpenGL. It calls the OpenGL of the Windows it runs on,
  which turns its calls into triangles for the emulated Voodoo3, as 3dfx's
  OpenGL driver did on a real card. As far as GLQuake can tell, it draws
  with OpenGL on a 3dfx card.
* Rust-DOS then makes the Voodoo3's picture from those triangles. With
  `voodoo_renderer=auto`, the default, or `opengl`, it draws them with your
  graphics card, through your computer's OpenGL, at `voodoo_scale` times
  the card's resolution.
* With `voodoo_renderer=software`, and with `auto` on a computer whose
  window has no OpenGL 3, its own rasterizer draws every triangle on your
  CPU, pixel for pixel as the card would. Your graphics card then takes no
  part in the game's 3D: GLQuake's OpenGL picture is made entirely by the
  CPU, and it runs on a computer whose graphics driver has no OpenGL at
  all.

"OpenGL" thus names two unrelated things here. One is the interface a game
draws with, which the game and the emulated card decide: Glide, Direct3D or
OpenGL. The other is one of the two renderers Rust-DOS can use on your
computer. Either renderer draws any of the interfaces: a Glide game with
`voodoo_renderer=opengl` uses your graphics card, and GLQuake with
`voodoo_renderer=software` doesn't.

The 2D picture, which is DOS's text and graphics modes, VESA modes,
DirectDraw and the Windows desktop, is drawn by the CPU into the emulated
card's memory, as the real card's memory held it. Two cards drawn with
OpenGL are the exception, and draw some 2D on your graphics card: a
ToadForce its fills and copies into the surfaces its 3D draws into, and a
Voodoo3 or Banshee the built-in Windows' blits, fills and window updates
in its memory, and under any Windows its 2D engine's fills and copies
that touch the 3D's picture. The window then scales the picture up with
OpenGL 3, which costs your graphics card little; without OpenGL 3, SDL's
renderer scales it and the CRT shaders aren't there.

### Choosing a renderer

The renderer is what draws the emulated card's 3D on your computer: your
CPU, or your graphics card through OpenGL. The game can't tell which, as
[above](#what-the-game-sees-and-what-your-computer-does) explains. Beside
`machine`, it is the setting to change when a game runs slowly or you want
a sharper picture. Which setting chooses it depends on the card:

| Card | What can draw its 3D | Setting |
|---|---|---|
| Voodoo Graphics, Voodoo2 (`voodoo=true`) | CPU or graphics card | `voodoo_renderer` |
| Voodoo3, Banshee (`machine=svga_voodoo3`, `svga_banshee`) | CPU or graphics card, with the built-in Windows' blits, fills and window updates in its memory, and its 2D engine's fills and copies on the 3D's picture | `voodoo_renderer`, the same setting as the add-on cards' |
| ToadForce (`machine=svga_toadforce`) | CPU or graphics card, with its fills and copies | `toadforce_renderer` |
| S3 ViRGE, Vérité, ATI 3D RAGE, PowerVR | CPU only | None |
| `svga` and the other 2D adapters | No 3D; the CPU draws the 2D picture | None |

How the two renderers compare:

| | CPU (`software`) | Graphics card (`opengl`) |
|---|---|---|
| Default for | Runs whose window lacks the OpenGL the card needs (below) | Every card where the window has the OpenGL it needs (`voodoo_renderer=auto` and `toadforce_renderer=auto`, the defaults) |
| Resolution | The card's own, such as 640x480 | 3dfx: `voodoo_scale` times the card's resolution, 2x by default, up to 4x. ToadForce: the resolution the game sets, or `toadforce_scale` times it, up to 4x |
| What it adds | Nothing: the card's picture as it was | 3dfx: antialiasing (`voodoo_msaa`), sharper textures at an angle (`voodoo_anisotropy`) and smooth colour without the card's dither pattern (`voodoo_dither=false`) |
| Exactness | Pixel for pixel as the card drew | Within a step or two of a colour channel. What a game reads back from the card differs in small ways, unless `voodoo_readback=exact` |
| Needs | Nothing | From your graphics driver, for the 3dfx cards OpenGL 3 or OpenGL ES 3.0 (`gl_api`), and for the ToadForce desktop OpenGL 3.2 or OpenGL ES 3.0. Without it the CPU draws, and the log says why. So does a message on the screen, unless `auto` finds no OpenGL at all, which only the RetroArch core shows then, once |
| Load on your computer | CPU time: the 3dfx cards draw on up to four threads of their own, beside the thread that runs the game | Graphics card time, and waits for it each time something reads the picture back |

Start with the default, which draws with your graphics card where the
window has the OpenGL the card needs and on the CPU where it hasn't. In
Quake II on a Voodoo3 it held 59 to 60 frames a second with OpenGL, where
the CPU drew 17 to 56. Then compare the two on the game you play: the
settings window's **Stats** page, or the overlay **Ctrl+Shift+F12** shows,
has the frames a second (**FPS**) and how much of a host core the emulator
takes (**CPU**). Both renderers change at once, while the game runs.

Set `voodoo_renderer=software` for a 3dfx game when:

* it runs slower with OpenGL, as below: on a weak graphics chip, or in a
  game that reads the card's memory back often;
* you want the card's exact pixels, which OpenGL matches only within a step
  or two of a colour channel, and what the game reads back from the card
  differs in small ways from what the card gave (`voodoo_readback=exact`
  keeps that exact with OpenGL, at the cost of drawing in software too);
* the picture is wrong with OpenGL (report that game).

An earlier settings window wrote `voodoo_renderer=software` with
`toadforce_renderer=auto` in every file it saved, whether or not you chose
software. Rust-DOS reads that pair as `auto`, which now draws the 3dfx
cards with OpenGL. To keep them on the CPU, replace the pair with
`voodoo_renderer=software` on its own. That line draws a ToadForce on the
CPU too, as one setting draws both kinds of card.

The graphics card is often the faster choice, but not always, because the
OpenGL renderer does more work than the card it draws for:

* At the default `voodoo_scale=2` it draws four times the card's pixels, at
  4x sixteen times, and `voodoo_msaa` multiplies that by its samples.
* Each time the game or Rust-DOS reads the card's memory, Rust-DOS waits for
  the graphics card to finish and copies the pixels back. Games that read
  back their frame buffer, a Voodoo3's 2D engine working on the 3D's
  picture, screenshots and save states all do that. A game that reads a
  few pixels in each frame, as Test Drive 4 does to see whether the sun
  shows, mostly gets them without the wait: the CPU draws just those.
* A blended triangle in a game that dithers needs a barrier or a copy of the
  picture before it is drawn, unless an OpenGL ES driver gives the shader
  the pixel under it ([the 3dfx OpenGL
  renderer](#the-3dfx-opengl-renderer)).

A weak integrated graphics chip, such as an older laptop's, can take longer
for that than a modern CPU takes to draw the card's 640x480 itself. On such
a computer try `voodoo_scale=1` first, and if the game is still slower than
with `software`, keep `software`. On a dedicated graphics card, `opengl` at
2x to 4x costs little and gives a much sharper picture. A computer with a
slow CPU and a capable graphics card gains the most from `opengl`, since it
leaves the CPU to the emulated machine.

For many games neither renderer is what holds them back: the emulated CPU
is. Oni, a Voodoo2 game, ran at the same frame rate with the OpenGL
renderer's dithering on and off, as the emulated CPU held it back ([the
3dfx OpenGL renderer](#the-3dfx-opengl-renderer)). The **CPU** figure on the
Stats page doesn't tell this case apart. It is how busy the emulator's main
thread is, and that thread runs the machine and, with `opengl`, also draws
the 3dfx card's picture and waits for what is read back from it, so near
100% fits either limit. The page's **Render** time doesn't tell it either:
it counts the 2D picture only. Switch the renderer and watch **FPS**: when
it stays the same, the machine is the limit, and a different renderer won't
help.

> [!WARNING]
> The ToadForce's software renderer is much slower than its OpenGL
> renderer in almost every game: in Unreal's Direct3D intro it ran at
> 20.7 frames a second, against 53 with OpenGL on the same computer
> (with a dedicated graphics card). It draws on the thread that runs
> the emulated machine, which waits for it, and it transforms and
> lights every vertex on the processor. Use `toadforce_renderer=auto`
> or `opengl` for nearly everything. Keep `software` for a game whose
> picture is wrong with OpenGL, and report that game.
>
> This doesn't apply in the same way to the 3dfx cards (the add-on Voodoo, a
> Voodoo3 or a Banshee). Their software renderer draws on threads of its
> own, and depending on the game, your CPU and your graphics card it can be
> faster than their OpenGL renderer.

The ToadForce's games draw more than the 3dfx cards' do. If you have to use
`toadforce_renderer=software`, choose a lower resolution in the game.

A run with `--deterministic` draws with the same renderer as any other run.
Set `renderer=software` for pictures that are the same on every computer.
The libretro core draws every 3dfx card, a Banshee or Voodoo3 included, with
the frontend's OpenGL when `voodoo_renderer` is `auto` or `opengl` and the
frontend has OpenGL 3, and on the CPU otherwise ([its
README](libretro/README.md#the-3dfx-voodoo-with-opengl)).

### What each card can draw

Games of the time drew 3D through one of a few interfaces, and a game only
draws on a card that has the interface it was written for:

* Glide is 3dfx's own interface, for 3dfx cards alone. Glide 2 is that of
  the Voodoo Graphics and the Voodoo2, and most 3dfx games of 1996 to 1998
  use it; Glide 3 came with the Voodoo2 and the Voodoo3. A DOS game brings
  Glide with it, linked in or as `GLIDE2X.OVL`; a Windows game loads
  `GLIDE2X.DLL` or `GLIDE3X.DLL`.
* Direct3D is Windows' 3D interface, part of DirectX, and works on any card
  whose driver offers it. Its versions differ in what they ask of the card:
  Direct3D 5, 6 and 7 games run on a Voodoo-class card, Direct3D 7's
  transform and lighting device and Direct3D 8's hardware vertex processing
  need a card that transforms and lights vertices itself, which no 3dfx card
  does.
* OpenGL works through the display adapter's driver. 3dfx's add-on cards had
  only partial drivers for it: a "MiniGL" with just what Quake's engine
  uses, and for the Voodoo2 a full-screen OpenGL driver that Windows doesn't
  pick by itself ([OpenGL games under
  Windows](#opengl-games-under-windows)).
* Some cards have interfaces of their own, which only games made for them
  use: Rendition's RRedline (Speedy3D) and Creative's CGL on the Vérité,
  ATI3DCIF on the 3D RAGE, and PowerVR's SGL on the PowerVR.

What each card offers, by where the game runs. "Built-in Windows" is
Rust-DOS's own Windows, which needs no driver; "Windows image" is Windows 95
or 98 booted from a disk image, with the card's driver installed in it.

| Card | DOS games | Built-in Windows | Windows image |
|---|---|---|---|
| `svga` and the other 2D adapters | VGA and VESA modes | GDI and DirectDraw; Direct3D's software devices only | As the image's driver has it; no 3D |
| Voodoo Graphics (`voodoo=true`) | Glide 2 | Glide 2 and 3; Direct3D 5 to 7 in full screen | Glide from the game; Direct3D through Windows 98's own driver, as a second device beside the 2D card |
| Voodoo2 (`voodoo_model=voodoo2`) | Glide 2 and 3 | Glide 2 and 3; Direct3D 5 to 7 and OpenGL in full screen | Glide; Direct3D and full-screen OpenGL through 3dfx's driver 3.03.00 |
| Voodoo3, Banshee (`svga_voodoo3`, `svga_banshee`) | VGA and VESA modes | Glide 2 and 3; Direct3D 5 to 7 and Direct3D 8, OpenGL 1.1, all in a window too | Glide, Direct3D (with DirectX 7) and OpenGL through 3dfx's driver |
| ToadForce (`svga_toadforce`) | VGA and VESA modes | Direct3D up to 8 with hardware transform and lighting, OpenGL 1.1, in a window too; no Glide | No driver: a plain VGA |
| S3 ViRGE (`svga_s3virge`) | VGA and VESA modes | Direct3D's software devices only | Direct3D through S3's driver (DirectX 5 or later) |
| Vérité (`svga_verite`) | RRedline (Speedy3D) and CGL | Direct3D's software devices only | The 2D desktop through Rendition's driver; its Direct3D and OpenGL haven't been tried |
| ATI 3D RAGE (`svga_ati_3drage`, `svga_ati_3drage2`) | VGA and VESA modes | Direct3D's software devices only | Direct3D through Windows 98's or ATI's driver, and ATI3DCIF with ATI's |
| PowerVR (`powervr=pcx1`, `pcx2`) | SGL, for the games' PowerVR versions | Not used | Not used |

What sets the two Windows-era cards apart, for a game that runs on both:

| | Voodoo3 | ToadForce |
|---|---|---|
| Colour depth of 3D | 16 bits | 16 or 32 bits |
| Gamma of your own | `voodoo_gamma` only on the add-on cards | `toadforce_gamma` |
| Largest texture | 256x256, in 8-bit palettized and 16-bit formats | 2048x2048, in 16- and 32-bit, compressed (DXT1 to DXT5) and bump-map formats |
| Textures at once | 2 (the Banshee: 1) | 4, and cube maps |
| Depth buffer | 16 bits | 24 bits with stencil (Direct3D) |
| Transform and lighting | On the CPU, as 3dfx's driver did | On the card: Direct3D 7's T&L HAL and Direct3D 8's hardware vertex processing |
| Glide | Yes | No |
| Windows image | 3dfx's driver | No driver |
| Sharper than the game's resolution | Yes, with `voodoo_renderer=opengl` and `voodoo_scale` | Yes, with OpenGL and `toadforce_scale`, for full-screen games |

Neither card, nor any other `machine`, has pixel shaders. A game that needs
them doesn't draw its 3D in Rust-DOS. Vertex shaders run on the processor
for a game that asks for software or mixed vertex processing: 1.0 and 1.1
in Direct3D 8, and up to 3.0 in Direct3D 9, as Windows runs them.

### The window and the picture

These settings in `[emulator]` decide how the window shows the picture, and
they take effect at once. Two of them also change what the program finds:
with `monochrome` a VGA or an EGA reports a monochrome monitor from the next
DOS prompt on, and `fps_cap` holds the program's frames, and the program
with them. The settings window has them on its **Display** page.

* `scale` is the window scale factor. `-s/--scale` overrides it.
* `fullscreen=true` fills the screen instead of a window, keeping the
  picture's proportions. `--fullscreen` and `--windowed` override it, and
  a game profile's, for one run, without changing the files, for a
  launcher that has to start rust-dos fullscreen or in a window.
* `aspect` selects the picture's display ratio: `none` (native pixels),
  `4:3`, `5:4`, `16:10` or `16:9`. The picture expands to that shape
  without cropping; `4:3` is the usual choice for DOS games.
* `vrr=true` is for a display with a variable refresh rate (G-Sync,
  FreeSync). Each of the machine's frames is shown when its display
  draws it, so the window refreshes at the machine's own rate: 70 Hz for
  VGA's text and 320x200 modes, 60 Hz for 640x480. Without it, frames
  come at a steady 60 Hz, which judders at 70 Hz. VRR must also be on
  for the display, and for windows, in the graphics driver or the
  desktop (sway's `adaptive_sync on`, for example). Where the display
  is slower than the machine's rate, frames come at 60 Hz as without
  it. `--vrr` turns it on.
* `ui_scale` sets how many times bigger the settings window, the
  messages, the performance overlay, the sound visualizer, the list of
  the hotkeys, the gamepad wheel and the
  [on-screen keyboard](#on-screen-keyboard) are drawn over the picture:
  `auto` (the default) or `1` to `4`.
  `auto` draws them bigger when the screen shows the picture smaller
  than it is, after the desktop's scaling, so that their 8-pixel-wide
  letters take at least 6 points: twice for a 1024x768 picture on a
  640x480 handheld. A fixed size goes only as far as leaves them 320x200
  pixels of the picture. In the libretro core and the browser, `auto`
  keeps their size, since the frontend's scale is not known there, and
  so does a `--deterministic` run, whose pictures have them in.
* `filter` is how the picture is scaled up: `sharp` (the default), `hard`
  or `linear` (smooth). It applies without a CRT shader and without an
  upscaler. `sharp` gives every pixel of the picture the same size on the
  screen. At a whole-number scale that is nearest-neighbour sampling; at
  others, such as 640x480 in fullscreen on a 1920x1200 display (2.5 times)
  or a 320x200 picture shown at `aspect=4:3`, the edge between two pixels
  is blended over less than one screen pixel, so one-pixel lines and text
  strokes keep one width. `nearest`, its old name, is still read. `hard` is
  nearest-neighbour sampling at every scale: nothing is blended, and at a
  scale that isn't a whole number pixels come out in two widths. Below
  twice the size, as with 1024x768 on a 1280x1024 display, `sharp` often
  draws a one-pixel stroke as two half-tone screen pixels, and `hard` keeps
  it crisp at the cost of the uneven widths.
* `gl_api` is the OpenGL the window asks your graphics driver for. It
  takes effect at the next start, and the settings window doesn't have
  it: set it in the file. `auto` (the default) asks for desktop OpenGL 3
  (3.2 core, then 3.0 or later with the older functions) and, where the
  driver has neither, for OpenGL ES 3.0, which the GPU drivers of ARM
  handhelds are built for. `desktop` asks for desktop OpenGL only. `es`
  asks for OpenGL ES 3.0 first and then for desktop OpenGL: for a device
  whose desktop OpenGL is slow or broken. The window draws the same
  picture, shaders and 3D cards with either, but on OpenGL ES the
  [3D scene](#3d-scene-and-vr) isn't there. Without any OpenGL 3, SDL's
  renderer draws the window. The `[DISPLAY]` line at startup, and
  `/api/status`'s `display_gl`, say which API and version the window got.
* `upscaler` draws the picture at 2x before the window or a CRT look
  scales it on: `none` (the default), or `xbrz` or `2xsai`, which smooth
  pixel art. See [pixel art upscalers](#pixel-art-upscalers).
* `shader` gives the picture a CRT look: `none` (the default),
  `scanlines`, `aperture` or `crt`. See [CRT shaders](#crt-shaders).
* `monochrome` shows the picture on a monochrome monitor: `off` (the
  default, a colour monitor), `white`, `amber` or `green`. Each colour
  shows as bright as it is, in the phosphor's colour, and the CRT
  shaders leave out their colour mask. Screenshots and recordings are
  monochrome as well; the settings window stays in colour. With a VGA or
  an EGA (`machine`), programs see the monochrome monitor too, from the
  next DOS prompt on, and those that support one choose their monochrome
  graphics: a VGA reports an analog monochrome display (INT 10h AH=1Ah
  gives 07h), sums the colours its BIOS loads to grey and starts in the
  monochrome text mode 7; an EGA has IBM's Monochrome Display, and only
  modes 7 and 0Fh. On a CGA it is the look alone, and a Hercules card is
  always monochrome.
* `composite` shows a CGA's graphics (`machine=cga`) as a composite
  monitor or TV did: fine patterns of pixels come out as colours, the
  "artifact colours" that King's Quest, the Ultima games, Sierra's AGI
  games and many more have a composite option for, 16 of them at
  640x200. `auto` (the default) does so when a program turns on 640x200
  graphics with the colour burst, which only programs for composite
  monitors do; `on` always does in the graphics modes (at 320x200 the
  palette's colours blend into others); `off` shows the RGB monitor's
  colours. `composite_era` is the card: `old` (the default, IBM's first
  CGA, which the classic games were drawn for) or `new`. The decoder is
  reenigne's model of the CGA's composite output, as DOSBox Staging has
  it. It applies at once.
* `monitor_effects` plays a CRT monitor's own effects: `off` (the
  default), `picture`, `sound` or `on` (both). At power on, the picture
  warms up, slightly too big at first, and wobbles with colour fringes as
  the degaussing coil's field dies away, to its thump and hum and the
  crackle of the high voltage; when the card changes to another line or
  frame rate (640x480 at 60 Hz after the 70 Hz text mode, say) the
  monitor's relay clicks and the picture blanks and comes back with a
  jolt, as a multisync monitor did; and when rust-dos quits, the picture
  collapses to a line and a fading dot. **Ctrl+Shift+D** degausses. The
  sounds have their own volume, `monitor`, in [`[mixer]`](#mixer).
* `fps_cap` is the most frames a second a program may show, on any card:
  `auto` (the default: 60, and a frame that waits for the retrace at the
  display's rate), `off`, or 10 to 240. See [Frame rate
  cap](#frame-rate-cap). `--fps-cap` sets it for a run.
  `voodoo_fps_cap` is its old name, still read.

### 3dfx settings

These go in `[emulator]`. The first three and `voodoo_gamma` set up the
add-on card (`voodoo=true`) and do nothing on a Voodoo3 or Banshee, which
always has 16 MB. The others work on every 3dfx card. The OpenGL ones matter
only while OpenGL draws the card: with `voodoo_renderer=auto` (the default)
where the window has OpenGL 3, or with `opengl`.

| Setting | Values (default first) | What it does |
|---|---|---|
| `voodoo` | `false`, `true` | Adds a Voodoo Graphics or Voodoo2 beside the display adapter, for games that draw with Glide ([3dfx Voodoo Graphics](#3dfx-voodoo-graphics)). With `machine=svga_voodoo3` or `svga_banshee` there is no room for it, and the machine has the Voodoo3 or Banshee alone. An imported DOSBox configuration has it when the file turns it on: DOSBox Staging's `[voodoo] voodoo=true` on an SVGA machine, or DOSBox-X's or DOSBox ECE's card named by its renderer (`voodoo_card` or `[pci] voodoo`). DOSBox Staging has its card on when the file doesn't say, but such a file imports without one, so DOS games that don't use the card don't get it |
| `voodoo_model` | `voodoo1`, `voodoo2` | The add-on card: the Voodoo Graphics, or the Voodoo2 ([3dfx Voodoo2](#3dfx-voodoo2)) |
| `voodoo_memory` | `12`, `8`, `4` | The add-on card's memory in MB. `12` is 4 MB of frame buffer and two texture units with 4 MB each, as DOSBox-X's card has. `8` is a Voodoo2 board, 4 MB and two texture units with 2 MB each; it picks `voodoo2` when `voodoo_model` is unset. `4` is a retail Voodoo Graphics, 2 MB and one texture unit with 2 MB; a Voodoo2 takes it as `8`. DOSBox Staging's `voodoo_memsize` and DOSBox ECE's `voodoomem` (`standard` or `max`) import as `4` or `12`; a Staging card whose file gives no size imports as `4`, Staging's default |
| `voodoo_renderer` | `auto`, `opengl`, `software` | What draws the card's picture on your computer: your graphics card through OpenGL, or Rust-DOS's own rasterizer on the CPU ([choosing a renderer](#choosing-a-renderer)). OpenGL needs OpenGL 3 from the graphics driver; without it (a generic or old driver, the browser, SDL's dummy video driver) the software picture shows at the card's resolution, a `[DISPLAY]` line at startup says why, and a `[3DFX]` line says that the software renderer draws, as a message on the screen does with `opengl`. `auto` uses OpenGL where the window has it, and the CPU without it or after a crash in the driver's setup. `opengl` tries OpenGL again after such a crash. `software` always draws on the CPU |
| `voodoo_scale` | `2`, `1` to `4` | OpenGL: how many times the card's resolution it draws at |
| `voodoo_msaa` | `off`, `2`, `4`, `8` | OpenGL: samples a pixel of multisampled antialiasing, which smooths the triangles' edges |
| `voodoo_anisotropy` | `off`, `2`, `4`, `8`, `16` | OpenGL: anisotropic filtering, which sharpens textures seen at an angle |
| `voodoo_dither` | `true`, `false` | OpenGL: whether it dithers to 16 bits a pixel as the card does where the game dithers. `false` gives a smoother picture, without the card's pattern of dots |
| `voodoo_readback` | `gpu`, `exact` | OpenGL: what a game reads back from the card's memory. `gpu` gives OpenGL's picture; `exact` gives the card's own pixels, which the software rasterizer then draws as well |
| `voodoo_glide_file` | `ask`, `card`, `game` | What a DOS game gets whose own `GLIDE2X.OVL` is for the other 3dfx card ([Glide's DOS overlay](#3dfx-voodoo2)) |
| `voodoo_scale_shader` | `true`, `false` | OpenGL: whether the CRT looks keep one scanline per line of the card's resolution. `false` gives a line per pixel of the bigger picture, finer lines; it matters only above 1x and with a CRT look |
| `voodoo_texture_sampling` | `default`, `unfiltered` | `default` keeps the game's texture filtering; `unfiltered` takes the nearest texel. DOSBox Staging's `voodoo_bilinear_filtering=false` imports as `unfiltered`, and `true` as `default` |
| `voodoo_gamma` | `off`, `0.1` to `2` | The gamma Glide gives the card's picture ([3dfx gamma](#3dfx-gamma)) |

`voodoo`, `voodoo_model`, `voodoo_memory` and `voodoo_gamma` take effect at
the DOS prompt, the others at once. The settings window's Emulator page has
them as *3dfx Voodoo Graphics*, *3dfx card* (the chip and the memory
together), *3dfx drawn by* and the *3dfx* settings after it. The window
shows the ones the machine's 3dfx card uses: with the add-on card, all of
them; with a Voodoo3 or Banshee, *3dfx drawn by*, texture sampling and the
OpenGL settings, but not the add-on card's switch, memory or gamma. The
OpenGL settings show while *3dfx drawn by* is OpenGL.

With anisotropic filtering on, `voodoo_texture_sampling=unfiltered` also
blends between mip levels and lets the anisotropic filter reduce shimmer,
which may soften textures; magnification stays nearest-neighbour. With
anisotropy off, or with the software renderer, sampling stays strictly
nearest-neighbour. Mip levels, wrapping and clamping still follow the game.

The card's frames are held to `fps_cap` with every other card's ([frame rate
cap](#frame-rate-cap)). The ToadForce's settings are in [its
section](#toadforce).

### Frame rate cap

`fps_cap` (`auto` by default, `off`, or 10 to 240) is the most frames
a second a program may show, whichever card shows them, for an even
pace without lowering `cycles`, and so the host doesn't draw frames
nobody sees. Some games misbehave above 60 (Test Drive 4).
`voodoo_fps_cap` is its old name: a file with that line still sets it,
and rust-dos gives the line the new name as it does the [built-in
Windows' old names](#the-built-in-windows). `--fps-cap` sets it for one
run, the settings window has it on its Display page, and the libretro
core among its Video options.

- `auto` holds a frame that doesn't wait for the display's retrace to
  60 a second, and holds none that does: those show at the display's
  rate, as on the real machine. A program that waits for the retrace
  of a 72, 75 or 85 Hz mode shows a frame at each, and one that counts
  its frames for its timing keeps its speed. A program synced to a 100
  or 120 Hz mode shows 100 or 120 frames a second, and the host draws
  each of them. A Glide game sets such a mode when its settings ask for
  it, under DOS, the built-in Windows or a Windows booted from a disk
  image with the card's own driver (see [3dfx Voodoo
  Graphics](#3dfx-voodoo-graphics)).
- A number holds every frame to that rate, also one that waits for the
  retrace of a faster display: on a host too slow for a game's 100 or
  120 Hz mode, `fps_cap=60` holds it to 60.
- `off` holds none.

A cap below the rate a game draws at by itself slows a game whose
logic is tied to its frames: Glover's logo screens, drawn at 20 frames
a second, last longer under `fps_cap=10`.

Each frame has a turn, a frame time (1/60 s at 60) after the last
one's, in emulated time:

- A program faster than the cap waits for the turn, so its frames come
  at the cap's rate, a frame time apart.
- A program slower than the cap shows each frame as soon as it is
  done, and keeps its own rate. The cap holds none of its frames,
  uneven as they may be.
- A frame that comes after its turn shows at once. If it is no more
  than three frame times late (50 ms at 60), the turns keep their
  schedule: the frames after it show sooner than a frame time apart
  until they are back on it. The program gets the time back and shows
  the cap's rate, and a game whose logic steps once a frame keeps its
  speed.
- From a frame later than that (a load, a menu that steps its
  simulation for a tenth of a second between frames) the schedule
  starts again: the next frame shows as soon as it is done, and the
  ones after it wait a frame time each. A game that draws in bursts
  between such steps therefore counts fewer frames under a cap than
  the cap's number. Grom's menu at 150,000 cycles runs a step of its
  menu script, 110 to 200 ms, once 33 ms have passed since the last
  one ended, and draws frames in those 33 ms: twelve, 2.8 ms apart,
  without a cap, 71 a second, of which a 60 Hz display shows two or
  three a step. Under a cap of 60 four of them show, 25 a second, and
  the steps come as often as without it. No rule of the cap shows
  more of them a refresh apart: the cap's rate needs steps short
  enough to leave room for it, which `cycles=max` gives the menu (60 a
  second).
- `cycles=auto` counts the frames a program shows through the cap, as
  it counts those a display shows of a game that waits for its
  retrace. A program held to the cap's rate settles where that game
  does, coming down by steps that try less instead of at once. One
  that shows fewer, as Grom's menu does between its steps, gets the
  speed that shows the cap's rate. One that shows fewer because it
  draws fewer, such as a game that draws 30 frames a second on the
  clock or a movie, shows no more with more speed and settles where it
  does without the cap.
- A present that waits for the display's retrace (a flip, or a swap
  with a swap interval) is already held to the display's rate. In the
  built-in Windows, a DirectDraw flip on `svga_s3` and `svga_s3virge`
  always waits for it, also with DDFLIP_NOVSYNC, as on the real cards.
  Under `auto`, or with the cap at that rate or above it, the cap holds
  none of its frames. With a number below it, the frame waits for its turn
  and then for a retrace, and shows at the retrace nearest its turn, which
  may be up to half a retrace before it, and counts at its turn: a cap of
  30 on a 60 Hz display shows every other retrace, though the display's
  rate is never exactly 60.

The cap counts in the machine's emulated time only: its turns, the time
a frame comes and the time a held frame waits for. While a frame waits,
emulated time runs on as it does for any wait, and with nothing else to
run the machine idles to the turn. How fast the host runs the machine
changes only how long that takes on the wall clock. So a run with
`--deterministic` holds the same frames until the same emulated times
each time, and a fixed `cycles` that runs slower than real time holds
no frame that is late in emulated time.

While a frame waits, the program waits with it, and nothing else does:

- On a 3dfx card, the swap waits, and the program waits with it as at a
  HLT, while interrupts and their handlers go on, so its clock, music
  and sound keep time.
- Under the built-in Windows, the thread that presents blocks as it
  does for a retrace and calls again at its turn; the program's other
  threads, its timers and its sound go on.

What counts as a frame:

- the 3dfx card's swaps (Glide under DOS and under the built-in
  Windows, the Voodoo2's OpenGL and DirectDraw, and a Banshee's or
  Voodoo3's);
- DirectDraw's flips of the primary surface, and Direct3D 8's full
  screen `Present`, which flips, on every display adapter (a ToadForce,
  a Banshee or Voodoo3, the software SVGA);
- `SwapBuffers` of an OpenGL context in a window, and of a
  double-buffered one full screen, and Direct3D 8's `Present` in a
  window, which copy the back buffer to the screen (on a ToadForce,
  with the card's own copy).

It doesn't apply to DOS programs on a VGA, an EGA or a VESA screen:
they have no call that hands over a frame, and their frames come at the
display's retraces, which they wait for themselves. Nor does it apply
to blits to the primary surface, to GDI drawing, to locks and device
contexts of the primary surface, or to a single-buffered OpenGL
context's `glFlush`. A program may blit one frame in many parts (a
sprite and what it covered, each changed rectangle), and the time
between blits can't tell those parts from whole frames: holding each to
the cap's rate would hold a game that blits ten parts a frame to 6
frames a second.

With `vrr=true`, while a program shows its frames through the cap (one
in the last second) and the cap is below the display's rate, the window
refreshes at the cap's rate, as it does at the display's otherwise.

The debug server's `/api/stats` counts what the cap did since the
machine started, in `fps_cap`:

- `shown`: the frames that went through the cap. A present the cap
  leaves to the display's retrace isn't among them.
- `held`: those that waited for their turn.
- `late`: those that came after it.
- `reanchors`: those late enough for the schedule to start again.
- `dropped_ms`: the time held frames waited because the schedule had
  started again, which they wouldn't have waited on the turns before.

A game whose logic is tied to its frames ran slow for the cap by at
most `dropped_ms` out of the emulated time. Near zero, the cap cost it
no time. If it grows by seconds a minute in a game that plays slow,
raise the cap or turn it off. The settings window's Stats page shows
the same counters a second (with `dropped_ms` as the share of the time
lost) while a program shows its frames through the cap, and the
performance overlay (Ctrl+Shift+F12) the frames held and the time lost
under its graphs.

Benchmarks and timedemos report at most the cap: turn it off
(`fps_cap=off`, `--fps-cap off`) to measure how fast a game can draw.
A display faster than 60 Hz with `vrr` shows more frames with a higher
cap. `/api/status` has the cap in force as `video.fps_cap` (`"auto"`,
a rate, or null for off), for a script to check before it quotes a
frame rate, and the debug server's `POST /api/fps_cap` changes it for
the rest of a run. The almanac may set the cap for a game, as it sets
the machine's settings (`almanac_auto_lookup`), to `auto`, a rate or
`off`.

### Pixel art upscalers

`upscaler` in `[emulator]`, or the settings window's Display page, draws
the picture at twice its size before anything else scales it. They suit
games with drawn pixel art, such as Ultima VI, Dungeon Master II and Blood
and Magic:

* `none`: the game's own pixels (the default).
* `xbrz`: xBRZ smooths jagged diagonal edges and keeps the rest sharp.
* `2xsai`: 2xSaI follows diagonal lines too, and blends each pixel with its
  neighbours, for a softer picture.

![Civilization's title: the original, 2xSaI and xBRZ, without and with a CRT shader](docs/evidence/upscalers/civilization.jpg)

Civilization's title screen, the same part of the same frame: the game's
own pixels, then 2xSaI and xBRZ, without a shader and under
`shader=crt`. xBRZ keeps the letters' flat colours and sharp edges, and
2xSaI blends them with their neighbours.

An upscaler recovers the original pixels of doubled VGA modes before
scaling. The `scale` setting still controls the window's size
independently. Cursors and settings overlays stay sharp, and the same
native input is used in the browser and in shader captures.

It goes with any of the [CRT shaders](#crt-shaders), which then show the
smoothed picture as the monitor would. The scanlines stay those of the
game's video mode: 400 for a 320x200 game, 480 for a 640x480 one.

For magnified output, an upscaler reuses its 2x base picture until the
native pixels or monochrome tint change. Resizing and overlays reuse that
base. Without a CRT shader, smaller outputs resolve directly from the
native picture, and the direct shader is used if the extra render targets
are unavailable. A CRT shader then shows the picture without the upscaler.
It does the same with a 3dfx or ToadForce picture that OpenGL draws
bigger than the window shows it (`voodoo_scale`, `toadforce_scale`).

`shader=xbrz`, the old way to ask for it, still works and means
`upscaler=xbrz` without a CRT shader. When the settings window saves the
file, it writes the two settings in its place. A game's profile with a
`shader` line alone has that CRT shader with the configuration's upscaler,
whichever way the configuration asks for it; `upscaler=none` in the profile
turns the upscaler off for the game.

The upscalers need the same OpenGL as the CRT shaders, and screenshots
and recordings show them in the same way (below).

### CRT shaders

`shader` in `[emulator]`, or the settings window's Display page, shows the
picture as a monitor of the time would have:

* `scanlines`: a flat screen with the scanlines of a VGA monitor. Bright
  lines are wider than dark ones, and light glows a little around them.
* `aperture`: a flat aperture grille monitor, with red, green and blue
  phosphor stripes over the scanlines.
* `crt`: a curved tube with a shadow mask, rounded corners and darker
  edges. The mouse follows the curve. `crt_curvature` sets how far it
  bends, in percent: `0` is flat, `100` the most, `30` the default; and
  `crt_glow` how much light glows around its bright parts: `0` none,
  `100` the most, `20` the default. The Display page has both below the
  shader while the CRT look is chosen.

With `monochrome`, the aperture grille and the shadow mask are left out, as
a monochrome tube has a single phosphor; the scanlines, glow and curve stay.

A VGA shows its 200-line modes double-scanned, so each of the 400 lines is a
scanline. The looks need a few screen pixels per line: at scale 1 the
scanlines and phosphors fade out, and they look best at scale 3 or more, or
in fullscreen on a large screen. At exactly 2x or 3x with `aspect=none`
the scanlines are sharpest.

The shaders need OpenGL 3, or OpenGL ES 3.0 (`gl_api`; WebGL 2 in the
browser). Without it, as with `SDL_VIDEO_DRIVER=dummy`, rust-dos draws the
picture with SDL's renderer as before and says why at startup; the log
names what draws the picture. Screenshots and video recordings show the
shader with `record_shader=true` (see `capture_dir` in
[`[emulator]`](#emulator)); animations and debug-server screenshots always
show the plain picture.

## Video cards

Each emulated video card in detail: what programs find, which drivers a
Windows image needs, and what was tried on it. [Video and
rendering](#video-and-rendering) says which card to choose, and [what each
card can draw](#what-each-card-can-draw) compares them.

### 3dfx Voodoo Graphics

[docs/3dfx.md](docs/3dfx.md) says which 3dfx card a game needs, and the
settings and drivers for each. This section and the ones after it are the
reference.

`voodoo=true` in `[emulator]` puts a 3dfx Voodoo Graphics in the machine,
the 3D card DOS and Windows 95 games of 1996-1998 draw with through Glide:

```ini
[emulator]
voodoo=true
cpu=pentium
```

The card is on the PCI bus as device 0, where DOSBox-X has it, with its
16 MB of registers, frame buffer and texture memory at D0000000h (BAR0).
Glide finds it through the PCI BIOS or ports CF8h/CFCh, programs it, and
turns its output on: from then on the screen shows the card's picture
instead of the VGA's, as a monitor on its pass-through cable does, until
the game ends or turns the output off. The picture goes through the
card's gamma table, which games set brighter than DOSBox-X shows them.

* **DOS games** bring Glide with them (linked in, or `GLIDE2X.OVL` beside
  the game) and run under a DOS extender such as DOS/4GW, which maps the
  card's memory. Games made for the Voodoo Rush and later boards load Glide
  from `GLIDE2X.OVL`, and the one of 3dfx's Voodoo Graphics driver drives
  this card whatever board they were made for. It is 3dfx's and doesn't come
  with rust-dos: the settings window's Emulator page downloads it, after
  asking, from the driver (3.01.00) the Internet Archive keeps, into
  rust-dos's configuration directory, and Z: has it from then on while the
  card is a Voodoo Graphics, where they find it on the PATH (one beside the
  game comes first). A `GLIDE2X.OVL` of that driver that you copy into the
  configuration directory yourself does the same, for instance where a Linux
  distribution's package leaves the download out. The
  [Voodoo2](#3dfx-voodoo2) has an overlay of its own. A game that looks for
  it while it is missing says so on the screen. Such a game runs without
  rust-dos's DPMI host: the overlay is a DOS/4G DLL whose start-up only
  works with DOS/4GW as its own host, at level 0. Its accesses to the
  Pentium II's memory type range registers, which it marks for 3dfx's
  Windows driver to catch, do nothing.
* **Windows 95** [booted from a disk image](#booting-a-disk-image) finds
  the card as a "PCI Multimedia Video Device", which needs no driver:
  games bring `glide2x.dll`, or install 3dfx's Glide runtime (and with it
  `fxmemmap.vxd`).
* **Windows 98 SE** finds the card at its next start as a "3Dfx Voodoo"
  and installs its own driver for it from the Windows 98 CD, asking for the
  CD's `WIN98` folder (give it the drive letter the CD has in this
  machine), without a restart. The driver gives DirectDraw and Direct3D
  the Voodoo as a second device beside the 2D card, and Direct3D games
  that let you choose the 3D card draw on it. While a game draws on the
  card, `video.voodoo.output` in the debug server's `/api/status` is
  true.

[docs/compatibility.md](docs/compatibility.md) has the settings of the
games tried on the card: Tomb Raider's 3dfx and Rush patches under DOS,
SubCulture on Windows 95 and Expendable on Windows 98 SE.

The card swaps its buffers at the vertical retrace a game asks it to wait
for, and reports the swaps still waiting and its busy state as the real
one does, so games that pace themselves by it run at its refresh rate.
The rate comes from the video timing Glide programs: the frame in the
card's video registers at the pixel clock of its DAC's PLL, which Glide
sets for the rate a game asks for (at 640x480, 60, 75, 85 or 120 Hz).
Until a program sets that clock, the card runs its frame at 60 Hz. The
built-in Windows' Glide does the same, and on a Voodoo3 sets the mode at
the rate asked for. A rate the size doesn't have opens the size's own
mode, as 3dfx's libraries do: 70 Hz at 640x400, 72 Hz at 512x384 on a
Voodoo Graphics, and 60 Hz at the other sizes. The environment overrides
the game's rate as they read it: `SST_SCREENREFRESH` on a Voodoo
Graphics, `SSTV2_SCREENREFRESH` and `SSTV2_REFRESH_640x480` (by size) on
a Voodoo2, and `FX_GLIDE_REFRESH` for Glide 3 on a Voodoo3. The
triangles are drawn on up to four threads of their own: rust-dos keeps
running the game meanwhile, and the picture is the same however many
there are. Save states and rewind keep the card with everything in its
memory.

### 3dfx Voodoo2

`voodoo_model=voodoo2` makes the card a Voodoo2 (device 0002h), with
`voodoo_memory=8` or `12`:

```ini
[emulator]
voodoo=true
voodoo_model=voodoo2
voodoo_memory=12
```

Besides what the Voodoo Graphics does, it has the Voodoo2's command FIFO
(the packets its drivers send through memory instead of register writes),
its triangle setup engine (vertices in, triangles drawn), its 2D blitter
(screen to screen, CPU to screen, rectangle fills), the eight-bit
palettes with alpha (texture format 6), a base address for each mipmap
level, the wider video fields of its resolutions up to 1024x768, fog
dithering and the clamping of iterated colours, depth and W (fbzColorPath
bit 28). The board is SLI-less: one card, as Glide sees a single Voodoo2.

DOS games that bring the Voodoo2's `GLIDE2X.OVL` or Glide 3 run as on the
Voodoo Graphics. A game that loads `GLIDE2X.OVL` from the PATH, such as
Lands of Lore: Guardians of Destiny, needs the Voodoo2's: the Voodoo
Graphics driver's looks for a Voodoo Graphics and finds no card, as it
did on a real PC. With the Voodoo2 in, the settings window's Emulator
page downloads the overlay of 3dfx's last Voodoo2 driver (3.02.02,
"DOS Glide for Voodoo2" in its readme) from the Internet Archive, after
asking, and Z: has it while the card is a Voodoo2. It is kept as
`GLIDE2X-VOODOO2.OVL` in rust-dos's configuration directory, where you can
also copy the driver's `GLIDE2X.OVL` under that name yourself.

A `GLIDE2X.OVL` in the game's own folder comes before the one on Z:. When a
game opens one that is for the other card, which rust-dos knows for 3dfx's
last drivers, the game waits and a box offers the file for the card in
the machine instead, downloading it first if need be, or to go on with the
game's. The game's files don't change. For a game started from its profile
the choice is kept there as `voodoo_glide_file`: `card` or `game`, with
`ask` for the question. If the game goes on with its own file and ends with
an error, a hint says so until the next key. With `--hidden`,
`--deterministic` or recorded input there is only a line in the log, and
the libretro core shows a message.

**Windows 98 SE** needs 3dfx's Voodoo2 driver, which neither Windows 98 nor
rust-dos comes with: the Windows 98 CD has drivers for the Voodoo Graphics
and the Banshee only. Unpack 3dfx's reference driver 3.03.00 (`rkv2dx6.exe`,
which the [Internet Archive keeps](https://archive.org/details/rkv2dx6))
into a folder Windows can read, such as a [host
folder](#host-folders-in-a-booted-system). At its next start Windows finds
the new PCI device and opens the Add New Hardware wizard: choose to search
for the best driver, tick "Specify a location", give the folder that holds
`voodoo2.inf`, and restart Windows when it is done. Device Manager then
lists a "Voodoo2 3D Accelerator", and DirectDraw and Direct3D offer the card
as "3dfxV2 (Voodoo2 DirectX 6 Driver)", which Direct3D games that let you
choose the 3D card draw on.

#### OpenGL games under Windows

Windows' OpenGL never uses the Voodoo2 by itself, and a game that draws
with OpenGL gets Microsoft's software renderer instead: it runs, but at a
frame every few seconds, and the card draws nothing (the debug server's
`/api/status` shows `video.voodoo.triangles` at 0). A real Voodoo2 had
the same problem. `OPENGL32.DLL` asks the desktop's display driver which
OpenGL driver to load and looks the name up under
`HKLM\Software\Microsoft\Windows\CurrentVersion\OpenGLDrivers`. The
Voodoo2 is a 3D card beside the display adapter, not one itself: the
desktop runs on the S3 (or whichever card `machine` gives), whose driver
names no OpenGL driver. 3dfx's driver copies its OpenGL driver to
`C:\WINDOWS\SYSTEM\3DFXVGL.DLL` but can't make Windows pick it.

Glide games and Direct3D games don't go through `OPENGL32.DLL` and need
none of this. An OpenGL game reaches the card in one of three ways:

- Games that let you name the OpenGL driver, such as Quake III Arena
  (`r_glDriver 3dfxvgl`), load `3DFXVGL.DLL` themselves.
- For a game without such a setting (Oni, for one), copy `3DFXVGL.DLL`
  into the game's folder as `OPENGL32.DLL`. Windows loads a program's
  DLLs from its own folder before `WINDOWS\SYSTEM`, so only that game
  uses the card. This is what 3dfx's users did.
- Copying it over `C:\WINDOWS\SYSTEM\OPENGL32.DLL` sends every OpenGL
  program to the card, which only draws full screen: programs that draw
  OpenGL in a window no longer can.

The copy into the game's folder can be made by the game's configuration,
which leaves the disk image as it is: the built-in DOS copies the file
before the system boots, and the copy goes into the image's delta file,
here in an [`-overlay`](#mounting-drives) folder for the game:

```ini
[drives]
# Windows 98 with 3dfx's Voodoo2 driver and the game installed. The image
# stays as it is: what is written to it goes into the folder overlays/oni
# (made if it isn't there), as overlays/oni/win98.img.rdelta.
C=~/images/win98.img -overlay overlays/oni -boot
D=~/game-files/oni/disc.cue cdrom

[autoexec]
# Runs in the built-in DOS before the image boots.
copy c:\windows\system\3dfxvgl.dll c:\progra~1\oni\opengl32.dll
```

The built-in DOS sees the disk's short names (`dir c:\progra~1` lists the
folders under `Program Files`). The copy runs at every start and
overwrites the one the last start made, so the setup needs nothing else,
and the image under it can stay the base of other games' setups.

### 3dfx Voodoo3 and Banshee

`machine=svga_voodoo3` makes the display adapter a 3dfx Voodoo3 3000
with 16 MB, and `machine=svga_banshee` a Voodoo Banshee:

```ini
[emulator]
machine=svga_voodoo3
cpu=pentium_iii
```

The Voodoo Graphics and the Voodoo2 are add-on cards next to the display
adapter, so Windows' own OpenGL and its desktop never use them. The
Voodoo3 and the Banshee are the display adapter themselves: a VGA, a 2D
engine, the Voodoo2's 3D engine and a video processor around one memory.
3dfx's driver for them runs the desktop, Direct3D on the primary display
and an OpenGL ICD (`3dfxOGL.dll`) that Windows' `opengl32.dll` hands GL
programs to. The card has no room for `voodoo=true` next to it.

On the PCI bus it is device 1 (vendor 121Ah, device 0005h, subsystem
003Ah, the Voodoo3 3000 PCI; the Banshee is device 0003h): its registers
at D0000000h, its memory at D2000000h and its I/O registers at D000h,
where the BIOS leaves them. The card's VGA is rust-dos's, and so is the
BIOS: DOS programs get the Super VGA's VESA modes up to 1024x768 and
[those you add](#larger-vesa-modes), in their own memory, and the card's
extended modes start when its driver turns them on. The 2D engine does
what the driver asks of it: fills, copies with all 256 raster operations
and colour keys, stretched copies, images from the CPU (one bit to 32 bits
a pixel, YUV), lines, polylines and polygons, on linear or tiled surfaces.
The video processor shows the desktop in 8, 16, 24 or 32 bits through the
colour lookup table, with the overlay and the hardware cursor.

**Windows 98 SE** needs 3dfx's Voodoo3 driver (version 1.07.00 was tried,
the [reference driver
1.07.00](https://archive.org/details/3dfx-voodoo-3-reference-driver-1.07.00)
on the Internet Archive), which the Windows 98 CD doesn't have. Unpack its
`driver9x` folder where Windows can read it. At the next start Windows finds
a "Standard PCI Graphics Adapter (VGA)": choose to search for the best
driver, tick "Specify a location", give the folder that holds `Voodoo3.inf`,
and restart Windows when it is done. Windows then finds a "Plug and Play
Monitor": the card answers on its DDC lines with an EDID for a CRT that
takes up to 1600x1200 (DxDiag calls it "rust-dos CRT"), and the VESA BIOS
hands the same EDID to programs that ask through 4F15h. The card's
interrupt, the vertical retrace one, is IRQ 11. The desktop was tried at
640x480 and 1024x768 in High Color.

The 3D engine draws into the buffers the driver points it at, linear or
tiled, and a swap shows the buffer through the video processor. These
were tried on Windows 98 SE with the 1.07.00 driver:

* OpenGL through the ICD: the "3D Flying Objects" screen saver, and
  Oni (2001), which runs its menus and its first level. A game set up
  for a Voodoo2 may have 3dfx's MiniGL as `opengl32.dll` in its own
  folder; take that away, so the game gets Windows' `opengl32.dll` and
  the ICD.
* DxDiag's DirectDraw and Direct3D tests, windowed and full screen,
  with software and hardware rendering, from a 640x480 and a 1024x768
  desktop.
* Direct3D: Incoming (the GOG release, run without GOG's wrapper DLLs),
  its menus and the first level of its arcade game.

The 1.07.00 driver's Direct3D needs DirectX 7, as its readme says;
Windows 98 SE comes with 6.1. With 6.1 the driver takes the structure
DirectDraw gives it when a program starts Direct3D for the one DirectX 7
has, and faults: the program's window stays white and the card draws
nothing. Install DirectX 7.0 (`dx70eng.exe`) or later first. Some games
draw wrongly with 1.07.00 and need the earlier 4.11.01.1151, from 3dfx's
[Voodoo3 driver CD 1.2](https://archive.org/details/voodoo3v12), which
runs on 6.1 too; [docs/compatibility.md](docs/compatibility.md) names
them.

With `voodoo_renderer=auto` (the default) or `opengl`, the window's OpenGL
draws the card's 3D at `voodoo_scale` times its resolution where the window
has OpenGL 3, as for the Voodoo Graphics (see [the 3dfx OpenGL
renderer](#the-3dfx-opengl-renderer)), and puts the picture together as the
card's video processor does: the desktop, the overlay (the window or screen
a game shows its 3D through, scaled and in YUV too) and the cursor. A
desktop or overlay that is a 16-bit buffer the 3D draws into, laid out as
the 3D draws it, comes from the bigger picture; anything else (the Windows
desktop, 8, 24 and 32-bit modes, YUV video) comes from the card's memory at
its own resolution, with the drawing still queued for it done first. With
`voodoo_readback=gpu`, the default, OpenGL alone draws the 3D, and what
reads the card's memory reads back OpenGL's picture, as on the Voodoo2; with
`voodoo_readback=exact` the software rasterizer keeps the memory as well, so
programs read back what they would on the card. Screenshots and recordings
show the software picture, which reads everything back. The libretro core
draws the card with the frontend's OpenGL in the same way. On OpenGL ES 3,
in the core or in a window whose driver gave ES, rust-dos tries at the start
whether the driver gives back what was drawn. If it doesn't, the log says
so, and the CPU draws every 3dfx card's 3D too, beside OpenGL, and does the
2D operations.

The card is a port of 86Box's Banshee and Voodoo3 emulation
(`vid_voodoo_banshee.c` and its 2D engine, by Sarah Walker, and the I2C
code in `i2c_gpio.c` and `i2c_eeprom.c` for the DDC, under the GPL 2.0 or
later), checked against 3dfx's Voodoo3 specification.

### The 3dfx OpenGL renderer

With `voodoo_renderer=auto` (the default) or `opengl`, the window shows the
card's picture drawn again with OpenGL, at `voodoo_scale` times the card's
resolution: the same triangles through the same pixel pipeline (textures,
fog, blending, the depth buffer and the gamma table), with sharper edges and
textures, and with the card's dithering unless `voodoo_dither=false` (see
below). `voodoo_msaa` smooths the triangles' edges with multisampling (as
many samples as the graphics card has, at most); antialiasing forced in the
graphics driver's control panel doesn't reach the framebuffer objects it
draws into. What games write into the frame buffer themselves (menus,
movies) stays at the card's resolution. `voodoo_anisotropy` sharpens
textures viewed at an angle, where the OpenGL driver supports anisotropic
filtering. With `voodoo_readback=gpu`, the default, OpenGL's picture is the
card's: the software rasterizer draws none of the triangles, and where
something reads the card's memory (a game reading the frame buffer or
blitting from it, a Banshee's or Voodoo3's 2D engine or GDI, a save state, a
screenshot, the debugger) the rows it reads are read back from OpenGL, at
the card's resolution and in its 16 bits a pixel. A read waits for the GPU.
A game that reads its frame once, when it is drawn, stays with OpenGL.
MechWarrior 4 reads one byte. MechWarrior 3 blends its cockpit into every
row: OpenGL then gets the frame's triangles in batches while the game builds
it, so that less is left to wait for at the read. A game that reads, draws
and reads again before the card shows the frame, or that has more than a few
rows blitted into each frame, would wait too often, so the triangles into
that buffer are drawn in software instead, where a read waits only for the
worker threads. After a second, and then every few seconds, OpenGL draws
again, to see if the game still does that. So it goes for a game in a window
that copies its frames there, as the card shows no new frame. Reading the
depth buffer once is enough, and lasts for as long as the game reads it. On
a Banshee or Voodoo3 the rows the 2D engine reads or draws into, and those
the card shows from outside its 3D buffers, count as read. A triangle that
takes its texture from a buffer the 3D drew reads that buffer back first, so
that it draws with OpenGL's picture at the card's resolution. The pixels a
game reads differ in small ways from the card's: OpenGL draws a triangle's
edges by its own rules and keeps more depth precision, and where nothing
dithers (see below) a blended triangle blends with 8 bits a colour. What a
game writes itself, its frame buffer writes and the blitter's copies, reads
back as it wrote it. A save state keeps OpenGL's pixels too, so states of
the same scene saved on two GPUs differ slightly in the card's memory, and
in what the game did with pixels it read back. Such a state loads on any
machine. A game that needs the card's exact pixels, or states that match
byte for byte, can have `voodoo_readback=exact`. The pixel counters are
always exact: drawing left to OpenGL isn't counted, and once a game reads
the counters everything after is drawn in software and counted. OpenGL keeps
the alpha planes in the alpha of the colour buffer drawn into, so a game
that blends by the alpha it wrote into the same buffer (Lands of Lore 2)
stays on the GPU. Once a game blends by alpha written with another colour
buffer, by the CPU or by the blitter, or tests depth against the alpha
planes, everything after is drawn in software too.

With `voodoo_readback=exact` the software rasterizer keeps the card's
memory, which games read back and save states keep, but it only draws
what can still be seen there:
until something reads the memory, the drawing waits, and what a later
fastfill covers before anything read it is never drawn, so the host's CPU
only draws the frames something looks at. Frame buffer reads, save
states, screenshots and recordings see the memory as if everything had
been drawn; screenshots and recordings show the software picture, at the
card's resolution (or through the CRT shader at the window's size, with
`record_shader=true`). Drawing that is never drawn isn't counted by the
card's pixel counters, until a game reads them: from then on everything
is drawn and counted (`RUST_DOS_VOODOO_PRUNE=0` in the environment draws
everything from the start). The CRT shaders draw their scanlines over the
bigger picture. The libretro core draws it with the frontend's OpenGL (see
[its README](libretro/README.md#the-3dfx-voodoo-with-opengl)).

The textures' mipmap levels are the ones the card would take at
`voodoo_scale` times its resolution: a pixel's level comes from how fast
the triangle's S/W and T/W change and from its W, as the software
rasterizer works it out, so at 1x they are the card's and at 2x one
level sharper. A Banshee or Voodoo3 game whose screen shows none of the
3D buffers (Giants copies its 3D into a desktop of another format) sees
them only through the card's memory, at the card's resolution, and gets
the card's levels at any scale: a game whose smaller levels are other
pictures than its larger ones would otherwise change its look whenever
what OpenGL drew is read back. The shader reads and filters the card's
texels as the card does. With `voodoo_anisotropy` OpenGL filters them
itself, from the card's level.

The card stores 16 bits a pixel (5-6-5), and where a game turns
dithering on (fbzMode bit 8, which Glide sets by default) it adds a 4x4
or 2x2 ordered dither to each colour before it drops the low bits: a
fine pattern of dots that hides most of the banding between its shades.
The OpenGL buffers have 8 bits a component. With `voodoo_dither=true`,
the default, the shader dithers each triangle's colour with the card's
own matrix and rounding, and fastfills fill with the card's dithered
colour, so at `voodoo_scale=1` an unblended triangle or a fastfill comes
out pixel for pixel as the software rasterizer draws it. The matrix
follows the card's pixels, so at 2x and above each dot of the pattern
covers a block of 2x2 (or 3x3, 4x4) pixels of the bigger picture, as the
card's picture looks enlarged. `voodoo_dither=false` keeps all 8 bits a
colour: a cleaner, smoother picture, without the dot pattern or the
banding the 16 bits leave. Games that don't dither look the same either
way. It changes at once, in the settings window (*3dfx dithering*) too,
from the next frame the game draws. When the OpenGL picture starts again
from the card's memory (a new `voodoo_scale` or `voodoo_msaa`, a loaded
state), it starts from the card's 16 bits, so with `voodoo_dither=false`
the pattern shows until the game draws over it.

The card blends a triangle with the 5-6-5 pixels under it before it
dithers, and with fbzMode bit 19 it takes the dither back out of those
pixels first. OpenGL blends after the shader, so for a triangle that
blends and dithers the shader does the blend itself, the card's way,
with the pixels under the triangle. Where the driver has a texture
barrier (OpenGL 4.5, `GL_ARB_texture_barrier` or
`GL_NV_texture_barrier`) the shader reads them from the buffer it draws
into, behind a barrier. An OpenGL ES driver with
`GL_EXT_shader_framebuffer_fetch` or `GL_ARM_shader_framebuffer_fetch`
gives the shader the pixel under it, with no barrier and no copy.
Otherwise, and with `voodoo_msaa`, they are copied out of the buffer
before the triangle is drawn, and the shader reads them from the copy.
With `voodoo_msaa` the copy keeps every sample, and the triangle is
drawn once for each sample, which blends with what that sample holds,
so two blended triangles that share an edge each blend with their own
samples along it. That needs `GL_ARB_sample_shading` and multisample
textures with as many samples as `voodoo_msaa`; without them each
sample blends with its pixel's samples averaged, which leaves a dark
line along such edges, and stderr says `blending pixels, not samples`.
Drawing a blended triangle once a sample takes more of the GPU's time
the more samples there are. At `voodoo_scale=1` such a triangle comes
out as the software rasterizer draws it too. Triangles of one draw that
overlap go after a barrier or over a copy each, where the shader needs
one, so each blends with what the one before drew. The texture units'
dithered level of detail (textureMode bit 4) follows the setting as
well. Frame buffer writes and the Voodoo2's blitter show what the card's
memory holds, dithered or not, whatever the setting. The Voodoo2's and
Voodoo3's video output filter, which partly smooths the pattern on the
card's own output, isn't modelled: with the setting on, the pattern
shows as the card writes it.

The dithering costs a few more instructions a pixel in the shader, and
nothing on the host's CPU. On an Intel UHD Graphics 770 at the default
2x, Oni (a Voodoo2 game that dithers every triangle) ran the same either
way: 9.7 frames a second in a level and 38 in the menu, with the same
CPU time and the same time in the 3dfx renderer's zones of the profile,
as the emulated CPU, not the graphics card, holds it back there. Drawing
nothing but dithered triangles, 200 screen-sized rectangles a frame at
2x, the graphics card took 7% longer with dithering on (1083 against
1010 ms a frame, about 0.3 ns more for each of the 246 million pixels):
the most it costs, where filling pixels is all a frame does.

A dithered draw that blends costs more: the CPU sorts its triangles into
groups that don't overlap, and each group is a draw of its own after a
barrier or a copy. On an RTX 4080 with the barrier, Unreal's flyby
(which blends its lightmaps, coronas and particles with dithering on)
and 3DMark 2000 ran as fast as with OpenGL's blending; through the copy,
which a driver without a barrier takes, they lost about 3% of their
frame rate where the host held them back.

### 3dfx gamma

`voodoo_gamma` sets Glide's gamma through the environment variables
`SST_RGAMMA`, `SST_GGAMMA` and `SST_BGAMMA`, all three to the value. They
are put into the guest's environment while the card is on and the guest
hasn't set them; a variable the guest sets, changes or removes is the
guest's from then on, and only the variables rust-dos put in are taken out
again when the setting goes off or changes. Changes take effect at the DOS
prompt. A save state keeps which variables rust-dos put in, and loading one
puts in the variables the settings want.

### ToadForce

`machine=svga_toadforce` makes the display adapter a ToadForce, a card
Rust-DOS defines itself: no such hardware existed. To DOS programs it is the
`svga` adapter, with the VESA modes up to 1024x768 and [those you
add](#larger-vesa-modes). Windows programs that Rust-DOS runs without
Windows get its video memory (`toadforce_memory`, 64 MB by default) for the
desktop and for DirectDraw's surfaces, and DirectDraw modes up to 1600x1200
at 8, 16 and 32 bits a pixel; DirectDraw's colour fills and its copies
between surfaces in video memory are the card's own commands. Direct3D up to
version 8 draws on it, in 16- and 32-bit modes, with textures up to 2048
pixels a side in 16- and 32-bit, compressed (DXT1 to DXT5) and bump-map
formats, four textures at once, cube maps, and a 24-bit depth buffer with
stencil. The card transforms and lights vertices itself: Direct3D 7 lists
its T&L HAL device, and Direct3D 8 offers hardware vertex processing. Games
that need those, which a Voodoo3 lacks, run on this card
([docs/compatibility.md](docs/compatibility.md) names them). OpenGL 1.1
draws on it too, in a window or full screen, in the desktop's 16 or 32 bits
of color with a 16-bit depth buffer. Your graphics card draws its 3D through
OpenGL where the window has desktop OpenGL 3.2 or OpenGL ES 3.0, and the
processor draws it elsewhere.

What the card doesn't do, and what to choose instead:

* Games that need pixel shaders: the card has none, and neither has
  any other `machine`. Vertex shaders run on the processor, for a game
  that asks Direct3D 8 or 9 for software or mixed vertex processing.
* OpenGL games that need more than the built-in OpenGL 1.1 has: a
  stencil buffer, more than two textures at once, compressed textures
  or cube maps. Where the game also has a Direct3D renderer, pick that
  in its options.
* Glide games: `voodoo=true`, or `machine=svga_voodoo3` or
  `svga_banshee` ([3dfx Voodoo Graphics](#3dfx-voodoo-graphics)).
* Games on a Windows 95 or 98 disk image. No booted system has a driver
  for the card, and Windows uses it as a plain VGA there: give the
  image a card it has a driver for, such as `svga_voodoo3`
  ([docs/win9x-howto.md](docs/win9x-howto.md)).
* Sharper pictures than the game's own: the card draws at the
  resolution the game sets, without anti-aliasing. Set a higher
  resolution in the game.

```ini
[emulator]
machine=svga_toadforce
```

The machine has 128 MB of memory with this card unless `memsize` says
otherwise, which is what the games it is for recommend, and a Pentium
III unless `cpu` says otherwise (see `cpu` in
[`[emulator]`](#emulator)).

With a Pentium III or a later `cpu`, the processor's writes to the
card's linear frame buffer take less emulated time than on a Voodoo3
while a program of the built-in Windows runs: 5.625 ns for each 4 bytes
whatever the width of the writes, against 15 ns a dword and 30 ns a byte
or a word on a Voodoo3. A 1600x1200 frame in 32-bit colour takes 10.8 ms
to write, against 28.8 ms in dwords: about 2.7 times less. The card
takes them as AGP 4x Fast Writes, which came with the Pentium III's
chipsets, and which a real PC uses only where the display driver has the
processor's MTRRs map the frame buffer write-combining. Rust-DOS models
no MTRRs (#4116), so it takes the built-in Windows, whose driver is its
own, as the sign. A DOS program that a program of the built-in Windows
starts counts as one of its programs. With `cpu=pentium_ii` or an older
model, in a DOS program started from DOS, and in a Windows booted from a
disk image, the card's writes cost what they cost on a Voodoo3. So do
writes to a VESA mode's window at A0000h, and reads.

| Setting | Values | What it does |
|---|---|---|
| `toadforce_memory` | 32, 64 (default), 128 | The megabytes of video memory the card has |
| `toadforce_renderer` | `auto` (default), `opengl`, `software` | What draws the card's 3D: your graphics card through OpenGL, or Rust-DOS on the processor |
| `toadforce_scale` | 1 (default) to 4 | How many times the resolution of a full-screen game OpenGL draws at ([below](#drawing-toadforce-games-sharper)) |
| `toadforce_gamma` | `off` (default), 0.1 to 2 | A gamma the card's 16- and 32-bit pictures are shown with, after the game's own |
| `toadforce_identity` | `geforce4_mx` (default), `toadforce` | The card Windows programs are told they have (below) |

> [!WARNING]
> `toadforce_renderer=software` is much slower than OpenGL in almost
> every game. Keep `auto` or `opengl` unless a game's picture is wrong
> with OpenGL ([choosing a renderer](#choosing-a-renderer)).

Some games choose their renderer by the maker of the card, and give a
card they don't know a slow software renderer or none. So by default
the ToadForce tells Windows programs that it is an NVIDIA GeForce4 MX
440 on NVIDIA's last driver for Windows 98 (ForceWare 81.98), a card of
2002 with what the ToadForce has: transform and lighting in hardware,
no shaders, and 64 MB. Programs read it from DirectDraw, Direct3D,
OpenGL's vendor and renderer names, EnumDisplayDevices and the
registry. Everything else stays the ToadForce's: its features, its
OpenGL extensions, its memory, and the IDs a Windows booted from a disk
image sees. `toadforce_identity=toadforce` gives the card's own name
and IDs instead.

A change of `toadforce_memory` or `toadforce_identity` takes effect at
the DOS prompt, and one of `toadforce_renderer`, `toadforce_scale` or
`toadforce_gamma` at once. The card's registers and commands are specified
in [docs/toadforce-spec.md](docs/toadforce-spec.md).

#### Drawing ToadForce games sharper

`toadforce_scale=2` has your graphics card draw full-screen ToadForce
games at twice their resolution each way: a game in 1024x768 is drawn in
2048x1536. Edges are smoother in the window and distant textures have more
detail. It takes more time and memory on your graphics card. If that can't
hold a mode at the scale you ask for, the mode gets the next lower one, and
the log says which.

- It needs OpenGL (`toadforce_renderer=auto` or `opengl`).
- A game in a window, small render targets (a mirror or a shadow, say) and
  recordings stay at the game's resolution.
- Text, films and pointers the game draws itself look as they do at 1x.
- The picture is at 1x while the settings window is open, so a change
  there shows when you close it. So it is with the performance overlay and
  with a `monochrome` screen.
- With a CRT look, `voodoo_scale_shader` decides whether its lines follow
  the game's lines or the larger picture's, as for the 3dfx cards.

If Rust-DOS crashes while it sets up the OpenGL renderer, which happens
inside your graphics driver, the next start with `auto` on the same
driver and Rust-DOS version uses the software renderer and says so on
the screen and in the log. Updating the driver, or starting with
`toadforce_renderer=opengl`, tries OpenGL again. The mark it keeps for
that is the file `toadforce-opengl-setup` next to `rust-dos.log`.

The card's 16- and 32-bit modes go through its gamma ramp, which games
set for their brightness controls and fades through
`SetDeviceGammaRamp`, DirectDraw's gamma control and Direct3D 8's
`SetGammaRamp`. `toadforce_gamma` adds a gamma of your own after it, as
Glide's gamma does on a 3dfx card: a value v from 0 to 1 is shown as
v^(1 / gamma), so above 1 the dark colours come up. It changes the
screen, screenshots and recordings, not what the program reads or a
saved state.

With `auto` and `opengl`, OpenGL draws the triangles and the card's memory
gets the pixels when the program or the screen reads them. The pictures are
those of `software` to within a step or two of a color channel where
textures are filtered or a 16-bit screen is blended. `software` draws every
pixel on the processor, the same on every computer: use it when a picture
looks wrong with OpenGL, and report the game. Where OpenGL can't draw the
card, the processor does, and a message on the screen says so once and gives
the reason, as the log does. `auto` and `opengl` differ where the window has
no OpenGL at all (with `auto` only the log says so) and after a crash in the
driver (above). Drawing on the processor is too slow for some games at their
usual resolutions: choose a lower one in the game there.

### Direct3D on an S3 ViRGE

With `machine=svga_s3virge` (or `svga_s3virgevx`) the PCI card is an S3
ViRGE (PCI\VEN_5333&DEV_5631; the VX is DEV_883D), a 2D and 3D
accelerator with 4 MB. S3's Windows 95 driver draws the desktop with its 2D
engine and gives DirectDraw and Direct3D a hardware device, whose
triangles the ViRGE's 3D engine draws: Gouraud shaded or textured
(perspective corrected, filtered and mipmapped), Z buffered, fogged and
alpha blended, at 16 or 24 bits per pixel. Its streams processor shows
DirectDraw's overlays and S3D Toolkit games' page flips.

Windows 95 finds the card at its next start. The first release of
Windows 95 has no driver for it; S3's (version 4.03.00.2111, "S3 ViRGE,
VX, DX & GX v3.12.01", on the VOGONS driver library) installs with **Have
Disk** from a folder copied onto the disk image. DirectX's own runtime
(DirectX 5 or later) is needed for Direct3D; DxDiag's **Test Direct3D**
shows the ViRGE drawing. Direct3D needs the desktop at 16 or 24 bits per
pixel ("High Color" or "True Color", which the ViRGE's driver has in
place of 32 bits).

`/api/status` of the debug server shows what the card's engines did under
`video.s3.virge`.

### Rendition Vérité

`machine=svga_verite` makes the display adapter a Rendition Vérité V1000
with 4 MB, for the DOS games that came in Vérité versions, and for the
games Creative wrote for its 3D Blaster PCI, which is a Vérité:

```ini
[emulator]
machine=svga_verite
cpu=pentium
memsize=32
```

The Vérité is a VGA with a RISC processor that runs microcode the game
loads into its memory. The microcode takes drawing commands through the
FIFO at the card's ports, or by DMA from lists in the PC's memory, and
draws them with the card's pixel engine. Rust-DOS runs the RISC
instruction by instruction, with its pixel engine, as Rendition's V2200
Technical Specification describes the V1000's instruction set, so any
microcode a program brings runs: Rendition's Speedy3D, the Windows
drivers' 2D microcode, and the microcode of Creative's CGL modules.

| Setting | Values | What it does |
|---|---|---|
| `verite_risc` | `lle` (default), `hle` | `lle` runs the RISC; `hle` carries out Speedy3D's and the Windows 2D microcode's commands without it |
| `verite_mhz` | 1-1000 (25) | Million instructions a second the RISC runs: 25 as on the V1000 |
| `verite_rom` | a file | A dump of a Vérité board's 128 KB ROM for the RISC; without one, Rust-DOS's own microcode loader |
| `verite_irq` | 5, 7, 9, 10 (default), 11, 12, 15 | The card's interrupt line |

They take effect at the DOS prompt. `hle` is the older way: faster, but
only for Tomb Raider's and vQuake's kind of Speedy3D microcode and the
Windows desktop. With `lle` the RISC is as fast as the card's, so games
run at the frame rates they had on it.

Games built on Rendition's DOS library (RRedline, "Speedy3D") find the
card through the BIOS (INT 10h AX=158Dh describes the board), load
`spd3d.uc`, and start the processor through the BIOS. Rust-DOS's BIOS
has these functions; its VESA modes are the card's own, shown by its
CRTC, with the memory's byte order set for the PC to see it linear.

Tomb Raider's Vérité patch and vQuake run this way;
[docs/compatibility.md](docs/compatibility.md) has their files and
settings. vQuake needs the DPMI host it brings, CWSDPMI: its copy of
Rendition's library finds the physical addresses for DMA by walking the
processor's page tables, which the built-in host doesn't use.

#### 3D Blaster PCI games (CGL)

Games for Creative's 3D Blaster PCI draw through Creative's Graphics
Library (CGL): a module beside the game, `VRITB170.CGL`, `VRITC170.CGL`,
`VRITE170.CGL` or `VRITI170.CGL`, runs on the PC and drives the card. It
starts the card on a microcode loader it copies from the board's ROM,
and sends that loader its own microcode. A dump of a real board's ROM
(`verite_rom`) can provide the loader; without one, the ROM Rust-DOS
gives the card has a loader of its own, which takes the microcode as the
board's would. Copy all four modules into the game's folder: each game
loads the one it was built for.

These ran on the module's own microcode, from the 3D Blaster PCI's bonus
CD and patches:

* **Battle Arena Toshinden** Special Edition (`TSD` on the bonus CD;
  install with its `SETUP`, choose 3D Blaster under Misc Options): menus
  and fights.
* **Rebel Moon** (`REBMOON` on the bonus CD; `REB3D` or `REBMOON
  -3DBLASTER`): menus, mission briefings and the game.
* **Flight Unlimited** (installed from `INST\INITIAL.EXE` on the bonus
  CD): the lobby in 3D and the menus.
* **Hi-Octane** 1.2 with its CGL executable: menus and races. Its menus
  read the keyboard once a frame: hold the keys a little.

Other games for the card (Actua Soccer, Screamer 2 and Rally, Euro 96,
Battle Race) haven't been tried.

#### Windows 95 on the Vérité

Windows 95 ran on the Vérité with `verite_risc=hle` and Rendition's
V1000 reference driver (2.1 beta 2, `v1k_b2_1.zip`), installed with
**Have Disk** under Display Properties, Settings, Advanced Properties,
Change. The driver tests the card's processor and starts its 2D
microcode (`v10002d.uc`) through the card's debug registers, sets the
modes through the card's own CRTC, uses the Bt485 RAMDAC's palette and
hardware cursor, and draws through the microcode: fills, copies on and
between surfaces, one-bit images, text, brushes and clipping. The
desktop, windows, MS-DOS Prompts (windowed and full screen) and Paint
were tried at 800x600 in High Color and at 640x480 in 256 colours and in
True Color. With `verite_risc=lle` the 2D microcode itself runs; Windows
hasn't been tried that way yet, nor Direct3D and OpenGL, which load
Rendition's 3D microcode the same way.

The driver refuses True Color at 1024x768 at the refresh rate it picks
(85 Hz), as it would on the card: a Windows that ran in that mode on
another card shows a black screen after the driver is installed. Set
another mode before restarting, or in Safe Mode. Windows 95's own
Rendition driver, from the OSR2 CD, hasn't been tried.

### ATI 3D RAGE

`machine=svga_ati_3drage` makes the display adapter an ATI 3D RAGE
(mach64 GT) with 4 MB on the PCI bus; `svga_ati_3drage2` makes it a 3D
RAGE II (mach64 GT-B):

```ini
[emulator]
machine=svga_ati_3drage
cpu=pentium_ii
memsize=128
```

The card is a VGA with ATI's accelerator CRTC, hardware cursor, video
overlay, 2D draw engine and 3D engine. Its 16 MB aperture (BAR0) holds
the VESA linear frame buffer, and the registers in its top 2 KB; the
registers below 40h are also ports (256 of them at BAR1, or the
"sparse" ones from 2ECh with PCI configuration register 40h). Its BIOS
has ATI's signature and tables in the ROM and ATI's extended services
(INT 10h AH=A0h, and the far entry at C000:0064h that ATI's Windows
driver calls), whose mode tables list 640x480 to 1280x1024 and the low
resolutions 320x200, 320x240, 400x300 and 512x384. VESA modes are set
through the accelerator CRTC, as ATI's BIOS sets them.

The 2D engine draws fills, copies, one-bit images from the host or the
memory, patterns, lines, polygons and 24-bit pixels as ATI's drivers
use them. The 3D engine draws the trapezoids ATI's Direct3D HAL and
ATI3DCIF send: Gouraud shading, textures in all of the chip's formats
with mipmaps, bilinear filtering and perspective, the Z buffer, alpha
blending, fog and the texel colour key; the scaler stretches images
into rectangles. Everything is drawn at once, so the engine never
keeps the program waiting.

Windows 98 SE finds the card and installs its own driver for it (ATI
Rage/Rage II PCI, `ati_m64`, from the Windows CD): the desktop at up to
1024x768 in High Color, MS-DOS Prompts in a window and full screen, and
DxDiag's DirectDraw and Direct3D 7 tests pass on both chips. ATI's own
driver 4.35 (the mach64 driver CD's `WIN95` folder, with ATI3DCIF) runs
too, but its `MACXW4.INF` leaves the 3D RAGE (device 4754h) out of its
models list: add the line

```ini
%PCI\VEN_1002&DEV_4754_ENU.DeviceDesc%=MACXW4_PCI_English, PCI\VEN_1002&DEV_4754
```

under `[Mfg]` in a copy of the folder, and install it with **Have Disk**.
**Wipeout for 3D Rage** (the game ATI bundled with the card) runs with
it through ATI3DCIF. Windows sees the 3D RAGE II as new hardware after
a switch from the 3D RAGE, as it would after changing the card.

`RUST_DOS_MACH64_TRACE=<dir>` writes every register access and BIOS
call to `<dir>/trace.txt`.

### PowerVR PCX1 and PCX2

`powervr=pcx2` in `[emulator]` puts a PowerVR PCX2 in the machine, NEC's
3D chip on the Matrox m3D and VideoLogic Apocalypse 3Dx boards, for the
DOS games that came in PowerVR versions. `powervr=pcx1` puts in the chip
before it instead, the PCX1 of the VideoLogic Apocalypse 3D and NEC's
PC3D Engine:

```ini
[emulator]
powervr=pcx2
cpu=pentium
memsize=32
```

Unlike a 3dfx card, the PCX2 has no picture of its own. Games give it the
scene as planes and lists of the objects in each 32x32 tile, in the PC's
own memory, and their textures in its 4 MB; it works out which surface
each pixel shows (with hidden surfaces removed before anything is
textured, and translucent surfaces sorted by the card), textures and
shades the tile, and writes the finished pixels over the PCI bus into the
VGA card's VESA linear frame buffer. So the picture comes through the
display adapter: any `machine` with a linear frame buffer will do (every
`svga` value but `svga_et4000`; see [Choosing a video
card](#choosing-a-video-card)), screenshots and recordings show it, and
nothing else in the window changes.

The card is on the PCI bus as device 2 (vendor 1033h, device 0046h for
the PCX2, 002Ah for the PCX1), its registers at D4000000h (BAR0) and its
texture memory at D4400000h (BAR1), INTA# on IRQ 11, which it shares with
a Banshee or Voodoo3 as PCI cards do: the line stays up while either card
holds it. A render takes the time the chip's ISP and TSP would take (at
66 MHz on the PCX2, 60 on the PCX1), then sets its
end-of-render status (and interrupts, for games that unmask it); the
tiles are drawn on as many threads as the host has, and the picture is
the same however many there are. Save states and rewind keep the card
with its texture memory.

Tomb Raider's PowerVR patch, with a version for each chip, runs on both
under its DOS/4GW; [docs/compatibility.md](docs/compatibility.md) has
its settings, its keys and what to know about its saved games.

The PCX1 does without some of what the PCX2 added. It has no bilinear
filtering: where a texture's two mip map levels meet, it blends a texel
of each instead, so textures look blockier than on a PCX2 with its
filter on (`powervr_filter=bilinear` smooths them anyway). Games also
hand it their scenes in fixed point rather than in floating point; the
picture is the same.

How the card draws follows Imagination's own driver sources and simulator
of the chip, which they released under the MIT licence
(github.com/powervr-graphics/PowerVR-Series1), and, where the simulator
and a real PCX2 differ, the measurements z2k-retro made on a Matrox m3D
for their PCX2 in 86Box: where a texture's mip map levels lie, and how
each BILINEAR setting filters.

### ReelMagic

`reelmagic=true` in `[emulator]` puts Sigma Designs' ReelMagic in the
machine, the MPEG-1 card of 1993. It plays films with their sound over the
VGA's picture. DOS games that came in a ReelMagic version show their films
with it, such as Return to Zork, The Horde, Lord of the Rings, Dragon's
Lair, Crime Patrol, Drug Wars, Flash Traffic and Entity.

```ini
[emulator]
reelmagic=true
```

The card is off by default, and the usual versions of these games don't
use it.

* No driver from the game's disc is needed. The games ask for the driver
  FMPDRV.EXE, and rust-dos has its own on Z:, which is on the PATH. It also
  runs when a game starts an FMPDRV.EXE of its own. A game whose batch file
  doesn't load the driver needs `FMPDRV` typed before it.
* The card works with any `machine`. The film shows where the game lets it,
  by the palette index or the colour of the pixels it drew, and screenshots
  and recordings have it. It doesn't show over a 3D card's picture.
* The films' sound has the volume `reelmagic` in [`[mixer]`](#mixer).
* Save states keep a film where it is.
* Only the driver's calls are there. A program that drives the card's ports
  itself, such as Windows 3.1's driver for it, finds no card.

### Tseng ET4000

With `machine=svga_et4000` programs find a Tseng ET4000AX on the ISA bus, as
DOS games and Windows 3.x drivers made for it detect it: its KEY
(3BFh/3D8h), Segment Select (3CDh) with separate read and write banks, the
extended CRTC registers (CR33 display start, CR35 and CR3F overflows, clock
select) and the attribute controller's register 16h. Its 1 MB is the VGA's
planes, so the VGA's write modes and latches work in every mode. Tseng's
BIOS modes are there through INT 10h AH=00h: text at 132x44, 132x25 and
132x28 (22h-24h), 80x60 (26h) and 100x40 (2Ah); 800x600 and 1024x768 in 16
colours (29h, 37h); 640x350, 640x480, 640x400, 800x600 and 1024x768 in 256
colours (2Dh, 2Eh, 2Fh, 30h, 38h). The Sierra SC11487 DAC adds 32K and 64K
colours at 320x200, 640x350 to 640x480 and 800x600, through its command
register (four reads of 3C6h) or Tseng's INT 10h AX=10F0h-10F2h. The BIOS
has VBE 1.2 as Tseng's later ones do: modes 100h-105h and 15 and 16-bit
10Dh, 10Eh, 110h, 111h, 113h and 114h, through a 64 KB window at A0000h,
with no linear frame buffer, 24-bit colour or VBE 2.0 functions.

### Tandy 1000 and PCjr

With `machine=tandy` or `pcjr` programs find the machine they were made for
(the model byte, and the Tandy's BIOS name) and its video: the CGA's modes
and 16 colours at 160x200 and 320x200 (modes 08h and 09h), and 4 at 640x200
(0Ah), from pages of system memory the page register picks (INT 10h AH=05h
AL=80h-83h), with the palette registers (AH=10h), and the three-voice
SN76489 sound chip (see `tandy` in [`[sound]`](#sound)). Their video memory
is part of the 640 KB: DOS's memory ends at 624 KB on a Tandy, and starts
above 144 KB on a PCjr, as DOSBox has it for Sierra's games. Not there: the
Tandy 1000 SL/TL's DAC and 640x200 in 16 colours, and the PCjr's cartridges.

## Settings reference

Every setting, by the section of the configuration file it goes in. A
setting the file doesn't have keeps its default, and mistakes are printed as
warnings.

### `[emulator]`

The machine, the picture and the emulator itself. The settings are grouped
here by what they change; in the file they all go in `[emulator]`, in any
order.

#### Processor and speed

* `cycles` is the CPU speed in instructions per millisecond. `--cycles`
  overrides it.
  * `auto` (the default) finds the speed the running program needs, as
    described below.
  * `auto 10000` does the same with 10000 in place of 3000, the speed of a
    real-mode program with no frames to go by, which is also the least
    `auto` goes down to.
  * `auto 10000-60000` is for a game whose speeds you know: the least at
    which it is worth playing, and the one at which it runs as it should.
    It runs at the higher one, or at the most your computer holds under
    it (see "A range" below).
  * `max` runs everything as fast as the host keeps up with in real time.
    It starts at 20000, or at the machine's speed if that is higher, and
    goes up or down from there. With `core=auto`, real-mode programs get
    no more than 200000: from about 330000, programs that time a delay
    loop, as those written in Turbo Pascal do, end with "Runtime error
    200". `core=dynamic` has no such limit, and neither have programs that
    address memory above 1 MB straight from real mode, as Ultima VII does.

    If you want `max` because `auto` was too slow for a game, a range is
    usually better: with `auto 10000-60000` the game runs at 10000 or more
    at once, and at no more than 60000 but while it loads. A game with a
    profile starts the next time from the speed your computer held, and
    Rust-DOS warns you if the game runs badly on your computer. With a high
    second number, such as `auto 50000-1000000`, a range works much like
    `max` with a least speed. Real-mode programs get no more than 200000
    of it, or the first number if that is higher.
  * A number such as `3000` is a fixed speed. If your computer can't
    keep it up, the program runs slower than real time. The desktop
    version still shows most of the frames it makes, but not with `vrr`.

  Loading a [save state](REFERENCE.md#save-states) keeps the speed the
  machine runs at (this setting, `--cycles`, or the last one the window, the
  speed keys or `/api/speed` set): a fixed speed and `max` go on at the rate
  they had, and `auto` starts its search from the rate the state was saved
  at. Only `--deterministic` runs at the state's speed.

  How `auto` works: it finds the speed the running program needs from the
  frames it draws (its page flips, or the bursts of writes that copy a
  finished picture to video memory): it goes up while the frame rate follows
  it, stops where the frame rate stops following (a game that caps its own
  frame rate) or reaches the display's refresh rate (frames nobody sees, and
  some games, such as Descent, play badly at such rates), and goes down
  while the program waits for a key or calls DOS's idle interrupt. It
  doesn't go up for a program that sits halted for half the time or more,
  and longer than waiting for a retrace or two a frame takes: it waits for
  something else, as a Windows game that draws only when something changes
  does. It then tries lower speeds, down to where they cost more than 3% of
  the frame rate, or make a program that polls for the vertical retrace miss
  one. A speed at which more than one frame in 300 would be shown a retrace
  late (flipped after the retrace it was due at, as when a game's drawing
  runs long) goes up to where fewer would be, if the host has room for it:
  the intervals between the program's flips stray from their average less,
  the more speed it has, and the last 1200 it showed, at whatever speed,
  tell how many would run late at each. Frames shown while the program polls
  the retrace and frames shown while it doesn't are counted apart, and a
  step taken for one kind is judged on that kind alone: a game that doesn't
  poll while it plays isn't judged on its death screens, which do. Where no
  speed up to 3.5 times as much would do, it stays, and so it does past 3.5
  times the speed of the program's first such step, or for a program that
  draws as fast as it can, whose intervals shrink with more speed and drift
  with what it draws. A frame flipped within a tenth of a whole number of
  retraces, or after the program read the status register, counts as shown
  for that number. It keeps that speed if far fewer frames come late there,
  also when the program polls for the retrace, or flips no pages for a
  while, before the step is judged, and it is then the least for the
  program.

  A speed the host falls behind at is left for a lower one, and the limit
  that sets rises again while the host keeps up. A real-mode program's
  frames get no more than its `cpu` ran: 52800 on a 486 (a 486DX2-66) and
  16000 on a 386. At more, a game that counts the timer ticks each pass of
  its main loop takes can count none, and Ultimate Domain then divides by
  zero. The Pentium and later models ran far more and have no such limit.
  The recompiler never gives a real-mode program more than 200000 at `auto`,
  with `core=dynamic` too (see `max` above for the reason). A fixed speed or
  `max` runs at what it says, past that too, and the log says once when it
  does in real mode.

  A real-mode program with no frames to go by (most games of the 1980s,
  which update the screen piecemeal) runs at 3000, about a 286, as in
  DOSBox's `cycles=auto`. While it reads or writes its drives (loading) it
  runs at max, with the recompiler up to 200000 as at `max`. It stays at
  3000 where it would sit halted for 30% of the time or more at the
  real-mode speed, as a game playing speech from its CD does. A
  protected-mode one runs at max while it reads and writes (loading,
  computing), and otherwise goes down to 20000, a 486's speed, or a quarter
  of a faster `cpu` model's clock (50000 on a Pentium, 112500 on a Pentium
  II), no more than the host has. Either goes back to its speed 100 ms after
  the work stops. Resetting the Sound Blaster, as a sound driver does before
  it times the card with delay loops, ends the loading speed at once.

  A protected-mode program whose `cpu` model asks for more than the host has
  gets the most the host was seen to have. Rust-DOS lowers that speed when
  the host falls behind at it, or while the program waits. In a scene that
  suddenly gets much heavier it usually does so once the game has lost one
  or two tenths of a second. The RetroArch core can't tell when the host
  falls behind, and lowers the speed whenever it measures the host as
  slower.

  When the host can't run a protected-mode program at this speed for a
  moment, as in a load, and the sound queued for the host's device runs
  short, the program runs at the speed the host manages for the rest of
  the frame, so that its sound goes on. It goes no lower than 20000, or
  the number after `auto` if that is higher.

  A range (`auto 10000-60000`) needs no search. The game runs at the higher
  speed. If the host falls behind there for half a second or more, it goes
  down, and up again in steps once the host has kept up for two seconds or
  more. It also goes down a little where the game runs about 1 % slow for
  ten seconds or so, and then tries more after 30. In the first 30 seconds
  of play, it goes down as soon as the host is 50 ms behind, in one step to
  what the host seems to hold. The speed stays in the range also where plain
  `auto` would use less, as in a menu, and where it would use more:
  `auto_fps`, `auto_busy_os` and the `cpu` model's limits don't change it.
  The recompiler's limit for real-mode programs does: they get no more than
  200000, or the lower speed if that is higher (see `max` above for the
  reason). Only a protected-mode program that reads 256 KB a second or more
  from its drives and draws no frames gets all the host has, until the
  reading ends or its next picture comes.

  A host that can't hold the lower speed runs the game slower than real
  time, as with `auto 10000`. If it stays more than a tenth behind there
  over 10 seconds of play, Rust-DOS warns you, once in each start of the
  game, or again after you change its speed or graphics settings. Loads and
  films don't count. In a game that keeps reading 32 KB a second or more
  from its drives, the warning takes longer, up to about a minute, and
  comes only while you play it: with a key, a button or a stick held or the
  mouse moved in the last 10 seconds. The browser version doesn't warn you.

  On such a computer, plain `auto` often plays the game better: it goes
  under the range, so the game keeps its pace and its sound, with fewer
  pictures. Type `auto` for *CPU speed (cycles)* in the settings window
  (Ctrl+F12, in RetroArch also L3+R3), which counts at once. For a game
  with a profile, press F2 to keep it there; a range that the almanac gave
  the profile doesn't come back. The warning names `auto` where the game
  draws whole frames, for `auto` to go by, and the range starts above plain
  `auto`'s own least speed: 20000 for a protected-mode program.

  If you see that warning on a computer that runs other games of the same
  age well, please [open an
  issue](https://github.com/dividebysandwich/rust-dos/issues) with the line
  of the [log file](REFERENCE.md#log-file) that starts with `[SPEED]` and
  says "runs badly", and with your computer's processor and graphics card.
  In RetroArch, the line is in its own log: turn on *Settings > Logging >
  Logging Verbosity* and *Log to File*, and play until the warning comes
  again. Rust-DOS sends nothing by itself. A copy with `version_check=never`
  or `almanac_auto_lookup=never`, as games are sold with, doesn't ask for a
  report.

  For a game with a profile, Rust-DOS remembers the speed that the heavier
  scenes ran at, and starts from it the next time. It is in the file
  `held-speeds` in your Rust-DOS folder, and is measured again with another
  version of Rust-DOS, `renderer`, graphics card, `cpu`, `core` or range.
  It isn't a setting: a configuration with
  [known-good settings](#known-good-settings) records and compares the
  range alone. The RetroArch core keeps its own speeds, in
  `saves/rust-dos/`. The browser version remembers nothing.

  In RetroArch, type the range in the settings window (L3+R3 or Ctrl+F12)
  while the game plays, and save it with F2: the core option for the CPU
  speed has only fixed values. A range in the game's profile goes before
  that option. Content without a profile, such as a program or a disk
  image, has it saved in the core's `rust-dos.conf`, for all content. There
  it counts only with the core option at its default, and the speed held
  isn't remembered.

  In a range, the core knows that it is late from the time between
  RetroArch's frames, while the sound is on. With the sound off, it goes by
  its estimate of the computer alone, as plain `auto` always does there, and
  doesn't warn you if that is too slow for the range.
* `auto_fps` is the frame rate `cycles=auto` aims for: `auto`, the
  default, is the display's refresh rate (the 3dfx card's while it
  shows), and a number from 10 to 240 takes its place. A lower one, such
  as `30`, gives a game that would draw faster only the speed for that
  many frames a second; a higher one lets a game go past the display's
  rate. It applies at once, and the search for the speed starts over.
  While a program shows its frames through the frame rate cap
  (`fps_cap`), `auto` aims for no more than the cap.
* `auto_busy_os` (`true`, the default, or `false`): whether `cycles=auto`
  gives a program all the host has while it keeps a system that idles busy.
  Windows 95 and 98 halt the processor while nothing runs; once `auto` has
  seen the processor idle for half a measurement in protected mode (halted,
  waiting for a key in the BIOS or in a busy-wait loop the emulator skips),
  a program that keeps it from idling (under 5% idle, no frames, such as a
  3D benchmark building its next scene) runs at max instead of slowing down
  as a spinning menu would. The built-in Windows (`builtin_windows`) idles
  so too, and `auto` knows it from the start: a Win32 program that computes
  without drawing, such as a game unpacking its level, runs at max. A DOS
  program that the emulator's own DPMI host runs (DOS/4GW and the other
  extenders that use it) has no such system under it: its waits don't count,
  and its menus slow down as any other's. What `auto` has seen goes into
  save states, and is forgotten when the machine goes back to real mode (a
  reboot, a DOS program's end). It applies at once.
* `cpu` is the emulated processor. Each model has what the one it builds on
  has, and more:

  | `cpu` | The processor | What it has |
  |---|---|---|
  | `386` | A 386 | |
  | `486` | A 486DX with FPU | The default, except with a ToadForce (see below) |
  | `pentium` | A Pentium as DOSBox-X has one: CPUID GenuineIntel family 5 | The 486's, with the time stamp counter, MSRs, CMPXCHG8B and 4 MB pages, without the virtual-8086 mode extensions |
  | `pentium_mmx` | A Pentium MMX: family 5, model 4 | The Pentium's, with MMX, whose eight MM registers are the FPU's |
  | `k6_2` | An AMD K6-2: CPUID AuthenticAMD family 5, model 8, with AMD's extended leaves | The Pentium MMX's, with 3DNow!, SYSCALL/SYSRET and the K6's MSRs (EFER, STAR, the write handling control and test register 12), without the P6 instructions |
  | `pentium_pro` | A Pentium Pro as DOSBox-X's `ppro_slow`: family 6, model 1 | The Pentium's, with CMOVcc, FCMOVcc, FCOMI and FUCOMI, the P6 hinting NOPs and the local APIC base and microcode revision MSRs Windows 98 and ME read, without MMX |
  | `pentium_ii` | A Pentium II as DOSBox-X's: family 6, model 3 | The Pentium Pro's, with MMX and SYSENTER/SYSEXIT |
  | `pentium_iii` | A Pentium III (Katmai): family 6, model 7 | The Pentium II's, with SSE, FXSAVE/FXRSTOR, CR4's OSFXSR and OSXMMEXCPT, the processor serial number (CPUID leaf 3, until MSR 119h switches it off) and the cache descriptors of CPUID leaf 2 |

  None of them has RDPMC, a local APIC or memory type range registers, as in
  DOSBox-X.

  The time stamp counter counts the instructions, and so runs at a fixed
  `cycles` speed. At `max` and `auto`, whose speed changes as they run, it
  runs at a clock rate of the model's own: 200 MHz on a Pentium or Pentium
  Pro, 233 on a Pentium MMX, 450 on a Pentium II, 550 on a K6-2 and 600 on a
  Pentium III, so that programs which time with it, such as 3DMark 2000,
  measure right.

  The K6-2's 3DNow! arithmetic follows AMD's manual: it rounds to nearest,
  gives a zero below 2^-126 and the largest normal from 2^128, and has no
  exceptions; PFRCP and PFRSQRT give the exact results rounded to a single
  where the real one's tables give 14 and 15 bits.

  The Pentium III's SSE arithmetic rounds as MXCSR says, flushes to zero,
  and sets and masks the six exception flags as a Pentium III does: an
  unmasked one raises #XM, or #UD without OSXMMEXCPT. RCPPS and RSQRTPS give
  the exact reciprocal rounded to a single, within the precision Intel
  specifies for them. SSE needs CR4.OSFXSR, which a system that saves the
  SSE state sets; rust-dos's DPMI host sets it for its clients on a Pentium
  III.

  A DOSBox configuration's `cputype` of a Pentium imports as `pentium`, of a
  Pentium MMX as `pentium_mmx`, of a Pentium Pro as `pentium_pro`, of a
  Pentium II as `pentium_ii`, and of a Pentium III or DOSBox-X's
  `experimental` as `pentium_iii`.

  The `cpu` also gives the memory of a machine without a `memsize` line: 16
  MB up to a Pentium and 32 to 128 MB with the later ones (see `memsize`).
  Without a `cpu` line the processor follows the display adapter: a `486`,
  or a `pentium_iii` with `machine=svga_toadforce`, as the ToadForce's games
  were written for a Pentium II or better and a card of its class was never
  sold for a 486. That model isn't written to the configuration; the
  settings window shows it with **(auto)**, `cycles=auto` takes its least
  speed from it, and save states, `/api/status` and almanac reports carry
  the model the machine has. A `cpu` line wins: with a ToadForce, a model
  older than the Pentium II runs as set, with a line in the log that the
  card's games expect a Pentium II or better. Before the Pentium III, a
  ToadForce also loses its AGP Fast Writes, so programs of the built-in
  Windows write to its frame buffer at a Voodoo3's speed
  ([ToadForce](#toadforce)). The settings window of an earlier rust-dos
  wrote `cpu=486` into the configuration file it saved. When the video card
  is changed to the ToadForce in the settings window, a processor older than
  the Pentium II goes back to **(auto)**, and saving writes `cpu=default`; a
  processor picked after that stays. In a file edited by hand, remove the
  `cpu` line, or press Delete on the processor in the settings window, to
  have the card's default. A save state keeps the processor it was saved
  with, so one saved with a ToadForce by an earlier rust-dos loads as a 486.
* `core` is what runs the programs' instructions: `auto` (the default) and
  `dynamic` the dynamic recompiler, and `normal` the interpreter. The
  recompiler translates blocks of the program's code into the host's own
  and runs CPU-bound code several times faster. Both run programs exactly
  the same way, instruction for instruction, so there is no need to switch
  to the interpreter for a game that misbehaves. The recompiler needs an
  x86-64 or ARM64 host; on others and in the browser the interpreter runs
  everything, as `auto` has it do on a device that doesn't let programs
  make code of their own (iOS). `--core` overrides it. See
  [docs/dynrec.md](docs/dynrec.md).
* `fpu` is how the FPU adds and subtracts: `exact` (the default) as a real
  387 does, or `fast` on the host's 64-bit doubles, as it multiplies and
  divides anyway. `exact` rounds every sum once to the precision the control
  word asks for (64, 53 or 24 bits of significand) as its rounding field
  says (to nearest, down, up or toward zero). DOS programs mostly run at 64
  bits, and so do 16-bit Windows programs that use WIN87EM.DLL, such as
  Visual Basic 3's. Win32 programs run at 53 (the C runtime sets it) or 24
  (Direct3D), and Quake's rasterizer at 24 bits chopped. `fast` saves host
  CPU in programs that compute a lot with the FPU at 64 bits of precision,
  on both cores, but isn't exact: sums can differ from a real machine's in
  the last bits, they are always rounded to nearest at 53 bits whatever the
  control word says, and FXCH keeps only the doubles of the registers it
  exchanges (a value loaded as 80 bits loses its last bits there). Saved
  states load in either mode. In both, products, quotients, square roots
  and the sines, cosines, tangents and arctangents are the doubles', so they
  keep 53 bits of significand where a 387 keeps 64, rounded to nearest
  whatever the control word says, and the control word's precision field
  isn't used for them (a program that sets it to 53 bits, as Win32 programs
  built with MSVC do, gets close to what a 387 gives). Logarithms and powers
  of 2 (FYL2X, FYL2XP1 and F2XM1) have all 64 bits, rounded as the control
  word says: to nearest, they are less than one in the last place off.
  Loads, stores, integer conversions, compares and FRNDINT use all 80
  bits.
* `idle_skip=true` (the default) lets the emulator skip the passes of a
  program's busy-wait loops up to the next timer event, and sleep
  instead of running them: a program polling the keyboard through the
  BIOS, waiting for the vertical retrace, for the timer's tick count to
  change, for a time it reads from the PIT's count, as Windows 98's
  QueryPerformanceCounter does, or for the next millisecond of the
  built-in Windows's GetTickCount, timeGetTime or Windows 3.1's
  GetCurrentTime, or for the next timer event of a PeekMessage that
  finds nothing, as Johnny Castaway's animation loop does. A loop is
  skipped only after the emulator has seen one of its passes come back
  with the registers and the memory it wrote as they were, or as the
  same function of the PIT's count it read, and with nothing else to
  tell the passes apart (it reads no device but the video card's status,
  whose bits it looks at only through a mask, and the PIT's count, and
  calls no service of the built-in Windows but the clocks, PeekMessage
  and others that change nothing but the program's memory and registers,
  such as GetActiveWindow, GetCurrentTask, GetModuleUsage or KERNEL's
  Catch), so programs see the same as without it. `false` runs every
  pass.
* `idle_hint=true` lets Windows' own idle calls wait for the next timer
  event, as a halted CPU does: Windows 3.1's idle loop in 386 enhanced
  mode (its VMPOLL device calling out, and the kernel's idle call), which
  reads the timer in every pass, so `idle_skip` can't skip it. Unlike
  `idle_skip` this isn't exact: the loop runs fewer passes than on a real
  machine, which Windows doesn't notice, but timing-sensitive programs
  might. Off by default.

#### Memory

* `memsize` is the RAM in MB, from 2 to as much as motherboards took
  for the `cpu`: 64 MB for a 386, 128 MB for a 486, 256 MB for a Pentium
  and 512 MB for a Pentium MMX, K6-2, Pentium Pro, Pentium II or Pentium
  III. More than the CPU takes is warned about and cut to its most.
  Without the setting, the machine has what one with its `cpu` came
  with:

  | `cpu` | Memory without `memsize` |
  |---|---|
  | `386`, `486`, `pentium` | 16 MB |
  | `pentium_mmx`, `k6_2`, `pentium_pro` | 32 MB |
  | `pentium_ii` | 64 MB |
  | `pentium_iii` | 128 MB |

  With `machine=svga_toadforce` it has 128 MB with any `cpu` (64 MB
  with a 386, which takes no more), as the games that card is for ask
  for it. With `builtin_windows=true`, or in a game profile with
  `windows=builtin`, it has 64 MB at least, which most Windows 98 games
  asked for. With `builtin_windows=auto` it doesn't, as the memory is
  fixed before a Windows program is run. DOS programs have the 64 MB of
  `builtin_windows=true` too: give one that fails with that much
  `memsize=16` in its game profile. A `memsize` line sets the memory
  whatever the `cpu` and the card are, below these sizes too, for a
  program that runs only with less. The settings window shows `(auto)`
  beside a size that isn't set, and saving writes `memsize=default`, so it
  follows a later change of `cpu`, `machine` or `builtin_windows`. A file
  that an earlier version's settings window saved with F2 has a `memsize`
  line (16, unless it was changed), and that line sets the memory: delete
  it, or press Delete on the memory's row and then F2, for the default. The
  log's `MB of memory` line says which of the two the machine started with.
  Memory above the first megabyte is extended memory for DOS extenders and
  XMS; XMS 3.0's 32-bit functions and INT 15h E801h/E820h report all of it,
  HIMEM's older calls and the CMOS at most 64 MB, as on a real machine. Save
  states and rewind hold all of it, so they grow with it. Windows 95 with
  512 MB may need its file cache limited (`MaxFileCache` in SYSTEM.INI's
  `[vcache]`).
* `ems` gives programs expanded memory (LIM EMS 4.0, INT 67h), which
  many games of the early 1990s want: `true` (the default) or `false`.
  As with EMM386, 16 KB pages of extended memory show through a page
  frame at E000h, and EMS and XMS share the same memory. With EMS, DOS
  runs in virtual-8086 mode under a built-in monitor, as under EMM386:
  installers that look for a memory manager by reading CR0 find one,
  DOS extenders that find no DPMI host switch to protected mode through
  VCPI (INT 67h AX=DE00h-DE0Ch), and programs that announce Windows'
  start (INT 2Fh AX=1605h) get EMM386's switch to real mode and back.
  Programs that switch the processor themselves (to "unreal" mode, or
  with a DOS extender that only knows plain DOS) stop with a message, as
  they do under EMM386, and need `ems=false`, which runs DOS in real
  mode. Diagnostic tools such as HWiNFO find EMM386 and virtual-8086
  mode and warn about them; with `ems=false` they find neither. A change
  takes effect at the DOS prompt.
* `umb` gives DOS upper memory blocks between 640 KB and 1 MB, from
  D000h to EFFFh (to DFFFh with EMS), as DOS 5 with EMM386 has them:
  `true` (the default) or `false`. `LOADHIGH` (or `LH`) at the prompt
  loads a program there, so a TSR such as a mouse or sound driver stays
  out of the conventional memory games need, and programs can allocate
  upper memory themselves (INT 21h AH=58h). A change takes effect at the
  DOS prompt.
* `dos_high` packs DOS's tables (its data segment, the file table and
  the environment of programs started from the prompt) at the bottom of
  conventional memory, as `DOS=HIGH` leaves it: `true` (the default) or
  `false`. The first memory block is then at 05A9h, about 617 KB of
  conventional memory are free, and programs load below 64 KB, with a
  2 KB environment, its MCB included (`SET` says *Out of environment
  space* past it).
  `false` spreads them up to 0FFFh, where programs start at segment 1000h
  with 576 KB free, for an old program that fails below 64 KB ("Packed
  file is corrupt"). DOS keeps no code in the HMA, which stays free for
  programs through XMS. A change takes effect at the DOS prompt, unless a
  TSR is resident in conventional memory.
* `dpmi` gives DOS extenders a DPMI 0.9 host, as a memory manager or
  Windows provides one: `true` (the default) or `false`. DOS/4GW,
  PMODE/W, DOS/32A, Tran's PMODE, DJGPP and Borland's RTM (protected-mode
  Borland Pascal and C++ programs such as Jazz Jackrabbit) then run their
  programs as its clients rather than switching the processor
  themselves or bringing a host of their own, and take extended memory
  from it as they need it, so a DOS/4GW program can start another DOS
  extender's (demos such as Scoop's Luminous do). As under Windows, its
  clients can call DOS with INT 21h in protected mode, with selectors
  for their buffers. Off, they use VCPI with EMS on, as under EMM386, and
  run as they do on plain DOS with HIMEM with EMS off. A change takes
  effect for the programs started after it.

#### Video card and picture

* `machine` is the display adapter programs find when they look for one, and
  so the graphics they choose: `svga` (the default), `vga`, `ega`, `cga`,
  `tandy`, `pcjr`, `hercules`, `svga_et4000`, `svga_s3`, `svga_s3virge`,
  `svga_s3virgevx`, `svga_voodoo3`, `svga_banshee`, `svga_toadforce`,
  `svga_verite`, `svga_ati_3drage` or `svga_ati_3drage2`. [Choosing a video
  card](#choosing-a-video-card) says what each is and what it is for, and
  [video cards](#video-cards) describes each. A change takes effect at the
  DOS prompt.

  A DOSBox configuration's `svga_s3`, DOSBox's default, imports as `svga`,
  which is what DOS games get from it there; one that boots a hard disk,
  runs in a Windows of files (a package's `os=win311`), or mounts a folder
  or a package's archive with a Windows whose display driver is the S3's
  (`display.drv=S3*.DRV` in `WINDOWS\SYSTEM.INI`, as in each game of
  eXoWin3x), keeps `svga_s3`, as that Windows was installed with the S3's
  driver (unless the package's `os` boots another system in its place).
  `machine=` in its `[rust-dos]` or `[emulator]` section goes over the
  import's, as rust-dos's other settings there do (see
  [GAME-PACKAGES.md](GAME-PACKAGES.md#packages-made-for-dosbox)).
* `scale`, `fullscreen`, `aspect`, `vrr`, `filter`, `gl_api`, `upscaler`,
  `shader`, `monochrome`, `composite`, `composite_era`, `monitor_effects`
  and `fps_cap` decide how the window shows the picture: see [the window
  and the picture](#the-window-and-the-picture). `crt_curvature` and
  `crt_glow` shape the `crt` look ([CRT shaders](#crt-shaders)).
* `voodoo`, `voodoo_model`, `voodoo_memory`, `voodoo_renderer`,
  `voodoo_scale`, `voodoo_msaa`, `voodoo_anisotropy`, `voodoo_dither`,
  `voodoo_readback`, `voodoo_scale_shader`, `voodoo_texture_sampling` and
  `voodoo_gamma` set up the 3dfx cards: see [3dfx settings](#3dfx-settings).
* `extra_vesa_modes` sets which VESA modes larger than 1024x768 DOS
  programs find: `auto` (1280x1024 and 1600x1200 with `machine=svga`),
  `none`, or sizes such as `1920x1080`. `vesa_memory` sets the video memory
  of the VESA modes. See [larger VESA modes](#larger-vesa-modes). They take
  effect at the DOS prompt.
* `powervr=pcx1` or `pcx2` adds a PowerVR 3D card beside the display
  adapter, for games with a PowerVR version: the PCX1 (VideoLogic
  Apocalypse 3D) or the PCX2 (Matrox m3D, VideoLogic Apocalypse 3Dx; see
  [PowerVR PCX1 and PCX2](#powervr-pcx1-and-pcx2)). `off` is the default.
  It takes effect at the DOS prompt. `powervr_filter` is how it filters
  textures: `auto` (the default, as the game sets the card), `point` or
  `bilinear`; it changes at once.
* `reelmagic=true` adds a ReelMagic MPEG-1 card, for the DOS games that
  came in a version for it (see [ReelMagic](#reelmagic)). `false` is the
  default. It takes effect at the DOS prompt.
* `toadforce_memory`, `toadforce_renderer`, `toadforce_scale`,
  `toadforce_gamma` and `toadforce_identity` set up the
  [ToadForce](#toadforce), and `verite_risc`, `verite_mhz`, `verite_rom`
  and `verite_irq` the [Rendition Vérité](#rendition-vérité).

#### The built-in Windows

Before 1.11.0 these settings had other names: `win32`, `win32_version`,
`win32_depth`, `win32_desktop`, `win32_locale`, `win32_shims`,
`win32_dlls`, `win32_dlls_replace`, `win32_fonts`, `win32_indeo3_dither`,
`win32_setup_list` and `win32_trace` are now `builtin_windows`,
`windows_version`, `windows_color_depth`, `windows_resolution`,
`windows_locale`, `windows_shims`, `windows_dll_folder`,
`windows_replaced_dlls`, `windows_fonts`, `windows_indeo3_dither`,
`open_games_after_setup` and `windows_call_log`. A line under an old name
still sets the setting. When rust-dos reads a configuration file or a game
profile that it can write, it gives such lines the new names in the file:
only the names change, and comments, values, the order of the lines and
their line breaks stay. A file it can't write, such as a read-only one or
one on a CD, keeps the old names and works as before, and so does a file
in a folder named `fixtures`, where the tests keep their configurations.
A file with lines under both names of a setting takes the last one, and
keeps both lines as they are. Apart from such lines, everything rust-dos
writes uses the new names. The `rust-dos run` option `--win32` is now
`--builtin-windows`, and `--win32` still works.

* `builtin_windows` is when the built-in Windows runs Windows programs:
  `auto` (the default), `true` or `false`. A Win32 program, a Windows 95
  .EXE, runs from the DOS prompt in protected mode with paging, as Windows
  95 runs it, and ends back at the prompt. With `auto` the built-in Windows
  starts when DOS loads a Win32 or Windows 3.1 program (from the prompt, a
  batch file or another program), with a notice on the screen and in the
  log, and the machine is plain DOS again once that program and those it
  started have ended. Until then, and after, `C:\WINDOWS` has none of its
  files, so a DOS program sees the machine as with `false`. A Windows
  program whose DOS stub is a program of its own (2 KB or more that never
  names Windows, such as the DOS installer in Lands of Lore 2's SETUP.EXE or
  a DOS extender's loader) runs that stub with `auto`, as on plain DOS;
  `true` starts it in the built-in Windows. With `true` the built-in Windows
  is there from the start. Rust-dos 1.10.1 and earlier had `false` as the
  default. Its system DLLs are written into the emulator: KERNEL32, ADVAPI32
  and MSVCRT for heaps and virtual memory, files, modules, threads,
  structured exceptions, child processes, the registry and the C runtime;
  USER32 and GDI32 for windows, dialogs and drawing on an 800x600 desktop in
  a VESA mode; DDRAW, DSOUND, DINPUT, WINMM and OLE32 for DirectX 3 to 6
  games: DirectDraw in full screen on the card's VESA modes or in a window,
  DirectSound and wave audio in the `windows` mixer channel, MIDI to the
  MPU-401's synthesizer, CD audio and MIDI files through MCI, and the
  keyboard, mouse and joystick through DirectInput, which DINPUT8 is for
  DirectX 8 games; AVIFIL32 and MSVFW32 read AVI files and decompress and
  draw their frames, with Indeo Video 3, 4 and 5 and Cinepak as codecs,
  and AVIFIL32 writes new AVI files, but not streams into a file that was
  there before, nor through Windows' WAVE file handler;
  DMUSIC, DMIME, DMLOADER, DMSTYLE, DMBAND and DMCOMPOS play DirectX 6.1's
  DirectMusic on the same synthesizer; D3D8 is DirectX 8.1's Direct3D on a
  Banshee or Voodoo3, and OPENGL32 is OpenGL 1.1 there as 3dfx's ICD had it,
  with GDI32's pixel formats, SwapBuffers and gamma ramp, and on a Voodoo2
  full screen as 3dfx's Voodoo2 OpenGL driver had it. A program that calls a
  function they don't have ends with a message naming it, and one that needs
  a DLL that is neither among them nor beside it is refused. The registry is
  kept in `C:\REGISTRY.REG`, which is made the first time a program uses it,
  so a host folder mounted as C: gets that file. The built-in DLLs show as
  read-only files in `C:\WINDOWS\SYSTEM`, to DOS programs too while it is
  there, and `GLIDE2X.DLL` and `GLIDE3X.DLL` are among them only with a 3dfx
  card. A Windows 3.1 program (an NE .EXE) runs too, as Windows 95 runs it:
  its KERNEL, USER, GDI and other 16-bit modules are written into the
  emulator as well and go on to the 32-bit ones, and its own DLLs, such as
  Visual Basic's runtimes, load from beside it. With `false`, such a program
  runs its DOS stub, which says it needs Windows, and a notice says how to
  turn the built-in Windows on. How to use it and what differs from Windows
  98 is in [docs/builtin-windows.md](docs/builtin-windows.md), and how it is
  built in
  [docs/builtin-windows-architecture.md](docs/builtin-windows-architecture.md).
  The settings window sets it too, as "Built-in Windows" (auto, on or off)
  on its Emulator page; a change there takes effect at the DOS prompt. For
  an application that uses MFC42, the built-in Windows first looks for a
  copy of `MFC42.DLL` beside the program, in the guest system directory or
  in the `windows_dll_folder` folder. Without one it supplies part of the
  ANSI runtime for modal dialogs and programs with a main window. This
  supports the display selector in Infestation, LEGO Island's configuration
  dialog and the opening movie in Sorry! Programs that call other MFC
  functions can still stop at a missing function. Replacing MSVCRT through
  `windows_replaced_dlls` with a DLL in that folder also disables the MFC42
  fallback, which uses the built-in MSVCRT heap.
* `windows_dll_folder` names a host folder of Win32 DLLs that programs under
  the built-in Windows may load as their own code, such as Wine's 32-bit
  `lib/wine/i386-windows` folder. A DLL a program needs that is neither
  built in nor on the search path is read from there, as if it were in
  `C:\WINDOWS\SYSTEM`. A function such a DLL imports that the built-in DLLs
  don't have fails where it is called, returning 0, instead of ending the
  program; the folder's import libraries (`lib<name>.a`) say how many bytes
  of arguments each takes. Empty (the default), there is no such folder.
  Wine's MSACM32.DLL with its codecs runs this way, with
  `windows_replaced_dlls=msacm32`, for what the built-in MSACM32.DLL can't
  convert: it decodes MS ADPCM and IMA ADPCM itself, and otherwise only
  through the codecs installed on the machine (SYSTEM.INI's `msacm.<name>`
  entries and the registry's `MediaResources\ACM` key), such as the Windows
  Media Audio codec. See
  [Wine's DLLs as guest code](docs/builtin-windows-architecture.md#wines-dlls-as-guest-code).
* `windows_replaced_dlls` lists the built-in DLLs that the
  `windows_dll_folder` folder's DLLs of the same name replace, separated by
  commas, such as `comctl32,comdlg32`. Empty (the default), the built-in
  ones are used. An `opengl32.dll` that replaces the built-in one, such as
  3dfx's Voodoo2 OpenGL driver (`3dfxVGL.dll`, which draws with
  `GLIDE3X.DLL`), gets GDI32's `ChoosePixelFormat`, `SetPixelFormat`,
  `GetPixelFormat`, `DescribePixelFormat` and `SwapBuffers`, as Windows'
  GDI32 calls the loaded OpenGL32's. It takes the folder's `glu32.dll` with
  it, if there is one, since the built-in GLU32.DLL draws only through the
  built-in OpenGL32.
* `open_games_after_setup`: after a Windows setup typed at the DOS prompt
  makes shortcuts, the settings window opens at them on the Games page
  ([a setup typed at the prompt](#a-setup-typed-at-the-prompt)): `true`
  (the default) or `false`. The page lists them either way.
* `windows_version` is the version of Windows the built-in Windows is: `95`
  (the default), `98` or `98se` (Windows 98 Second Edition). It is what
  GetVersion and GetVersionEx say (4.00.950, 4.10.1998 or 4.10.2222 with
  " A " as its service pack), and what the registry's version values say,
  Internet Explorer's among them: 4.72.2106.8, Windows 95 OSR2.5's Internet
  Explorer 4, under `95`, and 5.00.2614.3500, Windows 98 SE's Internet
  Explorer 5, under `98se` and also under `98`, which no probe covers
  (#4333), unless a program changed those values, such as an Internet
  Explorer setup: then the key stays as the program left it under every
  setting, as long as it has `Version`, `IVer` or `Build` and doesn't hold
  all of the other setting's values without a name that only this setting's
  have (#4334). The values are those of English editions (#4335). Under `95`
  the DLLs of that Internet Explorer 4 (SHLWAPI, WININET and MSXML) aren't
  there all the same: a program that uses them needs `98`. Under `98` and
  `98se` the built-in DLLs have the functions Windows 98 added, such as
  MonitorFromWindow and GetFileAttributesExA, and there is MSIMG32.DLL, with
  AlphaBlend, GradientFill and TransparentBlt; under `95` a program that
  imports one of those doesn't start, as on Windows 95, and its message
  names the setting. These include USER32's GetAncestor, SendInput,
  TrackMouseEvent and GetWindowInfo, which earlier releases of rust-dos had
  under Windows 95 too, so a program that imports them needs `98`.
  COMCTL32's _TrackMouseEvent is there under every setting. The built-in
  DirectX is the same under every setting (DirectDraw 7, D3D8, D3D9 and
  DINPUT8), so it answers QueryInterface for IDirectDrawSurface7 and
  IDirectDraw7. What a program reads of its version is that of the newest
  DirectX each Windows could have: 8.0a under `95`, which 8.1 and 9 don't
  support, and 9.0c under `98` and `98se`. The registry's
  `HKLM\Software\Microsoft\DirectX` gives `Version` 4.08.00.0400 and
  `InstalledVersion` 8.0 under `95`, and `Version` 4.09.00.0904 and no
  `InstalledVersion` under `98` and `98se`, as 9.0c's setup writes them,
  with `RC` and `Debug` 0 under every setting. The version resources of
  DDRAW, DSOUND, DINPUT, DPLAYX, DPNET, D3D8, D3D9, DINPUT8 and the
  DirectMusic DLLs, which GetFileVersionInfo reads, say the same. MSVFW32's
  VideoForWindowsVersion returns its value only under `98se`. The values of
  the other two versions aren't known, so under `95` and `98` a program that
  calls it ends, and its message names the setting. A change takes effect
  for the next program that starts when none runs. The settings window has
  it on its Emulator page, as *Windows version*.
* `windows_locale` is the system locale of the built-in Windows, the
  language edition of Windows 98 it is. `en-US` is the default. The
  values, by the ANSI code page they read text in:
  * 1250 (Central European): `cs-CZ` Czech, `hr-HR` Croatian, `hu-HU`
    Hungarian, `pl-PL` Polish, `ro-RO` Romanian, `sk-SK` Slovak,
    `sl-SI` Slovenian, `sr-Latn-YU` Serbian in Latin script.
  * 1251 (Cyrillic): `be-BY` Belarusian, `bg-BG` Bulgarian, `ru-RU`
    Russian, `sr-Cyrl-YU` Serbian in Cyrillic script, `uk-UA`
    Ukrainian.
  * 1252 (Western European): `da-DK` Danish, `de-DE` German, `en-GB`
    and `en-US` English, `es-ES` Spanish, `fi-FI` Finnish, `fr-FR`
    French, `it-IT` Italian, `nb-NO` Norwegian, `nl-NL` Dutch, `pt-BR`
    and `pt-PT` Portuguese, `sv-SE` Swedish.
  * 1253 (Greek): `el-GR`.
  * 1254 (Turkish): `tr-TR`.
  * 1257 (Baltic): `et-EE` Estonian, `lt-LT` Lithuanian, `lv-LV`
    Latvian.
  * 932 (Japanese): `ja-JP`.
  * 936 (Simplified Chinese): `zh-CN` Chinese (PRC).
  * 949 (Korean): `ko-KR`.
  * 950 (Traditional Chinese): `zh-TW` Chinese (Taiwan).

  A program made for that language's Windows needs it to show its
  text: its ANSI bytes are read in the locale's code page, and the
  system's fonts and DEFAULT_CHARSET draw that code page's letters. The
  locale sets GetACP and GetOEMCP, the conversions of
  MultiByteToWideChar, WideCharToMultiByte and the C runtime, the case
  and sorting of text, GetLocaleInfo's names and formats of dates,
  numbers and money (with the currencies of 1998, before the euro),
  GetSystemDefaultLCID and GetUserDefaultLCID, and the registry's `Nls`
  values. Every one of these code pages is installed under every
  locale, as on a Windows 98 with multilanguage support, so a program
  that converts or draws text of another one explicitly gets it. The
  keyboard types the US layout's characters under every locale. Like
  `windows_version`, a change takes effect for the next program that
  starts when none runs, and a saved state goes on under the locale it
  was saved with. The settings window has it on its Emulator page, as
  *Windows language*.
* `windows_call_log` picks which calls of the built-in Windows' functions
  get a `[W32]` line in the [log file](REFERENCE.md#log-file) (and `[W16]`
  for the 16-bit modules), with the caller's address, the arguments and
  the result. `collapsed` (the default) writes the first 3 calls from
  each place in a program in a second of emulated time and counts the
  rest, then writes a line with the count, such as
  `[W32] 004D72B6: WINMM.timeGetTime x49812 more in 1.0 s`; a loop that
  goes on gets one line and a count a second. A game that polls tens of
  thousands of times a second thus leaves room in the log for what
  comes later. The calls of passes `idle_skip` skips aren't logged or
  counted. `all` writes every call, and `off` none. The debug server's
  `POST /api/win32 {"trace":"all"}` changes it while a program runs.
* `windows_shims` gives every program the built-in Windows starts the
  compatibility shims of an older Windows, the behaviours it had that
  Windows 98 doesn't: `none` (the default), `win31` or `win32s`. `win31` has
  a GDI heap for each 32-bit program's 16-bit code, which TOOLHELP's
  SystemHeapInfo gives it as hGDISegment (every other 16-bit program finds
  its bitmaps in GDI's own data segment), Windows 3.1's version, 3.10, which
  a 16-bit program gets from GetVersion and INT 2Fh AX=1600h instead of
  Windows 95's 3.95 and 4.0, and Windows 3.1's VMM, for 16-bit programs that
  run code of their own at level 0: an alias of the LDT at 00F7h, which INT
  2Fh AX=168Ah's "MS-DOS" entry gives, VMM's pages at 80001000h with its
  page directory at 80038000h, and one set of debug registers for all 16-bit
  programs, which they keep until none of them runs, and Windows 3.1's
  GetTickCount, GetCurrentTime and GetSystemMSecCount, whose milliseconds a
  16-bit program finds moving on once a tick of the PC's timer, every 54.925
  ms, instead of every millisecond, as do the times of its messages and of
  its timers' callbacks, and its timers come at those ticks, Windows 3.1's
  file dialog, which shows a 16-bit program's file name in lower case and
  lowers it in the program's buffer too, and Windows 3.1's time for a 16-bit
  program's SetDIBits, CreateDIBitmap, SetDIBitsToDevice and StretchDIBits,
  which on a desktop of 256 colours match each colour of the picture's table
  to the DC's palette on every call, and for KERNEL's resource functions,
  where it charges LoadResource some 7 ms on a 486 for reading a
  non-discardable resource of 8,100 bytes or more again, as the probe's loop
  took. On a desktop of 256 colours, a palette that a 16-bit program
  realizes in the background gets its colours once the program has destroyed
  the window whose palette was in front, unless that was a popup with an
  owner. A 16-bit program that gets VMM from this setting alone starts
  without it where it can't be given. `win32s` has those, Win32s's
  GlobalFlags, which leaves out the lock count, and Win32s's
  UTLinearToSelectorOffset. The [game fixes](#game-fixes) give them to the
  programs known to need them; the setting is for others. Each shim, by its
  name (`Win31GdiHeap`, `Win31Version`, `Win31Vmm`, `Win31Ticks`,
  `Win31FileDialog`, `Win31DibCosts`, `Win31ResourceCosts`,
  `Win31PaletteAtDestroy`, `GlobalFlagsWithoutLockCount`,
  `UtRegionSelectors`), is in
  [docs/compatibility-shims.md](docs/compatibility-shims.md). A change takes
  effect for the next Win32 program that starts, and for 16-bit programs,
  which share one process, once none of them runs.
* `window_timers` is when the timers that Windows programs set with
  SetTimer come. `fast` (the default) sends each one after the time the
  program asked for, up to 100 a second. `win98` sends them in steps of 55
  ms, 18 a second at most, as Windows 98 does. Set `win98` for Mayday:
  Conflict Earth, whose missions can stand still with `fast`, and try it
  when another game stands still or its animation runs too fast. Some
  games move a little more slowly or less smoothly with `win98`. The
  mouse's hover time and the blinking of the text cursor follow it too.
  Windows 3.1 programs that have the `win31` shims (above) keep Windows
  3.1's timers with either value. A change takes effect at once, and a
  program from a save state goes by the setting that rust-dos has when it
  loads the state.
* `windows_color_depth` is the depth of the built-in Windows' desktop:
  `auto` (the default) is the display adapter's own, 32 bits a pixel (24 on
  an S3 ViRGE, 16 on a 3dfx Banshee or Voodoo3); `8` is 640x480 with 256
  colours from a palette, as a Windows 3.1 or 95 display driver of 256
  colours gave it. Programs that say they need 256 colours, such as Iron
  Helix, need `8`. GetDeviceCaps then reports a palette device (RC_PALETTE,
  256 palette entries, 20 of them static), logical palettes take entries of
  the system palette when they are realized, and AnimatePalette changes the
  colors on the screen at once. `16` is High Color, 16 bits a pixel (5-6-5),
  which programs that say they need a 16 bit screen mode, such as Moto
  Racer, need when the adapter's own is deeper. `24` and `32` are True
  Color, 24 bits a pixel (3 bytes) or 32 (4 bytes): `32` gives a Banshee or
  Voodoo3 the True Color desktop 3dfx's driver offers. An adapter without
  the depth asked for has its own True Color depth instead, and the log says
  so: the S3 ViRGE has only 24, the others (the 3dfx cards and the ToadForce
  among them) only 32. A program can change the depth with
  ChangeDisplaySettings while it runs, to 8 or 16 bits a pixel or the
  adapter's True Color; its end gives this depth back. Like
  `windows_version`, a change takes effect for the next program that starts
  when none runs. The settings window has it on its Emulator page, as
  *Windows color depth*, while the built-in Windows is on, with the depths
  Display Properties lists. A depth picked in Display Properties becomes
  this setting, as one picked in the settings window does: the window shows
  it, and saves it if asked to (into the game's profile while a game from
  the Games page runs). It lasts for the rest of the run, also where
  settings from before it come back (the end of a game or of a program the
  almanac set up, a change of the libretro core's other options), until the
  depth is set again: in the settings window, with the libretro core's
  *Windows color depth* option, with `CONFIG -SET`, or by a
  `windows_color_depth` line in the profile of a game that starts or in the
  almanac's settings for a program.
* `windows_resolution` is the size of the built-in Windows' desktop:
  `640x480`, `800x600` or `1024x768`, as Display Properties set it on
  Windows. Without it, or with `auto`, which a game's profile sets over a
  size the configuration file has, Windows 95 (`windows_version=95`, the
  default), 98 and 98 SE start at 800x600, which holds a 640x480 window with
  its frame, and an 800x600 one such as Das Geheimnis der Ringe's launcher,
  which doesn't change the screen's size. GetSystemMetrics,
  EnumDisplaySettings and the `Resolution` of
  `HKLM\Config\0001\Display\Settings` report it, and the desktop shows at
  that size. The settings window's *Windows resolution* row sets it too. A
  game that draws in a 640x480 window with GDI and fills the screen only on
  a 640x480 desktop needs `640x480`;
  [the compatibility notes](docs/compatibility.md#windows-games-on-the-built-in-windows)
  name those. A program can still change the size with ChangeDisplaySettings
  while it runs; its end gives this size back. Like `windows_color_depth`, a
  change takes effect for the next program that starts when none runs. The
  settings window of an earlier rust-dos saved `windows_resolution=640x480`
  into the configuration file with the other settings, which keeps the
  desktop at 640x480: remove the line, or set the row to *auto*, to start at
  800x600.
* `windows_fonts` is where the built-in Windows reads the outlines of
  Arial, Times New Roman and Courier New, each regular, bold, italic and
  bold italic. `auto` (the default) reads Windows' own font files where
  it finds them: first in the emulated `C:\WINDOWS\FONTS`, where a game
  or you may have put them, then, on Windows and macOS, in the
  computer's fonts folder (`%WINDIR%\Fonts`, or
  `/System/Library/Fonts/Supplemental` and `/Library/Fonts`).
  `liberation` draws them from the Liberation fonts that come with
  rust-dos. A folder's path, such as `D:\w98fonts` or `~/fonts`, reads
  the files there; a relative path is from the configuration file's
  folder. The files have the names Windows gives them (`arial.ttf`,
  `arialbd.ttf`, `ariali.ttf`, `arialbi.ttf`, `times.ttf`, `timesbd.ttf`,
  `timesi.ttf`, `timesbi.ttf`, `cour.ttf`, `courbd.ttf`, `couri.ttf`,
  `courbi.ttf`), in any case. In a folder of the computer they may also
  have the names macOS gives them (`Arial Bold.ttf`). Each font missing
  from the folders, or whose file isn't that font, is drawn from
  Liberation: a folder with only `arial.ttf` gives the regular Arial and
  nothing else. Windows 98's own files draw close to what Windows 98
  drew, a few pixels a line apart where the hinting rounds otherwise; a
  newer Windows' Arial differs from them in a few characters, and
  Liberation in the shapes of most, by a pixel or two. Whatever draws
  them, each character takes the width it has on Windows 98, so text
  takes the same room. The files are read as a program of the built-in
  Windows starts, and shown to it in `C:\WINDOWS\FONTS` under Windows'
  names, for programs that read them themselves; a font drawn from
  Liberation shows as Liberation's file without its hinting. DOS
  programs, and a Windows installed on the emulated machine, never read
  them. A font drawn from Liberation for want of a file is looked for
  again by the next program, which finds a file a setup copied to
  `C:\WINDOWS\FONTS`. A `--deterministic` run doesn't read the
  computer's fonts folder, so its pictures are the same on every
  machine; the emulated C: and a folder named here are read as usual.
  The log names the file each font is drawn from. A change takes effect
  for the text drawn after it, and for the files from the next program
  on.

  With a Japanese, Chinese or Korean `windows_locale`, the characters of
  its code page that a font lacks, kana, ideographs and Hangul among
  them, come from a TrueType font for that code page: one the program
  added (AddFontResource), the one the text asks for if it is among
  them, whatever the setting; else the first of Windows 98's own files
  for it found in the emulated `C:\WINDOWS\FONTS` (`msgothic.ttc` and
  `msmincho.ttc` for Japanese, `simsun.ttc`, `simsun.ttf` and
  `simhei.ttf` for Simplified Chinese, `gulim.ttc`, `batang.ttc` and
  `gulim.ttf` for Korean, `mingliu.ttc` and `mingliu.ttf` for
  Traditional Chinese), which `liberation` doesn't read. Where there is
  none, they come from GNU Unifont, 16 pixels high and scaled to the
  font's size, which comes with rust-dos (under the SIL Open Font
  License 1.1, see THIRD-PARTY-NOTICES). A build without the `cjk-font`
  feature has no Unifont, and shows those characters as the font's
  default character.

  With `ja-JP`, programs also have the Japanese Windows 98's MS Gothic,
  MS P Gothic, MS UI Gothic, MS Mincho and MS P Mincho. Text in them
  takes the room it takes there, with characters from the same places:
  kana and ideographs as above, Latin letters from Liberation.
* `windows_indeo3_dither` is how the built-in Windows' Indeo 3 codec puts a
  film in 8 bits, for a program that decompresses it through the codec
  (ICDecompress or ICDecompressEx) to 256 colours, such as A Fork in the
  Tale. It doesn't change films that DrawDib, MCI, AVIFile or DirectShow
  play. `codec` (the default) dithers as Windows 98's codec does, with a
  pattern that repeats every 4 pixels. `smooth` passes each pixel's error
  on to the pixels next to it (error diffusion), over the same 236
  colours: the picture comes closer to the film's colours, with no
  repeating pattern, and the parts of the picture that stay still keep
  their pixels from frame to frame. A film that the program asked for in
  its own palette (ICM_DECOMPRESS_SET_PALETTE) takes the nearest of that
  palette's colours either way. A change takes effect from the next frame.

  ![A Fork in the Tale's film, the same frame with each dither](docs/evidence/indeo3-dither/a-fork-in-the-tale.jpg)

  A Fork in the Tale's film, the same frame: left `codec` (Windows 98's
  own dither), right `smooth`.

#### DOS

* `dos_version` is the DOS version programs are told (INT 21h AH=30h,
  AX=3306h and the PSP's), such as `5.00` (the default), `6.22` or `7.10`;
  `7.1` is 7.10, as DOSBox's `ver` has it. From 7.00 on, DOS has the FAT32
  functions of MS-DOS 7 that disk utilities use: the extended drive
  parameter block and free space (INT 21h AX=7302h and 7303h) and, from
  7.10, absolute disk reads and writes (AX=7305h), and INT 25h and 26h
  refuse FAT32 drives as MS-DOS 7.1 does. FAT32 drives mount at any version,
  as programs reach their files through DOS. While one is mounted, the FAT32
  functions, AX=7305h too, answer at any version, as MS-DOS 7.1 does under
  SETVER: a FAT32 drive's drive parameter block (AH=32h) is MS-DOS 7.1's,
  which only AX=7302h completes, and Windows 98 Setup checks a FAT32 C: this
  way. Below 7.10, INT 25h and 26h still read and write FAT32 drives, unlike
  MS-DOS 7.1, so DOS 5 programs that know only them keep reaching the
  volume. A change takes effect at once.
* `ansi_sys` is whether DOS's console takes ANSI.SYS's escape sequences:
  `true` (the default), as DOSBox's CON has them, or `false`, as a DOS
  without `DEVICE=ANSI.SYS`. With it on, the output of `ECHO`, of `TYPE`
  and of programs through DOS (INT 21h, INT 29h) takes colours
  (`ESC[...m`), cursor moves (`ESC[r;cH`, `ESC[nA` to `ESC[nD`, `ESC[s`,
  `ESC[u`) and clearing (`ESC[2J`, `ESC[K`), and INT 2Fh AX=1A00h reports
  ANSI.SYS installed. Turn it off for a program that misbehaves when it
  finds ANSI.SYS. A DOSBox-X configuration's `ansi.sys` in `[dos]`
  imports as it. A change takes effect at once.
* `keyboard_layout` is the layout the keyboard types in, as DOS's KEYB
  has them: `auto` (the default) takes the host keyboard's, or one of
  `us`, `uk`, `gr` (German, also `de`), `sg` and `sf` (Swiss German and
  French), `fr`, `be`, `it`, `sp` (`es`), `la` (Latin American), `po`
  (`pt`), `dk`, `no`, `sv` (`se`) and `su` (Finnish, `fi`). Keys send the
  scan codes of where they are, as on a real keyboard, so games that read
  the keyboard themselves find WASD where it is; AltGr types the third
  characters of the keys, and dead keys put their accents on the next
  letter. Characters code page 437 doesn't have (€, ø) type nothing.
  `KEYB` at the prompt changes it too.
* `game_fixes` fixes a few games that go wrong on real PCs too, or that
  can't work without their original disks, once Rust-DOS recognises
  them: `true` (the default), `false`, which runs them as a real PC
  would, or a list of the only fixes allowed, separated by commas
  (`game_fixes=nfl-football-win31-ticks`, or `game_fixes=none` for no
  fix). `game_fixes_off` leaves out the fixes it names
  (`game_fixes_off=jukebox-mod-hang`). A name that no fix has, in either
  setting, is an error, and Rust-DOS doesn't start with the
  configuration. [Game fixes](#game-fixes) lists them. A change takes
  effect at the DOS prompt.
* `bypass_wrappers` gives a Windows game the built-in Windows' own DLLs
  in place of the [wrappers](#wrappers-beside-a-game) that Rust-DOS
  knows, and the music files that come with one as an audio CD: `true`
  (the default) or `false`. A change takes effect when a game starts.
* `known_good_notice` shows a notice as a game starts with a
  configuration that its [metadata file](#game-metadata) calls
  known-good, or a warning if it has changed since: `true` (the
  default) or `false`. In a game's profile, it applies to that game.

#### Disks

* `hard_disk_speed` and `floppy_disk_speed` slow the disks down to those
  of the time; see [Disk speed and noises](#disk-speed-and-noises).
* `cd_pregap` (`auto`, the default, `zeros` or `unreadable`) is how CD
  drives without a `-pregap` of their own read the first track's pregap
  where the image doesn't keep it; see [CD images](#cd-images).
* `cd_speed` (`max`, the default, or `1x` to `72x`) slows the CD-ROM
  drives down to a real drive's speed; see [CD-ROM speed](#cd-rom-speed).
* `ide_hard_disks`, `floppy_controller` and `boot_cdrom` set up the disks of
  a system booted from a disk image: see [booting a disk
  image](#booting-a-disk-image) and [host folders in a booted
  system](#host-folders-in-a-booted-system).

#### Mouse

* `mouse_sensitivity` multiplies captured mouse movement on both axes:
  `0.1` to `10.0`, default `1.0`. The settings slider adjusts in `0.1`
  steps. Uncaptured positioning is unchanged.
* `mouse_capture_messages` says over the picture when the mouse is
  captured (and that Ctrl+Alt lets it go) or let go: `true` (the default)
  or `false`.
* `mouse_menu_hold` opens the settings window when the right mouse button
  is held for 1.5 seconds without moving the mouse, for a TV or a remote
  with no F12 or no keyboard at all: `true` (the default) or `false`. The
  program sees the press, and a release as the window opens; moving the
  mouse while holding the button keeps it an ordinary press. Turn it off
  for a game that has you hold the right button still.
* `pad_menu_hold` opens the settings window, and closes it, when the
  first gamepad's Select and Start are held together for a second, for a
  handheld or a TV with only a gamepad: `true` (the default) or `false`.
  The game sees both buttons until the window opens or closes, and no
  input of the pads from then until every input of the first is let go,
  as after the window closes with any of them held; while the window is
  open, the pads reach only the window. Turn it off for a game that has
  you hold both buttons. The libretro core and the browser don't have
  it.
* `pad_keyboard_hold` opens the [on-screen keyboard](#on-screen-keyboard),
  and closes it, when the first gamepad's Select and R are held together
  for a second: `true` (the default) or `false`. Turn it off for a game
  that has you hold both buttons. The browser doesn't have it.
* `mouse_autocapture` captures the mouse as it moves over the focused
  window while a program uses the mouse driver (INT 33h), and lets it go
  as the program's cursor reaches the edge of the screen and the mouse
  keeps going, with the host's pointer where that cursor was: `true` (the
  default) or `false`. Where the program's cursor is decides it, not
  where the host's pointer would be, since a game's cursor can move
  slower or faster than the host's. A cursor kept inside a window of the
  screen, and a game steering with the mouse's motion (AX=000Bh), keep
  the mouse until **Ctrl+Alt** lets it go; it goes too once the program
  stops using the mouse. A game that steers with the mouse again after
  its menu or a loading screen (a Windows game, or a DOS game reading
  the motion with AX=000Bh) gets it captured again as it moves, so mouse
  look turns on past the edge of the screen; one that Ctrl+Alt let go of
  stays so until it stops steering and starts again. Programs that read
  the PS/2 or a serial mouse themselves, such as Windows, still take it
  with a click.

#### Screenshots, recordings and rewind

* `capture_dir` is the folder screenshots and recordings go in:
  `capture` (the default) in the directory rust-dos started in, or a
  path of your own. Screenshots (Ctrl+F5, in the settings window too)
  and recordings show the picture with the monochrome look but without
  the messages at the top. With `record_ui=true` they show the settings
  window and the performance overlay (Ctrl+Shift+F12) as well while they
  are open; `false`, the default, shows the picture alone. A [manual's
  page](#manuals-and-extras) shows either way, a screenshot of it as sharp
  as the window shows it.
  `record_shader=true` has screenshots and video recordings show the
  picture through the CRT shader, as the window does and at the size it
  shows it (without the black bars around it); `false`, the default,
  shows it plain. Drawing the picture again for them and reading it back
  takes the host some time a frame while a video records, and none
  otherwise. Animations (GIF) stay plain, as their 256 colours can't
  hold the shader's.
  Video recordings are AVI files in DOSBox's lossless ZMBV codec, which
  ffmpeg, VLC and mpv play, at 60 frames a second of the machine's time
  with its sound, so they keep in step through pauses and fast forward;
  a recording stops at 1 GB.
* `rewind=true` keeps the machine's states of the last minutes, a state
  for every `rewind_interval` it runs, and holding **Alt+F11** goes back
  through them: at the game's own speed at first, faster the longer the
  key is held, up to ten times the game's speed after two and a half
  seconds. Letting the key go leaves the game paused there, with how far
  back it went on the screen and the keys that step and resume. In that
  pause, a tap of Alt+F11 or Left (the arrow key, the gamepad's d-pad or
  left stick) steps back a state, and Right steps forward one, up to the
  moment rewinding started; neither reaches the game, and the message says
  when there is no older or newer state. Any other key, mouse click or
  gamepad button resumes the game and reaches it as well. Moving the mouse
  doesn't, nor do Ctrl, Alt and Shift on their own, nor Select while
  `pad_menu_hold` or `pad_keyboard_hold` is on; with `mouse_menu_hold`, a
  right click resumes as it comes up, without reaching the game. Holding
  Alt+F11 again goes further back. Once the game plays on, the states
  after the one it resumed from are gone. The settings window and the
  other hotkeys work in the pause and leave it paused, but for loading a
  save state or resetting the machine. In a LAN room the game goes on as
  soon as the key comes up. `rewind_memory` is the memory the states may
  take in MB (256 by default; 16 to 4096): each state takes only what
  changed since the one after it, so a game that changes little goes back
  a long way. The newest state is kept whole, so the memory has to hold more
  than one state of the machine, which grows with its memory, its 3D card's
  and what a Windows game has written out to the page file (up to 1 GB):
  when one state takes more, rewind shows a message once and keeps no states
  until `rewind_memory` is raised or the hardware changes. `rewind_interval`
  is the time of the game between two states, in seconds (2 by default; 0.25
  to 60). Taking a state holds the emulator up for a moment, longer the
  larger the machine, so a longer interval makes those moments rarer, and
  rewind goes back in longer steps. The states start over when a game starts
  or ends, the hardware changes or a [save state](REFERENCE.md#save-states)
  is loaded. Off by default.

#### Startup and the rest

* `post` shows a BIOS power-on self test before the built-in DOS starts,
  and at each reboot: `off` (the default), `quick` (about a second) or
  `full` (about three, the memory counted up as it is tested). It lists the
  CPU, the memory, the drives and the sound cards. **Del** while it shows
  opens the settings as a period CMOS setup utility, whose pages are
  changed with PgUp/PgDn or +/-; nothing changes until *Save & Exit Setup*
  (**F10**), which applies and saves the settings and restarts the
  machine. **Esc** skips the memory test. A booted disk image has no POST
  of rust-dos's.
* `pause_in_settings` pauses the program while the settings window is
  open: `all` (the default) or `true` on every page, `not_mixer_stats`
  on all but the Mixer and Stats pages, where it plays on (what `true`
  did before rust-dos had `all`), or `false`, to let it run on behind
  the window. Space on the Mixer and Stats pages runs a paused
  program there, and pauses a running one. In a LAN room it always runs
  on.
* `priority` is how rust-dos shares a busy Windows computer with other
  programs. `auto` (the default) runs it above normal priority while a
  program runs and the window is in front, so that a download, a virus
  scan or a compiler in the background doesn't make the game stutter or
  its sound break up. Paused, in the background or minimised, with
  `--deterministic` and with a debug server, it runs at normal priority.
  `normal` always does, and `above` raises it whenever a program runs, in
  the background too. The window on the desktop decides with a VR headset
  as well, so `above` can be the better choice there. A priority that
  rust-dos gets from outside, as with `start /low` or in the Task Manager,
  stays. Other systems don't let a player's program raise its priority, so
  there the setting does nothing.
* `version_check` asks rust-dos.com at startup whether a newer version
  is out (`https://rust-dos.com/version.json`), once you have
  [agreed](#what-rust-dos-sends). The request has Rust-DOS's name
  and version and the time. A newer version shows in a notification over
  the picture and in a line under the box above the first DOS prompt. When
  the answer is slow to come, the line names the version the last check
  found, and the notification follows once the answer is in. `true` (the
  default), `false` (the default in a Linux distribution's package, which
  the distribution updates), or `never`.
  Deterministic mode and the debug server never check, and a game's
  profile can turn the check off for its own start. `never` is for a
  copy shipped with a game and kept at one version: the check is off, the
  setting leaves the settings window so it can't be turned back on there,
  and saving the settings keeps the line. See [Shipping Rust-DOS with a
  game](#shipping-rust-dos-with-a-game).
* `almanac_auto_lookup` (*Automatic almanac lookup* on the settings window's
  Emulator page) looks a game up in almanac.rust-dos.com as it starts, once
  you have [agreed](#what-rust-dos-sends). It sends the program file's name,
  size and checksums, and then reads the game's settings there. If the
  almanac has settings for it that differ from yours, Rust-DOS asks whether
  to use them. For a game with a [game profile](#game-profiles) they go into
  the profile. A program started from the prompt plays with them, and your
  own come back once it has ended; the next time it gets them without
  asking. A moderator's blessed settings win over the ones most reports
  chose. Only the machine's settings (CPU, memory, sound cards and the
  like), the [frame rate cap](#frame-rate-cap) and what draws the 3D cards
  (OpenGL or software) come from it, never drives, commands or paths. What
  the almanac doesn't name stays as your configuration has it. The display
  adapter, the processor and the memory (`machine`, `cpu`, `memsize`) are
  the exception: if a game's reports don't name one of them, the game starts
  with its default, unless the game's own profile sets it. Your files keep
  what they have. *Fetch settings from Almanac* while a game plays writes
  such a setting into its profile as `default` when you save. Without a game
  it leaves your own in use, and says so. A player's [gamepad
  mapping](#gamepad-mappings) for the game can come with the settings: the
  question names it, and while a gamepad is connected, Rust-DOS asks about
  it where the settings are the same too. The two speeds that players tried
  a game at can come too, as the setting `cycles=auto 10000-60000`
  ([processor and speed](#processor-and-speed)). A speed that you set in the
  game's profile stays, but its `cycles=auto`, which Rust-DOS writes there
  itself, makes way for them. The values:
  * `ask` (the default) asks before the settings are used.
  * `apply` uses them for programs from the prompt without asking, which
    counts as your yes if you choose `ask` later. Games with a profile keep
    theirs.
  * `off` (the default in a Linux distribution's package) sends nothing.
    *Turn off automatic almanac lookup* in the question sets it. *Fetch
    settings from Almanac* in the settings window works with any value.
  * `never` is `off` for a copy shipped with a game, and also takes the
    setting out of the settings window. See [Shipping Rust-DOS with a
    game](#shipping-rust-dos-with-a-game).

  The game waits three seconds at most for the answer, and Esc or a click
  ends the wait: the game isn't looked up again in that run then. Without an
  answer it starts with your settings, only the log says so, and nothing
  more is asked in that run. What was answered is kept, so a game is looked
  up again only when one of the settings that the almanac gave has changed
  (for a program from the prompt, your own `machine`, `cpu` and `memsize`
  count too), a week after the almanac didn't know it, or once there is a
  gamepad or a touchscreen that it has more for. A game with [known-good
  settings](#known-good-settings) that it still has isn't looked up, not for
  a gamepad mapping either, nor is a program from the prompt while your
  configuration file has its own. A game whose profile has no `[launch]`
  section is looked up from its second start on, by the program it ran last.
  One whose profile only runs its installer so far isn't looked up. Of a
  packaged game's ways to start, only the default one is looked up, and none
  if the package's `rust-dos.conf` has `almanac_auto_lookup=off` or the
  older `almanac_auto=false`.

  Answers are kept in the `[almanac]` section of the game's profile, and for
  programs from the prompt in the file `almanac-answers` in your
  configuration folder, with a section for each program's MD5. To be asked
  again, delete the section.

  Saving the settings while a program plays with the almanac's writes your
  own, with what you changed since it started. To keep the almanac's, pick
  the game in *Fetch settings from Almanac*, then save. While the settings
  window is open, what waits for the almanac starts once it closes.
  Deterministic mode, `--hidden`, `--input-script`, `--record-input` and the
  debug server never ask. A game's profile can turn the lookup off for the
  game, but not on.

  Before 1.11.1 this was `almanac_auto`: its `true` still works as `apply`,
  but its `false`, which every save wrote, counts only in a package.

  [What Rust-DOS sends](#what-rust-dos-sends) lists this and everything
  else that goes online.
* `guest_mounts` says what batch files and programs can mount: `inside`
  (the default), only what is in the folders you mounted, or `anywhere`.
  It is read from your own file only. See [What programs can
  mount](#what-programs-can-mount).
* `run_lock` is the machine-wide [run lock](#the-run-lock): `on` (the
  default), `off`, or the directory to keep it in, relative to the
  configuration file's directory.

### `[sound]`

* `sbtype` is the Sound Blaster: `sb16` (the default), `sb16vibra`,
  `awe32`, `sbpro2`, `sbpro1`, `sb2`, `gb` or `none`. `sbbase` (hex),
  `irq`, `dma` and `hdma` (the SB16's and AWE32's 16-bit channel) set its
  resources; the defaults are 220, 7, 1 and 5. The `BLASTER` environment
  variable follows them.
* `gb` is Creative's Game Blaster (the Creative Music System, C/MS) in
  place of a Sound Blaster: two Philips SAA1099 chips on a 7.16 MHz
  clock, twelve square-wave voices with noise and envelopes, at `sbbase`
  (220h unless set). The first chip is at base+0 (data) and base+1
  (address), the second at base+2 and base+3. The card's detection chip
  is at base+4 to base+0Fh: base+4 reads 7Fh, and a byte written to
  base+6 or base+7 reads back from base+0Ah and base+0Bh, which
  Creative's drivers and the games that look for the card check. The
  card has no IRQ, DMA or digitized sound, and no `BLASTER` variable. It
  plays on the mixer's `cms` channel. DOSBox's `sbtype=gb` imports as
  this.
* `cms=true` fits the two SAA1099s to the SB 2.0 (`sbtype=sb2`), at its
  base+0 to base+3, where its DSP has no ports. The first Sound Blaster
  (1.0) had the chips fitted for C/MS games, and the SB 1.5 and 2.0 had
  empty sockets for them, sold as an upgrade, so the default is `false`.
  The SB 2.0 with them has no detection chip, as on the real cards. The
  SB Pro and SB16 have no sockets, and `cms` does nothing on them. From a
  DOSBox configuration, `sbtype=sb1` (with DOSBox Staging's `cms=auto`,
  its default) imports as `sbtype=sb2` with `cms=true`, `cms=on` or
  `off` as itself, and DOSBox 0.74's `oplmode=cms` as `cms=true`.
* `sbpro1` is the first Sound Blaster Pro (CT1330, DSP 3.00), which
  DOSBox's `sbtype=sbpro1` imports as. Creative's early drivers for it,
  such as Mega lo Mania's, take only DSP 3.00 and 3.01 and don't find an
  `sbpro2`, whose DSP is 3.02. Its FM synthesizer is two OPL2 chips, as
  on the real card (`opl=dualopl2`, which `opl=auto` gives it): the left
  one at base+0/1 plays on the left only, the right one at base+2/3 on
  the right only, and base+8/9 and 388h/389h write both. A program that
  checks for an OPL3 finds none.
* `sb16vibra` is an SB16 as Creative's ViBRA16C (CTL0070, DSP 4.13), an
  ISA Plug and Play card, as DOSBox-X's `sbtype=sb16vibra` is. The BIOS
  leaves it configured at the resources above, so DOS programs find it as
  they find an SB16. Windows 95 finds it as a Plug and Play device
  ("Creative ViBRA16C PnP", with its audio device CTL0001 and its game
  port CTL7001) and gives it the resources it picks: the card's ports,
  IRQ and DMA channels move there. The MPU-401 stays at 330h, the OPL3 at
  388h and the game port at 201h whatever Windows gives those parts.
* `awe32` is an SB16 with the AWE32's EMU8000 wavetable synthesizer at the
  base + 400h, 800h and C00h (620h, A20h and E20h), as games with AWE32
  music drivers expect it; `BLASTER` gets its `E620`. The card starts as
  Creative's `AWEUTIL /S` leaves it, and the built-in `AWEUTIL` command
  does that again. The General MIDI instruments are in the card's 1 MB
  ROM, which is Creative's and doesn't come with rust-dos: `awe32rom` is
  the file (`awe32.raw`, or a directory with it). Without the setting
  rust-dos looks for `awe32.raw` in its configuration directory (also in
  an `AWE32ROM` directory there) and in the working directory, and the
  libretro core in the frontend's system directory. The settings
  window's Sound page downloads it from the copy the libretro PCem core
  keeps, checked by its SHA-256 (a Linux distribution's package may leave
  such downloads out). Without the ROM the card works and plays the
  instruments programs load into its RAM; the ROM's are silent.
  `awe32ram` is the RAM in KB: `512` (the default, as the AWE32 came),
  `0`, `1024`, `2048`, `4096`, `8192`, `12288`, `16384` or `28672`.
* `opl` is the FM synthesizer: `auto` (the default), `opl3`, `opl2` or
  `dualopl2`. `auto` is two OPL2s with `sbtype=sbpro1` and an OPL3 with
  every other card. `dualopl2` is the first SB Pro's pair of OPL2s:
  base+0/1 writes the left chip, base+2/3 the right one, and base+8/9 and
  388h/389h both; 38Ah and 38Bh aren't there, as on that card. The status
  at base+0, base+8 and 388h is the left chip's, at base+2 the right
  chip's. It reads as an OPL2's, so a program's OPL3 check fails as on the
  real card. The left chip plays on the left output only and the right
  chip on the right only, and the Sound Blaster mixer's FM volume sets
  each side. A DOSBox configuration's `oplmode=dualopl2` imports as
  `dualopl2`, and its `auto` as `auto`.
* `adlibgold` installs the AdLib Gold 1000: `true` or `false` (the
  default). It is an OPL3 with a control chip (mixer, EEPROM), a stereo
  processor (TDA8425), the optional surround module (YM7128B) and two
  12-bit sample channels (the YMZ263 MMA) with their own IRQ and DMA. It
  takes eight ports, 388h to 38Fh unless `adlibgoldbase` (hex, 200 to 3F8
  in steps of 8) moves it; the FM chip still answers at 388h then. With
  the card the FM synthesizer is an OPL3 whatever `opl` says, and its
  timers interrupt on the card's IRQ. `adlibgoldirq` (3, 4, 5 or 7) and
  `adlibgolddma` (1 or 3) set the card's resources; the defaults are 7 and
  1, the Sound Blaster's, which works while a game uses one card at a
  time. The FM chip is both cards' here, though: a Sound Blaster game that
  looks for an AdLib by running the FM timers also raises the card's IRQ,
  which its Sound Blaster driver may take for its own. Leave `adlibgold`
  off for such games, or move `adlibgoldirq`. `adlibgoldsurround` fits the
  surround module: `true` (the default) or `false`. A DOSBox
  configuration's `oplmode=opl3gold` imports as `adlibgold=true`. The
  card's sampled sound is the mixer's `adlibgold` channel; its FM goes
  through the card's output stage on the `fm` channel.
* `soundfont` is a General MIDI SoundFont (`.sf2`, or compressed `.sf3`)
  for music programs send to the MPU-401 at 330h. A large `.sf3` stops
  rust-dos for some seconds, at the start or when it is picked.
* `gus` installs the Gravis Ultrasound: `true` (the default) or `false`.
  `gusbase` (hex: 210, 220, 240, 250 or 260), `gusirq` and `gusdma` set
  its resources; the defaults are 240, 5 and 3. The `ULTRASND` and
  `ULTRADIR` environment variables follow them; drivers that program the
  card's IRQ and DMA latches themselves get what they ask for.
* `gusdrive` is the drive letter (D to Y) of the Gravis patch set built
  into rust-dos, or `none`. The default is `X`. The drive is read-only and
  holds the patches with `ULTRASND.INI` in `\ULTRASND`, as the Gravis
  installer leaves them. The drive exists only if GUS is enabled.
* `ultradir` is the DOS directory of the Ultrasound software and patches.
  It defaults to `\ULTRASND` on `gusdrive` (`X:\ULTRASND`), or to
  `C:\ULTRASND` with `gusdrive=none`. To use patches of your own, copy
  them with their `ULTRASND.INI`, as the Gravis installer leaves them, to
  the folder `ultrasnd` beside the configuration file's default location
  (`~/.config/rust-dos/ultrasnd` on Linux): they take the built-in ones'
  place on `gusdrive`. Or set `gusdrive=none` and put them in `ultradir`.
  A Linux distribution's package may come without the built-in patches.
  There is no drive then until yours are there, and rust-dos says so when
  a game looks for them.
* `midisynth` picks what plays the MPU-401's MIDI: `auto` (the default:
  the SoundFont if `soundfont` is set, else the Ultrasound patches listed
  in `ULTRASND.INI` in `ultradir`), `soundfont`, `gus`, `mt32`, `sc55`,
  `host`, or `none`. The built-in patches play even without the Ultrasound
  (`gus=false`) unless `gusdrive` is `none`. When the SoundFont can't be
  loaded, the patches play instead, and with `gus`, a SoundFont that is set
  plays where there are no patches. A build without the built-in patches
  falls back to the system's General MIDI SoundFont, such as those of
  Debian's packages `timgm6mb-soundfont` and `fluid-soundfont-gm`.
* `mt32` plays a Roland MT-32 or CM-32L, emulated by
  [munt](https://github.com/munt/munt). rust-dos loads munt's library
  when the MT-32 is chosen, so it has to be installed: `munt` on Arch
  (from the AUR) and `brew install mt32emu` on macOS. Debian and Ubuntu
  have no package of it: build it from munt's source. The Windows
  downloads (`mt32emu-2.dll` beside `rust-dos.exe`) and the Flatpak come
  with it, under munt's LGPL 2.1. `mt32lib` gives the library's path if
  it is somewhere else (only in [your own
  file](#your-own-configuration-file)): on Windows Rust-DOS looks
  beside `rust-dos.exe` and in Windows' system folder, on macOS beside the
  program and in Homebrew's and MacPorts' folders, and on Linux in the
  system's library folders. The MT-32's ROMs are not part of it:
  `mt32roms` is the directory with a control ROM and a PCM ROM of the same
  model, whatever the files are called, unpacked and directly in it: zip
  archives and subfolders aren't searched. Without the setting rust-dos
  looks in `mt32-roms` in its configuration directory
  (`%APPDATA%\rust-dos\mt32-roms` on Windows,
  `~/.config/rust-dos/mt32-roms` on Linux, for the Flatpak `mt32-roms` in
  `~/.var/app/io.github.dividebysandwich.rust-dos/config/rust-dos`,
  `~/Library/Application Support/rust-dos/mt32-roms` on macOS; in portable
  mode, `mt32-roms` in the portable data folder; with a `rust-dos.conf`
  beside the executable, `mt32-roms` beside it), then in DOSBox Staging's
  `mt32-roms` (in `%LOCALAPPDATA%\DOSBox` on Windows, `~/.config/dosbox`
  on Linux, `~/Library/Preferences/DOSBox` on macOS), and on Linux in
  `/usr/share/mt32-rom-data`. With the MT-32 chosen, the settings window's
  *MT-32 ROMs* row shows whose ROMs it found, or `none found`. The Flatpak
  finds only the first by itself: for the others, set `mt32roms` to
  `~/.config/dosbox/mt32-roms` or `/run/host/usr/share/mt32-rom-data`.
  `mt32model` picks the ROMs to play with: `auto` (the CM-32L's if they
  are there, else the MT-32's), `mt32` or `cm32l`. What a game shows on the
  MT-32's display appears over the picture.
* `sc55` plays a Roland Sound Canvas: the SC-55, SC-55mkII, SC-55ST,
  SC-155 (mkII), CM-300/SCC-1, SCB-55 or RLP-3237, built into rust-dos as
  a port of [Nuked-SC55](https://github.com/jcmoyer/Nuked-SC55), which
  emulates the module's chips and runs Roland's own firmware. The
  firmware and sounds are Roland's ROMs, which don't come with rust-dos.
  rust-dos finds them by their contents, whatever the files are called,
  in subfolders and in zip archives too: in `sc55roms`, or without it in
  `sc55-roms` in its configuration directory and in DOSBox Staging's
  `soundcanvas-roms` (for the Flatpak, set `sc55roms` to
  `~/.config/dosbox/soundcanvas-roms`). The settings window's Sound page
  can download them from the Internet Archive once you agree to it
  (*Download the Sound Canvas ROMs...*, which a Linux distribution's
  package may leave out), checks every file against the known dumps, and
  puts them in `sc55-roms`. `sc55model` picks the module: `auto` (the
  default: the SC-55 v1.21, which most games were written for, if its ROMs
  are there, else the SC-55mkII, else any other found), a model (`mk1`,
  `mk2`, `st`, `sc155`, `sc155mk2`, `cm300`, `scb55`, `rlp3237`) or a
  version of one (`mk1-v1.21`, `mk2-v1.01`, ...). The module needs a moment
  when it is switched on and after a GS reset (the mkII 1.6 s), as the real
  one does. Text a game puts on the display appears over the picture.
* `host` sends the MIDI out of a MIDI port of the computer (ALSA,
  CoreMIDI or Windows MIDI): to a real MT-32 or Sound Canvas, or to a
  software synthesizer such as FluidSynth or munt's. `midiport` is a part
  of the port's name or its number; the default is the first port (on
  Linux, the first other than Midi Through). Building rust-dos with it
  needs ALSA's development files on Linux (`libasound2-dev`); without the
  `hostmidi` feature it is left out.
* `lpt_dac` puts a DAC on the parallel port LPT1 (378h), which many games
  of the late 1980s and early 1990s play digital sound through: `none`
  (the default), `disney` (the Disney Sound Source, with its 16-byte
  FIFO played at 7 kHz) or `covox` (the Covox Speech Thing). Both sound
  through filters that give them the real devices' sound, as in DOSBox
  Staging. A change takes effect at the DOS prompt.
* `tandy` is the Tandy 1000's and PCjr's sound chip at port C0h, three
  square waves and noise: `auto` (the default) on those machines, `on`
  on any (for games that play Tandy sound with VGA graphics), or `off`.
* `pit2_gate_at_start=true` starts PIT channel 2, the PC speaker's
  timer, with its gate (port 61h bit 0) high and its count running in
  mode 3 from FFFFh, with the speaker silent. The default, `false`, starts
  it with the gate low and the count stopped, as on a real PC, whose BIOS
  clears port 61h bits 0 and 1 after the POST beep, and as in DOSBox and
  86Box. Bao Xiao San Guo Zhi (SANGO.EXE) needs `true`: it reads its
  random numbers from the channel without setting it up or raising the
  gate, so with the gate low every roll is the same. DOSBox-X's
  `pcspeaker clock gate enable at startup` is the same setting and
  imports as this one. Put it in the game's
  [profile](#game-profiles) to have it for that game only. A change takes
  effect at the DOS prompt.
* `hard_disk_noise` and `floppy_disk_noise` add the drives' noises; see
  [Disk speed and noises](#disk-speed-and-noises).

### `[mixer]`

The volume of each sound source in percent, from 0 to 200: `speaker` (the
PC speaker and the prompt's beeps), `sb` (the Sound Blaster's digital
audio), `fm` (the FM synthesizer), `gus`, `midi`, `cdaudio`, `disknoise`,
`lptdac` (the Covox or Disney Sound Source), `tandy` (the Tandy's and
PCjr's sound chip), `cms` (the Game Blaster's SAA1099s), `awe32` (the
AWE32's wavetable synthesizer), `monitor` (the [monitor's
effects](#the-window-and-the-picture)), `modem` (the [modem's
speaker](#serial-and-modem-games)), `windows` (the built-in Windows's
sound: DirectSound and WinMM's wave audio), `reelmagic` (the [ReelMagic
card's](#reelmagic) films), and `master` for all of them together. At 100,
the default, a source plays as loud as its card makes it. The volumes
apply on top of the Sound Blaster's own mixer, which programs set.

While a game runs, Ctrl+Shift+F7 and Ctrl+Shift+F8 turn `master` down and
up in steps of 5%, and show the new level (`volume_down` and `volume_up`
in [`[hotkeys]`](#hotkeys)). It is the same setting: the settings window's
Mixer page shows it, and F2 there saves it to the game's configuration.
Ctrl+F8 turns the sound off and on without changing `master`, and a volume
key turns it back on.

* `speaker_filter` gives the PC speaker the sound of the small speaker in
  a PC, without the harsh edges of its square wave: `on` (the default)
  or `off`.
* `sb_filter` is the Sound Blaster's output filter: `auto` (the default)
  filters as the model in `sbtype` does, at 4.8 kHz on an SB 2.0, 3.2 kHz
  on an SB Pro and half the sample rate on an SB16; `off` leaves the
  sound as the card makes it.
* `sb_coupling` is the capacitor on the outputs of the Sound Blaster, the
  AdLib and the AdLib Gold, a high-pass at 3 Hz: `on` (the default) or
  `off`. A card's DAC (the Sound Blaster's, or the AdLib Gold's for its
  sampled sound) holds its last sample until the next, and the FM
  synthesizer holds a level when a program stops a note by setting its
  frequency to 0 without a release. With the capacitor that level fades
  out of the mix within a fraction of a second, as on the real card;
  `off` mixes it as it is, so a level a program leaves the card at stays
  in the mix as a constant offset.
* `reverb` adds a room to the music of the FM synthesizer, the Gravis
  Ultrasound and MIDI: `off` (the default), `tiny`, `small`, `medium`,
  `large` or `huge`. `chorus` thickens them: `off` (the default),
  `light`, `normal` or `strong`. The presets and how much of the music
  they get follow DOSBox Staging's. `reverb_mix` and `chorus_mix` set
  how the music and each effect are mixed, in percent: `0` is the music
  dry, without the effect, `100` the effect alone, and at `50` (the
  default) both play in full; below 50 the effect fades out, above it
  the dry music does.
* `audio_output` (`--audio-output`) is what plays the sound. It is read
  at startup.
  * `auto` (the default) plays on SDL's sound device. A run with no window
    (`--hidden`, or `SDL_VIDEO_DRIVER=dummy`) takes the null output
    instead, unless `SDL_AUDIO_DRIVER` names a driver, so nothing that
    runs unseen comes out of the speakers.
  * `sdl` plays on SDL's sound device, with a window or without.
  * `null` opens no SDL sound device at all. Nothing plays, and the queue
    empties at exactly 44,100 frames a second by the host's clock.

  With no sound device to open, `auto` and `sdl` run silent on the null
  output too. `SDL_AUDIO_DRIVER=dummy` picks SDL's own dummy driver, which
  doesn't keep real time: the log warns about it, and no measurement may
  use it (see [docs/llm-debugging.md](docs/llm-debugging.md)).
* `blocksize` and `prebuffer` set how much sound waits for the host's
  sound device, and so how late it is heard: `blocksize` is the device's
  buffer in frames, `128`, `256`, `512` (the default, about 12 ms),
  `1024` or `2048`, and `prebuffer` the queue kept on top of it for a
  video frame that comes late, in milliseconds: `5`, `10`, `15`, `20`
  (the default), `25`, `30`, `40` or `50`. Smaller values bring the
  sound sooner; if it crackles, the host can't keep up with them. Only
  the rust-dos program has them: the libretro core and the browser leave
  the buffering to the frontend. When the host holds the emulator up
  long enough to run the device dry, the queue is kept 10 ms longer from
  then on, up to 60 ms more, and it comes back down by 10 ms after each
  minute without a gap.
* When the host holds the emulator up, the sound breaks up in one of two
  ways. The device runs dry and plays silence until the next sound comes:
  a gap. Or the frame after the stall brings more sound than the queue
  keeps, and the oldest of it, now too late, is dropped: a skip. The log
  has a line about them at most once a second, such as `[AUDIO] the
  sound device ran dry 1 time (2 empty checks); 35 ms of sound came too
  late and was dropped`. The sound overlay (Ctrl+Shift+A) counts both,
  with how long ago the latest was, and shows the queue at the bottom
  left of the picture, so a gap or skip you hear can be matched with
  what the host did. The emulator's own sound, in recordings and the
  debug server's audio stream, has neither: a gap or skip is the host's.
* The `MIXER` command shows the mixer and changes it at the prompt, or
  from `[autoexec]`, in DOSBox Staging's syntax:
  `MIXER [CHANNEL] COMMANDS [/NOSHOW]`. The channels are `MASTER`,
  `PCSPEAKER`, `SB`, `OPL`, `GUS`, `MIDI`, `CDAUDIO`, `DISKNOISE` and
  `LPTDAC` (DOSBox Staging's names for them work too), and the commands a
  volume (`0` to `200` percent, or decibels as `d-6`), `STEREO` or
  `REVERSE`, a crossfeed (`x0` to `x100`), and how much goes to the
  reverb and chorus (`r0` to `r100`, `c0` to `c100`, which turn them on
  if they are off). Without a channel, `x`, `r` and `c` change every
  channel; `MIXER /?` has the details. For example,
  `MIXER CDAUDIO 50 SB REVERSE /NOSHOW` or `MIXER X30 OPL 150 R50 C30`.
  The volumes and effects it sets are the settings window's, which F2
  saves.

### `[joystick]`

The game port, which programs read joysticks from.

* `joysticktype` is what is plugged in: `auto` (the default), `4axis`,
  `2axis`, `mouse` or `none` (no game port).
  * `auto` depends on the game controllers connected (Xbox or
    PlayStation style, through SDL or the browser's Gamepad API). One
    controller is both joysticks and all four buttons, two controllers
    are a joystick each, and with none nothing is plugged into the port
    (programs that find a joystick would ask to calibrate it). Many
    Windows games look for a joystick only when they start: connect the
    controller before you start them.
  * `4axis` is one controller: the left stick is joystick A and the
    right stick joystick B (a flight simulator's rudder and throttle),
    and A, B, X and Y are buttons 1 to 4.
  * `2axis` is two controllers, each a joystick with two buttons (A and
    B).
  * `mouse` makes the mouse joystick A, its buttons the fire buttons.
    The program's whole screen is the stick's travel: in the middle of
    the picture the stick is centred, at an edge it is pushed all the
    way. Where a DOS program keeps the pointer in a part of the screen,
    that part is the travel. In a game on the built-in Windows that keeps
    putting its hidden pointer back in the middle, the stick stays where
    you moved the mouse. In a DOS game that does so, the stick goes back
    to the middle with the pointer.
  * On every controller the D-pad moves the left stick while the stick
    is at rest.
* `deadzone` is how far a stick moves, in percent of its travel (0 to 90,
  default 10), before it counts, so a controller at rest reads as
  centred.
* `pad` is what the first controller is for a game without a
  [gamepad mapping](#gamepad-mappings), which always wins: `auto` (the
  default), `joystick` or `keys`.
  * `auto` is `keys` while SDL finds no keyboard, as on a handheld, and
    `joystick` otherwise. Where SDL counts a handheld's own buttons as a
    keyboard, set `keys`.
  * `joystick` makes it the game port's joystick, as `joysticktype`
    says.
  * `keys` makes it the PC's keys: the D-pad and the left stick are the
    cursor keys, B Ctrl, A Alt, Y Space and X Shift (fire and jump in
    many games), Start Enter, Select Esc, L and R Page Up and Page Down,
    L2 Tab and R2 Backspace. It is the libretro core's **Gamepad as
    keyboard** layout. A second controller stays a joystick.
  * In the libretro core, it counts while port 1's device type is
    *Automatic*, and `auto` there is keys until the game reads the
    joystick (see [its README](libretro/README.md#controls)).
  * The settings window's **Gamepad** switches it while a game runs, for
    a game that wants keys in its menus and the joystick in play. A
    Windows game that looks for a joystick only when it starts finds none
    while the controller is keys: set `joystick`, start the game, and
    switch to keys after that.
* `padmouse` (`true` or `false`, the default) makes the right stick the
  mouse while the controller is keys, faster the further it is pushed,
  with L2 and R2 its right and left buttons in place of Tab and
  Backspace, as the core's **Right stick moves the mouse** does.

### `[network]`

The IPX driver of the built-in DOS and the LAN of rust-dos instances (see
[Playing over a LAN](#playing-over-a-lan)).

* `ipx` installs the IPX driver: `auto` (the default) from the first
  `LAN HOST` or `LAN JOIN` on, `true` from the start, or `false` never.
* `ipxirq` is the IRQ its completions come in: `auto` (the default: the
  first of 11, 15, 10 and 9 that no sound card has) or 3, 4, 5, 7, 9, 10,
  11 or 15.
* `ipxframe` is how its packets go into Ethernet frames: `ethernet_ii`
  (the default), `802.3`, `802.2` or `snap`. It matters only for talking
  to the IPX protocol of a system booted on another instance.
* `ne2000` puts an NE2000 network card in the machine: `false` (the
  default) or `true`. `nicbase` is its ports (default `300`; also 240,
  260, 280, 2A0, 2C0, 320, 340 or 360), `nicirq` its IRQ (default 10;
  also 3, 4, 5, 7, 9, 11 or 15), and `macaddr` its Ethernet address:
  `auto` (the default, a new one each start) or one like
  `02:00:5E:12:34:56`. A game's own configuration can turn the card on;
  `hostaccess` keeps your computer out of its reach all the same. A save
  state doesn't: one of a machine with the card loads only where
  `ne2000=true` is set, and says so. See [Network card](#network-card).
* `hostaccess` lets programs in the machine reach this computer itself,
  by the network card and by the modem: `false` (the default) or `true`.
  See [What programs can reach](#what-programs-can-reach). It is read at
  the start, and only from [your own
  file](#your-own-configuration-file).
* `online` says where the rooms of `LAN JOIN` and `LAN LIST` without an
  address, and of the settings window's room browser, are: `false` (the
  default) on this network, where a room made in the browser is hosted in
  this instance, or `true` online, at `relay`: a `host[:port]`, by default
  `relay.rust-dos.com`, a public relay where anyone can find and make
  rooms.
* `lan` joins a room at startup, as `LAN JOIN` does: `off` (the default),
  `discover` (the first relay that answers on this network) or a relay's
  `host[:port]`.
* `lanhost` relays rooms from startup on a UDP port, and joins one there,
  as `LAN HOST` does: `off` (the default) or a port.
* `room` is the room to join (default `lobby`), and `password` the
  password to join it with, or to give it when joining makes it. The
  password is kept in the file as it is written.
* `player` is the name the others in a room see this instance's player
  by, up to 32 characters. Without one (the default) they see "Player"
  and its member number.

### `[serial]`

The serial ports COM1 to COM4 (see [Serial and modem
games](#serial-and-modem-games)). Changes take effect at the DOS prompt.

* `serial1` to `serial4` say what each port has plugged in: `off` (no
  port), `mouse` (a serial mouse, moved by the host's mouse), `modem` (a
  Hayes modem, which calls the other player in the LAN room or a host on
  the internet, and works as a null modem cable to the other player too),
  `nullmodem` (a cable to the other player in the LAN room), or `empty`
  (the port with nothing plugged in). By default COM1 has a mouse and COM2
  a modem; COM3 and COM4 are off. The ports are at the standard addresses
  3F8h, 2F8h, 3E8h and 2E8h, and the BIOS lists those from COM1 up to the
  first that is off.
* `serial1irq` to `serial4irq` are their IRQs: by default 4, 3, 4 and 3
  (COM3 shares COM1's and COM4 COM2's, as on a PC); also 5, 7, 9, 10, 11,
  12 or 15. The log says when a port's IRQ is a sound or network card's
  too.
* `uart` is the chip: `16550` (the default, with FIFOs) or `8250` (none,
  for old programs that want one).
* `mousetype` is the serial mouse: `microsoft` (the default, two
  buttons) or `logitech` (three buttons).
* `modemlisten` takes calls for the first modem on a TCP port: `off` (the
  default), a port (`2323`, on all of this computer's addresses), or an
  address and a port (`127.0.0.1:2323` takes calls from this computer
  only, `[::1]:2323` the same over IPv6). A call rings the modem; `ATA`
  answers it, or `ATS0=1` answers the first ring.
* `modemtelnet` makes the modem's TCP calls speak telnet, for BBSes:
  `off` (the default: the characters as they are, as DOSBox's modem sends
  them) or `on`. Calls to the phonebook's numbers speak telnet anyway,
  unless their entry says `raw`.

### `[phonebook]`

Numbers of your own for the modem's phonebook (see [Serial and modem
games](#serial-and-modem-games)), one per line: the number, then the
board's host and port (23 unless given), then optionally `raw` for a
plain TCP call without telnet, and a name. Dashes in numbers are only for
reading: `ATDT 5550199` dials `555-0199` too. A number here comes before
rust-dos.com's and the built-in ones. The settings window doesn't change
this section; edit it in the file.

```ini
[phonebook]
555-0199 = bbs.example.org Example Board
555-0198 = 192.0.2.7:2323 raw My other board
```

### `[printer]`

A printer on the parallel port LPT1 (378h): an Epson ESC/P 2 dot matrix
printer, as in DOSBox-X. Programs print to it through the port itself,
through the BIOS (INT 17h), or through DOS (`PRN` and `LPT1`, so `COPY
FILE.TXT PRN` and `DIR > PRN` print). Pick an Epson printer (LQ, FX or
ESC/P 2) in a program's printer setup. The printer draws text in its
typefaces, pitches and styles (bold, italic, underline, double width and
height, condensed, super- and subscript, proportional), 8- and 24-pin
bit images, and colour. Changes take effect at the DOS prompt.

A print job ends when the program has printed nothing for `timeout`
milliseconds, or when **Ctrl+Shift+F5** ejects the page. Then the page in
the printer comes out, and the job's document is finished. The on-screen
message and the log say where it went.

* `output` is where printing goes:
  * `pdf` (the default): a PDF document of each job,
    `rust-dos_print_<date>_<time>.pdf`.
  * `png`: a PNG picture of each page.
  * `printer`: the host's printer. The job becomes a PDF that goes to
    `lp` (CUPS, on Linux and macOS), or on Windows to the program that
    prints PDF files. `print_command` replaces either.
  * `file`: the bytes the program sent, as they are, in a `.prn` file:
    for a real printer that speaks the program's printer language
    (`lp -o raw`), or for a converter.
  * `none`: no printer, and no LPT1 in the BIOS.

  A DAC on LPT1 (`lpt_dac`) takes the printer's place.
* `dpi` is the pages' resolution: 360 (the default, the printer's own),
  or 60 to 720.
* `paper` is the paper's size: `letter` (the default), `a4`, `legal`, or
  `<width>x<height>` in inches (`8.5x12`).
* `multipage` puts a job's pages in one PDF document (`true`, the
  default), or each page in its own (`false`).
* `timeout` is how long a job waits for more, in milliseconds of the
  machine's time: 3000 by default. 0 waits until the page is ejected.
* `docpath` is the folder the files go in. The default is the capture
  folder (`capture_dir`).
* `fontpath` is a folder with the printer's fonts, under DOSBox-X's
  names: `roman.ttf`, `sansserif.ttf`, `courier.ttf`, `script.ttf` and
  `ocra.ttf`. Without it, or for a font it doesn't have, the host's fonts
  print: Liberation or DejaVu on Linux, and Times New Roman, Arial and
  Courier New on Windows and macOS. Without any of those, the VGA's ROM
  font prints, scaled up and smoothed. Box drawing and block characters
  are always drawn with the ROM font, so they join as on a dot matrix
  printer.
* `device` is the printer `lp` sends to (`lp -d`). The default is the
  system's default printer; `lpstat -p` lists the others.
* `print_command` prints the finished PDF in place of `lp`: a command
  line with `{file}` where the file goes, or the file goes last. For
  example `lpr -P office {file}`, or on Windows `SumatraPDF
  -print-to-default {file}` (with SumatraPDF's folder in the `PATH`).
* `open_with` opens each file written with a program, such as `xdg-open`
  or a PDF viewer.

`print_command` and `open_with` are read only from [your own
file](#your-own-configuration-file).

### `[achievements]`

[RetroAchievements](#retroachievements).

* `enabled` turns it on: `false` (the default) or `true`.
* `hardcore` is hardcore mode, for the games started from then on:
  `false` (the default) or `true`.
* `username` and `token` are the account, which the settings window's
  Achievements page fills in when you log in. The token is what the site
  gives for your password, which isn't kept.

### `[shell]`

The DOS prompt's line editor (see [the prompt](REFERENCE.md#the-prompt)).

* `autosuggest` shows the rest of the line in dark grey, from the newest
  matching line in the history or else the first name Tab would complete:
  `true` (the default) or `false`.
* `colors` colors the prompt and the line typed at it: `true` (the
  default) or `false`.
* `save_history` keeps the history in `shell_history.txt` in rust-dos's
  configuration directory (the libretro core: in its save folder), so it is there after a
  restart: `true` (the default) or `false`. A line that begins with a
  space is never kept.
* `history_size` is how many lines are kept, 1 to 100000 (1000 by
  default).
* `prompt_color`, `command_color` (built-in commands), `executable_color`
  (programs found, drive letters), `unrecognized_color` (anything else
  where a command goes), `argument_color`, `flag_color` (`/X` switches)
  and `suggestion_color` are the colors, each one of `black`, `blue`,
  `green`, `cyan`, `red`, `magenta`, `brown`, `lightgray`, `darkgray`,
  `lightblue`, `lightgreen`, `lightcyan`, `lightred`, `lightmagenta`,
  `yellow`, `white`, or `default` for the screen's own. An empty value
  is the setting's default. They are set only here; the settings window
  turns them on and off.

`PROMPT` may color itself with ANSI sequences after `$E`, as with clink:
`PROMPT $E[1;33m$P$E[0m$G` shows the directory in yellow. Codes 0
(reset), 1 and 22 (bright), 30 to 37 and 90 to 97 (text), 40 to 47 and
100 to 107 (background), and 39 and 49 (back to the default) work.

### `[vr]`

The picture on a screen in a 3D scene (see [3D scene and VR](#3d-scene-and-vr)).

* `mode`: `off` (the default), `desktop` (the scene in the window, with a
  camera to fly around) or `headset` (a VR headset through OpenXR, and the
  left eye's view in the window). It takes effect at the next start.
* `scene`: the scene, a glTF file (`.glb`, or `.gltf` with its files)
  exported from Blender, relative to the configuration file's folder.
  Empty for the built-in room. Changed in the settings window, it shows at
  once. The VR page's *Scene* lists the scenes downloaded and, when asked,
  those [rust-dos.com](https://rust-dos.com/vr/scenes.json) lists, which
  Enter downloads into `vr-scenes` in rust-dos's own directory.
* `controllers`: what a headset's controllers do: `both` (the default: the
  pointing hand is the mouse, the rest a gamepad), `pointer` or `gamepad`.
  See [VR headsets](#vr-headsets).
* `spatial_audio`: the sound comes from the screen's sides, or the scene's
  speakers, as the viewer turns and moves: `true` (the default) or `false`.
* `screen_fit`: how the picture fills the scene's screen: `auto` (the
  default: as the scene's `rustdos_screen_fit` property says, keeping the
  picture's shape without one), `fit` (keep the picture's shape, with black
  bars where the screen's shape differs) or `stretch` (cover the whole
  screen).
* `quality`: how much of the scene's lighting is worked out: `auto` (the
  default: `high`, or `medium` on a standalone headset's own graphics
  chip), `high` (soft shadows, the screen's light in twelve patches of the
  picture's colours, light bouncing around the room, and ambient occlusion
  darkening corners and gaps), `medium` (four patches, a little less soft)
  or `low` (hard shadows, the screen's light in one colour, no bounced light
  or ambient occlusion), for slow graphics chips. It takes effect at once.
* `ambient_occlusion`: the darkening of corners and gaps: `auto` (the
  default: as `quality` has it, but off on a standalone headset), `on` or
  `off`. It takes the graphics chip a pass of its own.
* `msaa`: how many samples each pixel of the scene takes, for smooth
  edges: `auto` (the default: 4, or 2 on a standalone headset), `off`, `2`
  or `4`.
* `screen_glow`: how brightly the screen lights the room, in percent of what
  the scene says, 0 to 400 (the default 100). 0 turns its light off.
* `scene_scale`: how big the scene looks in a headset, in percent, 50 to
  200 (the default 100). Above 100 the room is bigger and you smaller.
* `seat_right`, `seat_up`, `seat_forward`: where you sit in a headset from
  the scene's `spawn`, in cm, -100 to 100 (the default 0): to the right,
  higher and closer to the screen, as the spawn faces.
* `seat_turn`: how far you are turned to the left of the spawn's way, in
  degrees, -180 to 180 (the default 0).
* `resolution`: the headset's eye images, in percent of the size its
  runtime recommends, 30 to 150, or `auto` (the default): the recommended
  size, and on a standalone headset as much of it drawn, from half up, as
  the graphics chip has time for at the headset's rate (the runtime
  scales it up to fill the view). A number keeps the size it says. It takes
  effect at once.
* `foveation`: draws the edges of a headset's view coarser than where the
  eyes look, following the gaze: `auto` (the default: `medium` where Valve's
  foveation layer is installed, as on the Steam Frame), `off`, `low`,
  `medium` or `high`. It uses Valve's own layers
  (`VK_LAYER_VALVE_fdm_injection`), which reach OpenGL through Zink. It does
  nothing elsewhere. While it is on, `resolution=auto` draws all of the eye
  images. It takes effect at the next start.
* `keyboard`: shows the real keyboard (and the hands on it) through the
  scene with the headset's cameras, in a soft-edged window on the desk:
  `off` (the default), `auto` (below the screen, then where the fingers press
  keys while the hands are tracked) or `marked` (where it was marked with a
  controller from the settings window's VR page). It needs passthrough the
  program can use: OpenXR's alpha-blended environment (the Steam Frame
  running Rust-DOS itself, Varjo XR headsets) or `XR_FB_passthrough` (a
  Quest through Link). The places found and marked are kept in
  `vr-keyboard.txt` in Rust-DOS's folder. While it shows the real keyboard,
  the scene's keyboard (the one to type on with the controllers) is hidden.
  Turning it on or off starts the headset again.
* `refresh`: the headset's refresh rate in Hz, the runtime's nearest to
  it, or `auto` (the default: the runtime's own, or on a standalone headset
  the lowest from 72 Hz, for more time for each frame). Only where the
  runtime offers `XR_FB_display_refresh_rate`.
* `graphics`: how the headset's pictures get to the OpenXR runtime: `auto`
  (the default: OpenGL as the window's context allows, then Vulkan), `gl`
  (OpenGL through GLX, or WGL on Windows), `egl` (OpenGL through EGL,
  `XR_MNDX_egl_enable`, as Monado takes it) or `vulkan` (the pictures drawn
  with OpenGL and copied with Vulkan, for a runtime that takes Vulkan only).
  See [VR headsets](#vr-headsets). It takes effect at the next start.

The settings window's VR page has them all, and a **Center the view where
you sit now** button. Its Left and Right keys step the scale by 1%, the seat
by 1 cm and the turn by 1°, which take effect at once.

### `[vfx1]`

The Forte VFX1, a VR headset of 1995, for the games that support it (see
[The VFX1 headset](#the-vfx1-headset)): its card and driver in the
machine, and the headset on the desk of the 3D scene, to put on in a VR
headset.

* `enabled`: `true` puts the card in and the headset on the desk; `false`
  (the default) neither. With it, `VIPPORT` is set for games.
* `port`: the card's base port, which `VIPPORT` tells games: `260` (the
  default), `280`, `2A0` or `2C0`. The card answers at `300` too, where
  some games look for it.
* `stereo`: how each eye's picture is taken from the screen:
  * `auto` (the default): as the game tells the driver or the 3D BIOS
    (`stereo_bios`), or else, while the game reads the head tracker, VFX1
    pages on a 640x480 screen and lines on one of 400 lines; and the
    whole screen for both eyes otherwise (menus).
  * `pages`: the VFX1's own stereo, which most of its games draw: the
    left eye on the left half of a 640x480 screen and the right eye on
    the right, each page on every other line.
  * `lines`: even lines the left eye, odd lines the right, as games for
    the i-glasses! and the CyberMaxx draw (Quake's `lcd_x` too).
  * `side`: the left half of the screen the left eye.
  * `mono`: the whole screen for both eyes.
* `swap_eyes`: `true` swaps the eyes' pictures; `false` is the default.
* `view_size`: how wide the pictures look, in degrees, 20 to 110. The
  default, 36, is the VFX1's own; more fills more of the view.
* `steer`: `true` makes the head's movement between the game's frames
  larger as it draws more than 30 frames a second, for games that turn
  by it, as Descent turns the ship; `false` (the default) passes the head
  as it is.
* `stereo_bios`: `true` (the default) also answers games as the 3D BIOS
  of shutter glasses (Kasan's 3DMax, the LCDBIOS of SimulEyes and
  others: INT 10h AX=4ED0h and 4FD0h), so that the VFX1 shows what they
  draw for those, with `stereo=auto` as interlaced lines; `false` leaves
  them without one.

`enabled` and `port` take effect at the DOS prompt; the others at once.

### `[hotkeys]`

The emulator's keys: the ones that save and load states, open the
settings window, pause, run fast and the rest. The program in the
machine never gets a key that is a hotkey, so a hotkey on a key a game
uses takes that key from the game.

* `profile` picks a set of keys: `rust-dos` (the default, the keys
  [REFERENCE.md](REFERENCE.md#keyboard-shortcuts) lists), `pcsx2`,
  `duckstation`, `pcsx-redux`, `epsxe`, `retroarch`, `dosbox` or
  `86box`. [Hotkey profiles](REFERENCE.md#hotkey-profiles) has each
  one's keys. The settings window's Hotkeys page sets it too
  (*Profile*), and keeps the actions' own lines when it does.
* A line named after an action binds that action alone, over the
  profile: a key with any of `Ctrl+`, `Alt+` and `Shift+` before it,
  several such keys separated by commas, or `none` for no key.

  ```ini
  [hotkeys]
  profile=pcsx2
  save_state=F1, Ctrl+F1
  pause=none
  ```

  The keys are the letters and digits, `F1` to `F24`, `Escape`,
  `Enter`, `Tab`, `Space`, `Backspace`, `Insert`, `Delete`, `Home`,
  `End`, `PageUp`, `PageDown`, `Up`, `Down`, `Left`, `Right`, `Pause`,
  `PrintScreen`, `ScrollLock`, `Minus`, `Equals`, `LeftBracket`,
  `RightBracket`, `Semicolon`, `Apostrophe`, `Grave`, `Comma`,
  `Period`, `Slash`, `Backslash`, `Keypad0` to `Keypad9`, `KeypadPlus`,
  `KeypadMinus`, `KeypadMultiply`, `KeypadDivide`, `KeypadEnter` and
  `KeypadPeriod`. A letter is the key that types it in the host's
  keyboard layout.

The actions, with their keys in the `rust-dos` profile:

| Action | What it does | `rust-dos` |
|---|---|---|
| `settings_window` | Open or close the settings window | Ctrl+F12 |
| `save_states_page` | Open the settings window on the save states | Ctrl+F9 |
| `performance_overlay` | Show or hide the performance overlay | Ctrl+Shift+F12 |
| `sound_overlay` | Show or hide the sound overlay | Ctrl+Shift+A |
| `sound_visualizer` | Show or hide the sound visualizer | Ctrl+Shift+S |
| `manuals` | Show or hide the game's manuals | Ctrl+Shift+M |
| `hotkey_help` | Pause, and show the keys of the actions bound now | Ctrl+Shift+H |
| `save_state` | Save to the current slot | Ctrl+F1 |
| `load_state` | Load the current slot | Ctrl+F2 |
| `next_slot` | Pick the next slot | Ctrl+F3 |
| `previous_slot` | Pick the previous slot | Ctrl+Shift+F3 |
| `pause` | Pause and resume | Alt+Pause |
| `fast_forward` | Run fast while held | Alt+F12 |
| `rewind` | Go back in time while held (`rewind=true`) | Alt+F11 |
| `slower` | Slow the CPU down by a tenth | Ctrl+F11 |
| `faster` | Speed the CPU up by a tenth | Ctrl+Shift+F11 |
| `fullscreen` | Switch between the window and fullscreen | Alt+Enter |
| `mouse_capture` | Capture the mouse and let it go | Ctrl+F10 |
| `mute` | Turn the sound off and on | Ctrl+F8 |
| `volume_down` | Turn the master volume down a step of 5% | Ctrl+Shift+F7 |
| `volume_up` | Turn the master volume up a step of 5% | Ctrl+Shift+F8 |
| `screenshot` | Save a screenshot | Ctrl+F5 |
| `record_sound` | Start and stop recording the sound | Ctrl+F6 |
| `record_video` | Start and stop recording video | Ctrl+F7 |
| `record_animation` | Start and stop recording a GIF | PrintScreen, with any modifiers |
| `swap_disk` | Put the next disc or floppy in, or pick one ([more](#changing-discs)) | Ctrl+F4 |
| `copy_text` | Copy the selected text or the text screen | Ctrl+Shift+C |
| `paste_text` | Type the clipboard's text | Ctrl+Shift+V |
| `printer_eject` | Eject the printer's page | Ctrl+Shift+F5 |
| `degauss` | Degauss the monitor | Ctrl+Shift+D |
| `recenter_view` | In the 3D scene, take the camera back to the start | Ctrl+Shift+Home, with Alt too |

* A key is an action's with the modifiers it was bound with, and no
  others: `Ctrl+F1` isn't pressed by Ctrl+Alt+F1, which AltGr can
  arrive as. Shift is the exception for keys bound with Ctrl or Alt: if
  the key has no action of its own with Shift, it does what it does
  without Shift, so Ctrl+Shift+F1 saves as Ctrl+F1 does. `F1` alone
  isn't pressed by Shift+F1.
* `fast_forward` and `rewind` end when their key comes up, whatever the
  modifiers are by then. Rewind's end pauses the game until the next
  key, click or gamepad button; in that pause Left and Right step back
  and forward a state.
* `hotkey_help` pauses the machine, as `pause` does, and lists each
  action's keys as bound now, with the profile and these lines. A key, a
  click or a gamepad button closes the list and resumes, and doesn't
  reach the program or do its action; Ctrl, Alt and Shift alone don't
  close it. Opened while `pause` has the machine paused, or in the pause
  after rewinding, closing it leaves the machine in that pause.
* One key does one thing. A line that binds a key the profile gives
  another action takes it from that action. Of two lines that bind one
  key, the action listed first above keeps it. A key without Ctrl or Alt
  that types (a letter, a digit, Space, Enter, Tab, Backspace, a keypad
  key) can be bound, but programs can't type it then. Rust-DOS says
  each of these in a warning at start.
* While the settings window is open, a key without Ctrl or Alt goes to
  the window when its action does nothing there (the save states, the
  speed, fullscreen) or the window has a use for the key (F1, F2, F10,
  Enter, Escape, the arrows and the like). The settings window's own key
  closes it whatever the key is, so `retroarch`'s F1 closes the window
  as RetroArch's closes its menu.
* A [game profile](#game-profiles) may have a `[hotkeys]` section too.
  Its lines are read after the configuration's, so its `profile` replaces
  the configuration's, and the configuration's own action lines still
  apply over it unless the game's lines bind those actions again.
  `CONFIG -SET` doesn't reach these settings: DOSBox keeps its keys in
  its mapper file, not in its configuration.
* These keys stay as they are: Ctrl+Alt pressed and released alone
  (mouse capture), Ctrl+Shift with the mouse, Q and E in the 3D scene
  (its camera), the right mouse button held still (`mouse_menu_hold`), a
  gamepad's Select and Start held (`pad_menu_hold`), and its Select and R
  held (`pad_keyboard_hold`).
* A custom profile, saved from the settings window's Hotkeys page, is
  a file in the `hotkeys` folder of the per-user configuration directory
  (`%APPDATA%\rust-dos\hotkeys` on Windows, `~/.config/rust-dos/hotkeys`
  on Linux): `<name>.conf`, which holds the `profile` line and a line for
  every action, as `[hotkeys]` has them. Loading one from *Profile* sets
  `profile` to its line, and gives the actions whose keys differ from
  that profile's lines of their own; the configuration file never names
  the custom profile, so it works on a machine without the file. A line
  left out of the file leaves its action the profile's keys.
* The [libretro core](libretro/README.md) doesn't read `[hotkeys]`: the
  frontend has the hotkeys for save states, fast forward, rewind,
  pause and screenshots, set in the frontend, and the core keeps its
  Ctrl+F12, Ctrl+F4 and Ctrl+Shift+M. The browser version keeps its keys
  too.

### `[drives]`

Each line is `LETTER = PATH [more images] [floppy|hdd|cdrom] [-label NAME] [-ro] [-chs C,H,S] [-boot] [-overlay DIR] [-inplace] [-pregap auto|zeros|unreadable]`,
the options as `MOUNT` takes them. `-pregap` says how a CD's first pregap
reads where its image doesn't keep it, as `cd_pregap` does for every CD
drive (see [CD images](#cd-images)). `-boot` boots the disk image when
Rust-DOS starts (see [Booting at startup](#booting-at-startup)). A drive
number 0 to 3 instead of the letter gives the BIOS a disk image without a
DOS drive (see [Booting a disk image](#booting-a-disk-image)).

* PATH is a directory, or a disk or CD image (see [Mounting drives](#mounting-drives)).
* Relative paths are relative to the configuration file, and `~` is your
  home directory. Quote paths that contain spaces.
* `C=` with nothing after it leaves C: empty, and DOS starts on Z:. The
  box above the first prompt says so. The settings window saves that line
  when C: is empty. In 1.11.0 and earlier it gave a warning, and C: was
  the current folder. In a game profile it does nothing but give a
  warning.
* `-d/--dir` overrides C:, with a folder or a disk image. Without
  either, C: is the current working directory. A C: from either that is
  neither a folder nor a file stops Rust-DOS before its window opens,
  and nothing is created. The error shows the path as Rust-DOS got it,
  between quotes, and which of its folders are there; started from
  Explorer or a shortcut, with no console, Rust-DOS shows it in a
  message box. The box above the first DOS prompt names the folder or
  image that C: is.
* Every other drive of `[drives]` that can't be set up stops the start
  in the same way: a folder or image that isn't there (the error names
  the line to change), or one that can't be mounted, such as a damaged
  image. A game profile's drive that can't be set up ends the game's
  start, from `--game`, the Games page, a dropped game or the libretro
  core: the drives and settings go back as they were, and the error
  shows on the screen, in the libretro core as its frontend's message.
  In 1.10.1 and earlier, such a drive gave only a `[CONFIG] Warning`
  line in the log, and the machine started without it: a game whose CD
  image path was wrong ended at once, with no word on the screen.
* On Windows a path may end in a backslash before its closing quote, as
  in `-d "D:\games\doom\" --no-config`: where Windows' rules would read
  `\"` as a quote inside the path and swallow the options after it,
  Rust-DOS reads the command line again. A path can't hold a quote, so
  in the value of an option that takes a host path (`-d`, `--config`,
  `--log` and the others, and the paths that `run`, `report`, `commit`,
  `unpack` and `lock` take), backslashes are plain characters and `\"`
  ends the path. Every other argument keeps Windows' rules, so in
  `-d "C:\dir\" run PROG "say \"hi\""` the program gets `say "hi"`,
  unless they would end it in the same way, with a quote right after a
  character and before a blank or the end, as `run DIR "C:\"` would:
  that argument is read as a path too, and DIR gets `C:\`. A command
  line with no path of that kind is read by Windows' rules alone.

### `[autoexec]`

Commands that run at the DOS prompt on startup, before
`C:\AUTOEXEC.BAT`, as a [batch file](REFERENCE.md#batch-files). A
program started here delays the following lines until it exits. The
settings window's Emulator page edits them.

A reboot runs them again, with `C:\AUTOEXEC.BAT`. Ctrl+Alt+Del reboots, as
does a program that resets the machine (through the keyboard controller,
port 92h or CF9h, INT 19h or a jump to the reset vector). Memory, the
devices and the resident programs start over, and the screen is cleared.

### `[launch]`

The game's program and its installer, from which rust-dos writes the
commands that install the game the first time and start it every time.
This is the way to start a game installed from its CD:

```ini
[game]
name=Enemy Infestation
windows=builtin

[drives]
C=~/game-files/enemy-infestation/installed
D=~/game-files/enemy-infestation/disc.iso cdrom

[launch]
game=C:\Program Files\Enemy Infestation\EI.EXE
installer=D:\SETUP.EXE
```

runs these commands, after the `[autoexec]` lines:

```
D:
CD \
IF NOT EXIST "C:\PROGRAM FILES\ENEMY INFESTATION\EI.EXE" SETUP.EXE
C:
CD "\PROGRAM FILES\ENEMY INFESTATION"
EI.EXE
```

| Setting | What it does |
|---|---|
| `game` | The program that starts the game, a full DOS path (below). The commands change to its drive and folder and run it, with `CALL` when it is a batch file or has no extension, so that `EXIT` still runs after it. With `installer` or `patch`, it needs its extension, as the commands look for that file. Leave it empty while you don't know where the installer puts the game ([below](#before-the-game-is-installed)). |
| `folder` | The folder that is current while the game runs, a full DOS path (below). `game` says which program to start; `folder` says where the game looks for its files, as a DOS program opens a file by its name alone (`PREH.SQZ`) and DOS looks for that name in the current folder, not in the folder the program is in. Without `folder`, the commands make `game`'s own folder the current one, which is right for most games. With it, they make `folder` the current one and start `game` by its full path from there. Only a game whose program is in one folder and whose files are in another needs it (example below). |
| `installer` | The program that installs it, a full DOS path (below), run from its own folder when `game` isn't there, with `CALL` when it is a batch file or has no extension, so that the game starts after it. Without it, the game is only started. |
| `installer_args` | What follows the installer on its command line, such as `/S`. |
| `patch` | A program that patches the game, a full DOS path (below) with its extension (`.EXE`, `.COM` or `.BAT`), and its arguments after a space. Each patch runs once, after the installer and before the game ([below](#patches)). Write one line for each patch, in the order they have to run. |
| `args` | What follows the game's program on its command line. |
| `exit` | `true` closes rust-dos when the game ends (`EXIT`). The default is `false`. |

These paths are paths inside the emulated machine, as a program running
in it sees them, and not paths on your computer. A full DOS path starts
with a drive letter that `[drives]` gives the emulated machine and goes
down from that drive's root. With `C=~/game-files/prehistorik` in
`[drives]`, `C:\PREH` is the folder `~/game-files/prehistorik/PREH`
on your computer, and `C:\CDRUN.COM` the file
`~/game-files/prehistorik/CDRUN.COM`. Write `C:\PREH`, not the folder's
place on your computer: on Windows, `D:\Games\Prehistorik\PREH` would
be read as a folder on the emulated machine's drive D:. A path from the
current folder, such as `PREH` or `..\CDRUN.COM`, is an error: write
where it is from the drive's root.

Write the paths by the long names the setup shows, spaces included: the
commands put a path with a space in double quotes, as COMMAND.COM in Windows
95 and 98 reads them. Short names (`PROGRA~1` for `Program Files`, as `DIR`
at the prompt shows them) are accepted too, alone or mixed with long ones in
one path, and a path without a space makes its commands without quotes,
unless the program has the name of a built-in command (`EDIT.COM`): the
quotes then start the program and not the command. A name that holds `+`,
`,`, `;`, `=`, `[` or `]` has to be written as its short name. Keep
`[autoexec]` for what has to happen before, such as `SET` lines or a
`MOUNT`, and write the whole of `[autoexec]` yourself for a game that starts
in another way (from its CD's menu program, or with a batch file that picks
its options). A Windows setup run from the CD needs no `SET` line there: it
gets TMP and TEMP naming `C:\WINDOWS\TEMP` ([a profile to start
from](#a-profile-to-start-from)). The settings window's Emulator page edits
only the `[autoexec]` lines; the `[launch]` ones stay as they are in the
file. A `[launch]` that names neither `game` nor `installer`, or a path that
isn't a full DOS path, names a folder in `game`, `installer` or `patch`, or
holds a character such as `+`, `;` or `>`, is an error that says what to
write instead: rust-dos doesn't start with it, nor launch a game whose
profile has it.

Some games keep their program in one folder and their files in another.
The GOG release of Prehistorik has its program, `CDRUN.COM`, in `C:\`,
and its files, `PREH.SQZ` among them, in `C:\PREH`. Its own batch file
starts it with `CD PREH` and then `..\CDRUN PREH.SQZ`, so that `C:\PREH`
is the current folder and the game finds its files. Started from `C:\`,
the game can't open `PREH.SQZ` and stops. `game` names the program and
`folder` the folder that has to be current:

```ini
[launch]
game=C:\CDRUN.COM
folder=C:\PREH
args=PREH.SQZ
exit=true
```

runs these commands:

```
C:
CD \PREH
C:\CDRUN.COM PREH.SQZ
EXIT
```

#### Before the game is installed

Until the installer has run, you may not know the game's folder or its
program's name. Leave `game` empty then, or leave its line out:

```ini
[launch]
game=
installer=D:\SETUP.EXE
```

Each start runs the installer, and then stays at the prompt, also with
`exit=true`. Once the game is installed, put its program in `game`. In a
[game profile](#game-profiles) the settings window does that for you:
when the installer has ended, it lists the programs on the game's C:, and
writes the one you pick into `game`, as for [a profile that only runs the
installer](#making-a-games-configuration). Until you pick one, Enter on
the game on the Games page shows that list again, where **I** runs the
installer. The libretro core has no such list: write `game` in the file
yourself.

`patch` lines run at the first start with a `game`, before the game, as
rust-dos keeps the list of the patches it has run in the game's folder.

#### Patches

To have a game patched before you first play it, put the patches in a
folder of their own, mount it as a drive and name them in `patch` lines:

```ini
[drives]
C=~/game-files/the-game/installed
D=~/game-files/the-game/disc.iso cdrom
E=~/game-files/the-game/patches -ro

[launch]
installer=D:\SETUP.EXE
installer_args=/S
patch=E:\PATCH1.EXE
patch=E:\PATCH2.EXE /S
game=C:\Program Files\The Game\GAME.EXE
```

The first start runs the setup, then `PATCH1.EXE`, then `PATCH2.EXE /S`,
then the game. Later starts run only the game. A patch you add to a game
that is installed already runs at the next start.

- **How rust-dos knows.** It lists the patches it has started in
  `RDPATCH.TXT`, in the folder of the game's program. `EDIT RDPATCH.TXT` at
  the prompt there shows it and changes it. rust-dos knows a patch by its
  `patch` line: a newer patch that you put in the place of the old one,
  under the same name, doesn't run until you delete the line in
  `RDPATCH.TXT`, and a `patch` line whose arguments you change runs again.
- **To run a patch again**, for example one you cancelled by mistake, delete
  its line in `RDPATCH.TXT`. rust-dos can't see whether a patch did its
  work, so it doesn't start one a second time by itself. To run all of them
  again, delete the file.
- **If the setup was cancelled**, so `game` isn't there, no patch runs.
  Neither does one before the setup has put `game` there, so `game` can't be
  a program that only a patch adds.
- **If you install the game again** after its program was deleted, its
  patches run again.
- **If a patch's file is missing or can't be loaded**, rust-dos says so and
  starts the game without it. The patch runs at the first start that finds
  and loads its file.
- **A patch that has to run in the game's folder**, as many for DOS games
  do, one that is only files to copy, or one whose command has a `<`, `>` or
  `|`, needs a small batch file beside it. Name that in `patch`. For a game
  in `C:\GAME`, this `E:\APPLY.BAT` does it:

  ```
  COPY E:\PATCH.* C:\GAME
  C:
  CD \GAME
  PATCH
  ```

A path may hold spaces: it ends at the first `.EXE`, `.COM` or `.BAT` with a
space after it. Put the path in double quotes if a folder in it is named
like that. In the emulated machine, the patches are run by the command
`PATCHONCE` (`PATCHONCE /?` explains it).

## Game profiles

A profile lives in the `games` folder beside the active configuration,
in the [portable data folder](#portable-mode) or in the browser's
storage. It gives the game's name in `[game]`, mounts the drives it
needs and starts the game. Its settings go over those of the base, the
configuration file Rust-DOS started with (usually `rust-dos.conf`). A
setting the profile doesn't list keeps the base's value, so a profile
needs only what the game changes, and most are short. If one doesn't
start its game, see [what to
check](TUTORIALS.md#a-profile-looks-almost-empty-or-doesnt-start-the-game).

The game's folder and disc images stay where you keep them. The
profile's `[drives]` names them by path. For example,
`rust-dos --game keen4` starts the following profile. See
[where the files go](TUTORIALS.md#where-the-files-go) for a whole layout.

```ini
[game]
name=Commander Keen 4

[emulator]
cycles=10000

[drives]
C=~/game-files/commander-keen-4/installed

[autoexec]
C:
KEEN4E
```

A game set up for DOSBox becomes a profile with its **Import** row, or
`--import PATH` at startup (which also launches it): a GOG install's folder
(its `goggame-*.info` says how GOG runs DOSBox), a folder with DOSBox
configuration files (GOG's older `dosboxGame.conf` and
`dosboxGame_single.conf`), or one such file. GOG Galaxy's install script
copies the DOSBox configuration files from `gog-support\<product id>\app`
into the install's folder; an install downloaded with gogdl (the
downloader Heroic uses) leaves them there, and a file the install's
folder lacks is read from there. The profile gets the CPU, memory, video,
sound, joystick and keyboard settings the configuration has, the drives
its `[autoexec]` mounts (CD images included), and its commands but EXIT;
what doesn't come across goes to the log. DOSBox's `cycles=max`, with or
without a share of the host and a limit, becomes `cycles=auto`, as does
DOSBox Staging's `cpu_cycles=max`. eXoDOS sets DOSBox's `max`, as many
cycles as the host can run, for many games. rust-dos's `auto` finds the
speed a game needs from its frames, and its `max` runs code in either mode
as fast as the host can, often several times a 486's speed, too fast for
games that time their loop by the timer. A fixed speed, and `auto` with a
real-mode speed, stay as they are. DOSBox Staging's `cpu_cycles` and
`cpu_cycles_protected` become `cycles` (a real-mode speed with a faster
protected mode is `auto` with that speed), `CONFIG -SET` lines become the
profile's settings, and `LOADFIX` runs the program it names (programs load
above 64 KB anyway). A value rust-dos can't have, such as a Sound Blaster
on IRQ 4, is left out for the default. A configuration that mounts no C:
gets its own folder as C:, and paths it doesn't find from its folder are
looked for in the folders up to four levels above, as collections such as
eXoDOS run DOSBox from their root.
[Packages](GAME-PACKAGES.md#packages-made-for-dosbox) made for DOSBox are
imported the same way. A GOG install whose launcher starts a Windows
program instead of DOSBox becomes a profile for the [built-in
Windows](#windows-games): its folder is C:, and the commands change to the
task's working folder and run the program by its DOS names, with its
arguments.

Importing a Rust-DOS profile (a `.conf` with a `[game]` or `[drives]`
section and none of DOSBox's) copies every section and its companion
`.reg` and `.meta` files into the games folder. The copy gets its own
`uuid`. Paths to drives, manuals, linked launchers and achievement
archives are adjusted to point to the same files. In portable mode,
paths on the same volume are relative to the copy.

The settings window's **Games** page lists the profiles. Enter launches a
game at the DOS prompt: its settings apply on top of the configuration's,
its drives are mounted, and its commands run. When they have run and the
program they started has returned to the prompt, the settings and drives
(those its commands changed too) are back as they were, and a line above
the prompt says the game has ended. A program that quits at once (a
Windows that won't start, say) ends the game too, which is why its
drives are gone at the prompt after it. A game whose commands start no
program stays, with its drives, until another is launched.

**Ins** makes a profile from the settings that differ from the base,
the drives mounted since, the game's name, its directory and its start
command. It also records C:, the drive the directory is on and the CD
drives as they are mounted now, even when they came from `-d`, a folder
dropped on the program, the base's `[drives]` or an F2 save, so the
game starts whatever the base mounts later. A directory without a
letter is on the drive at the prompt, which the profile's commands
change to. With a separate portable launcher the profile records all
the launcher's mounted drives and a link to its settings. While a
profile runs, F2 saves changes to that profile.
`--game NAME` launches a game at startup, by its file name (`keen4`) or
its name, and so does `?game=NAME` in the browser.

`year`, `publisher` and `notes` in `[game]` describe the game for
[almanac.rust-dos.com](#emulator): its reports carry them, the year and
publisher filling in what the almanac doesn't know of the game, and the
notes (one line, how it plays and what it needs) showing with the report.
A report also names the [game fixes](#game-fixes) that applied in the run,
which the almanac shows with it; a report sent with `rust-dos report`, which
runs no game, names none. The almanac never hands fixes back as settings:
you get the fixes your own Rust-DOS has, as your `game_fixes` setting
allows.
**Ins** asks for them, and the report dialog keeps what you type there in
the profile of the game playing. `uuid` is the profile's own, which new and
imported profiles get and an older one gets with its first report: a report
sent with it replaces the one sent with it on the same game before, instead
of adding another, and a profile that runs several games (a Windows 98
image, say) keeps a report on each. The games and versions its reports added
can be corrected with it on the almanac's site (their platform, files and
name, say), until a moderator edits them. Keep it to yourself, as anyone
with it can replace your reports; a package's own `uuid` is never copied
into the profiles made from it, each of which gets its own.

```ini
[game]
name=Commander Keen 4
year=1991
publisher=Apogee
notes=Smooth at cycles=10000; the Sound Blaster needs EMS off
uuid=0f8fad5b-d9cb-469f-a165-70867728950e
```

### A profile with every setting

To give a game a copy of your whole configuration, so that later changes
to those settings in the base don't reach it:

1. With no profile running, press **F2** in the settings window. It
   adds a line to your `rust-dos.conf` for each setting that has none or
   only a commented one, as the copy has only what the file sets. A
   path or a name that isn't set gets no line, and the profile follows
   the base for it.
2. On the **Games** page, choose **+ Import** and pick your
   `rust-dos.conf`. It needs a `[drives]` or `[game]` section, which
   marks it as Rust-DOS's own. Every section is copied into a new
   profile in the `games` folder.
3. Open the new file in a text editor. Set the game's `name=` in
   `[game]`, and put the commands that start the game in `[autoexec]`,
   in place of the startup commands copied from the base. A profile
   without commands doesn't start.
4. In the same file, delete `username` and `token` from `[achievements]`
   and `password` from `[network]`, if they are there. The game then
   takes them from the base, also after you log in again, and you can
   share the profile without giving away your login.

The copy doesn't have `overlay=true` unless you add it to `[game]`.

### Keeping the game's files unchanged

A profile with `overlay=true` in `[game]` keeps the game's files as they
were installed. New profiles have it, and so do those imported from a
GOG game or a DOSBox setup. Those of packages and archives have it
unless the package's own configuration says otherwise. An imported
Rust-DOS profile has it only if the original does. What the game writes
on its own drives (the host directories and disk images in its
`[drives]`, but not CD-ROMs or `-ro` drives) goes to
`saves/<profile>/<drive letter>` beside the `games` folder instead:
saved games, setup changes, patches. Files the game deletes are hidden,
and listed in that folder's `.rust-dos-deleted`. That folder holds
everything the game changed, so it is the one to back up or sync, and
**R** on the Games page deletes it, taking the game back to how it was
installed. A drive with its own `-overlay` keeps it. In the libretro
core, `saves` is in the core's folder in the frontend's save directory.

### Windows games

A Windows 95 or 98 game, or a Windows 3.1 program, runs in one of two
Windows. `windows=` in the profile's `[game]` picks which:

| | `windows=builtin` | `windows=image` |
|---|---|---|
| What runs the game | rust-dos's own Windows: the system DLLs are written into the emulator, and the game starts from the DOS prompt | A real Windows 95 or 98, installed on a disk image that the profile's `[autoexec]` boots |
| What you need besides the game | Nothing | A Windows CD, and the time to install Windows and its drivers on an image ([docs/win9x-howto.md](docs/win9x-howto.md)) |
| What it runs | Games that use what the built-in DLLs have: GDI, DirectDraw, DirectSound, DirectInput, DirectPlay and DirectMusic of DirectX 3 to 6, Direct3D 5, 6 and 8, OpenGL and Glide 2 and 3 | What ran on that Windows with its drivers |
| When to use it | The recommended way, for Windows 3.1 programs too | A game that needs a real Windows driver, or a part of Windows the built-in one doesn't have |

Start with `windows=builtin`. If the game doesn't run there, see
[when a game doesn't run](#when-a-game-doesnt-run), and please
[open an issue](https://github.com/dividebysandwich/rust-dos/issues)
that names the game, so the built-in Windows can learn to run it. Until
then, run it in an image.

`windows=builtin` turns [`builtin_windows`](#emulator) on while the game
plays, and back when it ends: to the configuration's value, or in the
browser to the value before the game. A profile that has its own
`builtin_windows=false`, as the settings window writes there when "Built-in
Windows" is turned off and saved while the game plays, keeps it off and gets
a warning. With `windows=image` the profile gets a warning when its
`[autoexec]` boots nothing (see
[an operating system](GAME-PACKAGES.md#an-operating-system)). A GOG install
whose launcher starts a Windows program gets a `windows=builtin` profile
when it is [imported](#game-profiles). The rest of this section is about the
built-in Windows, and [docs/builtin-windows.md](docs/builtin-windows.md)
says what in it differs from Windows 98.

#### A profile to start from

Once the game is [installed](#getting-the-game-installed), a profile
like this one runs it:

```ini
[game]
name=Enemy Infestation
windows=builtin

[emulator]
machine=svga_voodoo3
cpu=pentium_ii
windows_version=98se

[drives]
C=~/game-files/enemy-infestation/installed
D=~/game-files/enemy-infestation/disc.iso cdrom

[launch]
game=C:\Program Files\Enemy Infestation\EI.EXE
```

The settings in `[emulator]` are the ones a Windows game cares about.
Their defaults suit DOS games, so set them in every Windows game's
profile:

| Setting | Set it to | Why |
|---|---|---|
| `machine` | `svga_voodoo3` | Direct3D, OpenGL and Glide games draw on an emulated 3dfx card. The Voodoo3 has 2D and 3D on one card, so 3D shows in a window too. Of the 3dfx cards, it and the Banshee are the ones Direct3D 8 runs on and OpenGL draws on in a window: on a Voodoo2 add-on card OpenGL draws full screen, and a Voodoo Graphics has none. [docs/3dfx.md](docs/3dfx.md) has the other cards. `GLIDE2X.DLL` and `GLIDE3X.DLL` are there only with a 3dfx card. GDI and DirectDraw games run on it too. A game made for a GeForce-class card, which asks for more than a Voodoo3 has (32-bit color, large textures, hardware transform and lighting), takes `svga_toadforce` ([ToadForce](#toadforce)) |
| `cpu` | `pentium_ii` | The default 486 has no time stamp counter (RDTSC) or MMX, which many games of the time use: such a game stops with an invalid opcode. The Pentium II has both. With `svga_toadforce` the machine has a Pentium III without the line |
| `memsize` | leave it out, or `128` for a 3D game from 1998 on | Without it a Pentium II has 64 MB, which most Windows 98 games asked for, and so has any processor in a profile with `windows=builtin`. The game's heaps and its DirectDraw surfaces come out of it, and it is what the game is told the machine has |
| `windows_version` | `98se` | The setups and games tested with the built-in Windows were tested under Windows 98 SE. Under the default, `95`, a program that imports a function Windows 98 added doesn't start, and its message names this setting |
| `windows_color_depth` | `8` only for a game that says it needs 256 colours, `16` for one that says it needs 16 bits, `32` for one that says it needs True Color | The default desktop has the card's own depth (16 bits on a Voodoo3, 32 on an S3 Trio, 24 on a ViRGE). A windowed game that wants a True Color desktop needs `32` on a Voodoo3, and one whose windowed DirectDraw surfaces take only 16 bits needs `16` on a card whose desktop is deeper. A GDI game that draws with a palette needs `8`. A game that checks the desktop's depth before it sets its own mode, such as Moto Racer, needs `16` on a card whose desktop is deeper. Other DirectDraw games set their own mode and don't need it, except on a Voodoo2 add-on card: a game that sets its mode there leaves the 2D card's desktop as it was, and Omikron's movies, which take their format from that desktop, then need `16` ([docs/compatibility.md](docs/compatibility.md#windows-games-on-the-built-in-windows)) |
| `windows_resolution` | leave it out, or `800x600` or `1024x768` for a game that says it needs that screen resolution | The desktop is 800x600 under every version, which holds a 640x480 window with its frame. A game that checks for 800x600, such as Fields of Fire, keeps it with `800x600` over a `640x480` the configuration file may have. A game that has to fill the screen at 640x480 needs `640x480` ([docs/compatibility.md](docs/compatibility.md#windows-games-on-the-built-in-windows) names those). Games that set their own mode with DirectDraw don't need it |
| `cycles` | leave it at `auto` | The game's timers follow the emulated clock, and `auto` finds the speed its frames need |

`[launch]` takes the long names the setup shows ([`[launch]`](#launch)).
Lines written in `[autoexec]` run in the built-in DOS as a batch file's
do: put a path with a space in double quotes
(`CD "\Program Files\Game"`), or write its 8.3 name (`PROGRA~1` for
`Program Files`, as `DIR` at the prompt shows it). Windows programs get
TMP and TEMP naming `C:\WINDOWS\TEMP`, as Windows 98's own DOS sets
them. A `SET` line there changes only the variable it names, and
GetTempPathA, which most programs ask for the folder, reads TMP first:
to move the temporary folder, set both, to a folder on a drive that can
be written.

#### Getting the game installed

A digital release, such as GOG's, is installed already: import it, or
[copy its folder](#copying-an-installed-game). Most games on CD have to
be installed before they run. Try these in order:

| Way | Use it when | Registry keys |
|---|---|---|
| [Run the setup](#running-the-setup-on-first-start) the first time the game starts | The setup is InstallShield 5, InstallShield 3 with `_INST32I.EX_` beside `SETUP.EXE`, or Wise | The setup writes them |
| [Unpack the installer](#unpacking-the-installer) with an `[install]` section | The setup doesn't run, and the CD has InstallShield cabinets (`data1.hdr`, or a `data1.cab` that holds the header) or an InstallShield 3 archive (`_SETUP.1`) | From a [`.reg` file](#registry-keys) |
| [Copy an installed game](#copying-an-installed-game) | Anything else, whatever the installer. GOG and other digital releases run this way | From a [`.reg` file](#registry-keys) |

#### Running the setup on first start

Name the setup in [`[launch]`](#launch)'s `installer=`, so it runs only
while the game's program isn't there yet. The game starts once the
setup has ended:

```ini
[game]
name=Enemy Infestation
windows=builtin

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

The setup asks its questions as it would on Windows, and writes its
files, registry keys and shortcuts on the game's drives. With
`overlay=true` they go to the saves folder, so **R** on the Games page
takes the install away and the next start runs the setup again. When
it offers DirectX, QuickTime, a media player or other runtimes,
[runtimes a setup offers](docs/builtin-windows.md#runtimes-a-setup-offers)
says which to install.

The settings of [the profile above](#a-profile-to-start-from) apply to
the setup as well as the game. The games whose setups are known to run
are in
[docs/compatibility.md](docs/compatibility.md#windows-games-on-the-built-in-windows),
and [docs/builtin-windows.md](docs/builtin-windows.md#how-an-install-differs)
says how an install differs from one on Windows 98. When the setup of a
game on more than one CD asks for the next disc, Ctrl+F4 puts it in
([Changing discs](#changing-discs)). `game=` names the program in the
folder the setup offers, by its long names.

InstallShield's `SETUP.EXE` is a 16-bit launcher for a 32-bit engine.
When you start it and `_INST32I.EX_` is beside it, the built-in Windows
doesn't run it: it unpacks the engine from that archive into `TEMP`, and
starts it with the command line the launcher gives it on Windows 98 SE.
Any other Windows 3.1 setup program runs itself, even beside
`_INST32I.EX_`.

If the setup doesn't run, look in [the log](REFERENCE.md#log-file):

- **`SETUP.EXE` says it needs Windows:** the built-in Windows didn't
  start it. Check that the profile has `windows=builtin` and doesn't
  load EMM386. A `[W32]` line that ends with `its DOS stub runs` gives
  the reason. A 16-bit program for OS/2, or one the built-in Windows
  can't read, has no such line: unpack the installer or copy an
  installed game instead.
- **A `[W32] ... is InstallShield's setup launcher: its engine runs`
  line, and then the engine ends without a window**, or with a message
  naming a function the built-in DLLs don't have: the engine can't run
  yet. Unpack the installer or copy an installed game instead.
- **A `[W32] ... is a Windows 3.1 program` line for the setup, and then
  it ends early or with a message:** see
  [when a game doesn't run](#when-a-game-doesnt-run). If nothing there
  helps, unpack the installer or copy an installed game instead.

#### A setup typed at the prompt

A setup started at the DOS prompt, with the built-in Windows on, ends back
at the prompt. The shortcuts it makes, in a Windows 3.1 Program Manager
group or the Windows 95 Start Menu, are where the game is: *Installed in
Windows* on the settings window's Games page lists them, by group, each with
its icon; shortcuts in the Start Menu's Programs folder itself are in a
group named Programs. After such a setup ends, the window opens there by
itself (turn that off with [`open_games_after_setup`](#emulator)). `WIN`
typed at the prompt opens it any time, and `WIN PROGRAM` runs the program,
in a batch file too, such as the one Hell Cab's installer makes. `WIN`
alone in a batch file, and `WIN` and `PROGMAN` with the built-in Windows
off, are unknown commands, unless a real `WIN.COM` or `PROGMAN.EXE` is
there.

- **Enter** starts the program, as its shortcut does, with the built-in
  Windows on. A shortcut to a PIF starts the DOS program the PIF names,
  in its folder. A shortcut to a document, such as a README, isn't
  started, nor is a program at a path a [`[launch]`](#launch) can't
  take, such as one with a `[` in a long name.
- **A** (or **Ins**) adds it to the games: a profile with
  `windows=builtin`, the drives it was installed on (C: and the CD; in
  the libretro core and the web page, the content's or the page's) and
  its shortcut as [`[launch]`](#launch). After the setup the window
  offers this for the programs it installed, the setup's own shortcuts
  last; **Esc** makes none. A game that starts the same program, with
  the same drives, is selected instead of a second one made, and the
  configuration file isn't changed. Without a configuration file
  (`--no-config`) no profile can be made, and none is offered.
- A setup run while a game profile plays, with its changes going to the
  game's saves (`overlay=true`), installs into that game: it isn't made
  a second profile, as resetting the game would take it away.

The desktop program remembers each install's group and drives in
`installed`, beside the active file or in the portable data folder.
It keeps each shortcut's icon in `installed/icons`, so the list shows
the install even when C: is another folder and the CD isn't in. To use
a different launcher's settings or drives, add the program to the games
(**A**) and launch its profile. The profile mounts its drives and gives
them back afterwards. An install on a disk image appears only while
that image is C:. A deterministic run (`--deterministic`) neither opens
the window after a setup nor remembers the install.

#### Installing from a file

*+ Install a game from an installer file* on the Games page installs a
game that comes with no CD, from a `.EXE`, `.COM` or `.BAT` file on your
computer. It asks for the game's name and an empty folder to install
into, makes the profile and that folder, and runs the installer. Once
that has ended, it asks which of the programs installed starts the game.
The profile has:

- the folder to install into as C:, without `overlay=true`, so the game
  and its saves are in that folder, and **R** on the Games page leaves
  them there;
- the installer's folder as D:, with what is written there kept in
  `saves/ID/D` (`-overlay`), so the installer stays as it was. The game
  doesn't start when that folder is gone: remove the `D=` line and
  `[launch]`'s `installer=` before you delete it, and check that the
  `C=` line names a folder outside it. The window offers one beside it
  where it can: at the top of a drive or in your home folder, for
  example, it offers one inside;
- for a Windows installer, a Voodoo3, a Pentium II with 128 MB and the
  built-in Windows 98 SE. A DOS game keeps the settings of your
  configuration.

#### Unpacking the installer

An `[install]` section unpacks the game from its installer's archives
onto its drives the first time it starts, without running the setup. It
reads InstallShield 5 and 6 cabinet sets (by their `data1.hdr`, or a
`data1.cab` that holds the header) and InstallShield 3 archives
(`_SETUP.1`, a `.Z` file):

```ini
[install]
from=D:\SETUP\DATA1.HDR
to=C:\ONI
group=Files (Program)
group=Files (Data)|GameDataFolder
```

| Key | What it does |
|---|---|
| `from=` | The cabinet set's header or the InstallShield 3 archive, by its DOS path. Each `from=` starts a step of its own, and the lines after it belong to that step |
| `to=` | The folder the files go in, with its drive |
| `group=NAME` | Unpack the cabinet's file group `NAME` (any case) into `to=`; `NAME\|FOLDER` into that folder under it. Without `group=` lines every file goes to its own path. An InstallShield 3 archive has no file groups, and a step that names one fails |
| `compression=` | `chunks` (the default) or `markers`, for version 0 sets whose compressed data ends each chunk with `00 00 FF FF` (Unshield's `-O`) |

The cabinet set doesn't say which folder each file group goes to: the
setup's script does. To find out:

1. List the set's file groups, and each file with the groups that hold
   it, with
   [`rust-dos unpack --list`](#unpacking-installer-archives).
2. In an installation of the game, find a few files of each group. The
   folder under the install folder they are in is that group's
   `FOLDER`.

A file the set holds more than once at one path (one per language, say)
is unpacked only by a group that places it.

The section writes no registry keys and makes no shortcuts: put the
keys in a [`.reg` file](#registry-keys). A step that wrote every file
leaves `RUSTDOS.INS` in its folder and doesn't run again while that file
is there. One that didn't says why on the screen and runs again at the
next start. With `overlay=true` the files go to the game's saves folder,
so **R** on the Games page takes the install away and the next start
unpacks it again.

#### Copying an installed game

Install the game on Windows 98 (or take a digital release's folder),
copy its folder to the drive the profile mounts, and put its registry
keys in a [`.reg` file](#registry-keys). This works whatever the
installer.

#### Registry keys

A file `<profile>.reg` beside the profile (`games/oni.reg` for
`games/oni.conf`) holds the registry keys the game reads, as REGEDIT4
text. Each time the game starts, they are written into the built-in
Windows' registry, `C:\REGISTRY.REG`, over what is there. The game then
finds what its setup would have written. A [package](GAME-PACKAGES.md)
can't hold the `.reg` file: it goes beside the profile the package makes
in the `games` folder.

A configuration file has one the same way: `game.reg` beside
`game.conf`, for a game folder started with `--config game.conf`, or
`rust-dos.reg` beside the configuration file found without `--config`.
Its keys are written into the registry when the program starts, with
the configuration's drives mounted, before the `[autoexec]` lines run.
So they go to the `REGISTRY.REG` of the C: that `[drives]` or `-d`
gives, or of the current folder without either: give the game's C: in
`[drives]`, as a `MOUNT C` in `[autoexec]` comes too late for them.

To get the keys:

- **From Windows 95 or 98:** in REGEDIT select the game's key, then
  Registry, Export Registry File.
- **From Windows 2000 or later:** export the same way, but save as
  "Win9x/NT4 Registration Files". The default format is Unicode text,
  which rust-dos reads as empty. On 64-bit Windows a 32-bit game's keys
  are under `HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node`: take
  `WOW6432Node\` out of their paths in the file.
- **From a setup that ran in the built-in Windows:** copy the game's
  sections out of `C:\REGISTRY.REG` (in the saves folder with
  `overlay=true`).

Then check the paths in the keys (the install folder, the CD's drive)
against the profile's `[drives]`, and change them where they differ.

#### The CD's drive letter and label

A game finds its CD by the drive letter its setup recorded, in its
registry keys or its own files, and often by the disc's label too.

- Keep the CD on the letter it had when the setup ran. With keys from
  another machine, change the letter in the `.reg` file to the
  profile's.
- A CD image carries the disc's label. A folder copied from the CD needs
  the label given with `-label`
  (`D=~/game-files/enemy-infestation/disc cdrom -label EI`).

#### When a game doesn't run

The [log file](REFERENCE.md#log-file) says what the built-in Windows did
last. Go through these in order:

1. **It stops at once with an invalid opcode:** set `cpu=pentium_ii`.
2. **Its message names `windows_version`:** set `windows_version=98se`.
3. **It says it needs 256 colours, a 16 bit screen mode or True Color:** set
   `windows_color_depth=8` for 256 colours, `windows_color_depth=16` for 16
   bits, `windows_color_depth=32` for True Color. If it says it needs a
   screen resolution of 800x600 or 1024x768, set `windows_resolution` to
   that size: the desktop starts at 800x600 unless the configuration file
   has a `windows_resolution` line, as one an earlier settings window saved.
4. **It says there isn't enough memory, or virtual memory:** raise
   `memsize`, to `64` or `128`. Rust-DOS shows a hint with the size to
   pick while a game's message box says so in English, and once when a
   game uses more memory than the PC has.
5. **It can't save, or ends as it starts to play:** Rust-DOS shows which
   file the game couldn't write, and why, when the game then shows an
   error or ends. Make the folder it names, or mount the drive without
   `-ro`.
6. **It can't find its CD or its files:** check its
   [registry keys](#registry-keys) and
   [the CD's drive letter and label](#the-cds-drive-letter-and-label).
7. **It ends with a message naming a function, or a DLL it can't
   find:** the built-in Windows doesn't have that yet. The last `[W32]`
   lines of the log name it.

For anything else, and for the last case,
[open an issue](https://github.com/dividebysandwich/rust-dos/issues)
with the game's name, its profile and the last lines of the log, and
run the game in a [Windows image](docs/win9x-howto.md) until it is
fixed. Issues about games that start but look, sound or play wrong are
welcome too.

### Keys at the start

`input=` in `[game]` presses keys once the game's program has started:
characters typed as they are, keys in parentheses (`(ENTER)`, `(F1)`,
`(SPACE)`), a key held and let go (`(leftctrl:DOWN)c(leftctrl:UP)`), and
waits: `(WAIT:500)` for that many milliseconds of the machine's time,
`(WAITMODECHANGE)` until the game changes the video mode, and `(DELAY:15)`
for the time between keys (70 ms at first). The machine runs fast through
the waits. A key or a gamepad button the player presses stops the rest.

```ini
[game]
name=Liero
input=(WAIT:200)(ENTER)(WAITMODECHANGE)
```

### Gamepad mappings

A `[gamepad]` section makes the first gamepad press the PC's keys, the
mouse and the joystick for the game, as it was made to be played with
them: each of the pad's inputs (`up`, `down`, `left`, `right`, the face
buttons `a`, `b`, `x`, `y` by where they are on a Super Nintendo's pad,
`b` at the bottom, `a` on the right, `x` at the top and `y` on the left,
`l`, `r`, `l2`, `r2`, `l3`, `r3`, `select`, `start`, and the sticks'
directions `lstick_left` to `rstick_down`) is up to four of the PC's keys
(by name: `space`, `leftctrl`, `f10`, `kp5`...), `mouse_move_up` (`_down`,
`_left`, `_right`), `mouse_left_click` (`_right`, `_middle`),
`mouse_speed_up` (`_down`), or `joy_up` (`_down`, `_left`, `_right`),
`joy_button1` to `4`, `joy_2_up` and the like for the second stick
(`joy_hat_up`, too), joined by `+`, then what it does in words:

```ini
[gamepad]
x=space Jump
start=leftctrl+f10 Open Menu
rstick_up=mouse_move_up
l=wheel
wheel_1=1 Fists
wheel_2=2 Pistol
padmousespeed=150
```

An input bound to `wheel` shows the action wheel while it is held: the
`wheel_1`, `wheel_2`... items in a ring over the picture, from the top
clockwise. The left stick (or the D-pad) points at one, and letting go of
the button presses it. `padmousespeed`, `mousespeed` and `mousexfactor`
are the mouse's speed by the pad, by any means, and across, in percent;
`mousewheelup` and `mousewheeldown` bind the mouse's wheel. While a game
with a mapping plays, the first pad is its, not the game port's joystick
(but for what it maps to `joy_` actions). In the libretro core, it plays
on the first port, unless its device type is the joystick.

The settings window edits a mapping: **P** on the Games page, or
**Emulator > Map the gamepad's buttons** for the game playing (with no
game profile playing, it makes one first). Each input is a row, the face
buttons named by where they are, then the action wheel's items. **Enter**
on a row takes up to four keys pressed on the keyboard, ended by
**Enter**; **L** lists every action to pick from, which a pad's **A** opens
too, so a handheld with no keyboard can map a game; **W** types the words,
**Del** clears a row, **R** goes back to what the profile has, and a
button pressed on the pad finds its row. **F2** writes the section into
the profile, changing only the `[gamepad]` lines that changed, and the
game playing takes the new mapping at once.

The [almanac](#emulator) can have a mapping for the game, one that a player
made and reported. Rust-DOS plays with it once you have said yes to it as
the game starts, or have picked the game in *Fetch settings from Almanac*
while it plays from its profile. It goes in the profile's `[almanac]`
section, as lines such as `gamepad.x=space Jump`, and counts while the
profile has no line in `[gamepad]`: your own mapping is never mixed with it
or replaced. It can only press the emulated machine's keys, mouse and
joystick, and one with a line that Rust-DOS doesn't know is left out whole.
The editor above opens on it. **F2** there makes it yours, with your
changes, and with every row cleared takes it away. A program started from
the prompt plays with it for that run.

In the libretro core, RetroArch's own **Controls** menu remaps the pad's
buttons to the RetroPad's first; the mapping then maps the RetroPad to the
PC.

### Touchscreens

A `[touch]` section says how the game is best played with a finger on a
touchscreen. It is for the [libretro core](libretro/README.md): its *Direct
touch* is what the two settings turn on. `rust-dos` itself has no Direct
touch, and neither has the web page: they keep the section and don't use it.

```ini
[touch]
direct_touch=on
touch_hold=right
```

* `direct_touch`: `off` (a finger moves the pointer as the frontend has
  it), `on` (the pointer goes where you tap) or `hidden` (as `on`, without
  the pointer that Rust-DOS draws, for a game that shows its own).
* `touch_hold`: what a long press does with Direct touch on: `left` (holds
  the left button) or `right` (clicks right).

Leave a setting out if you haven't tried it. They count on a device with a
touchscreen, and only while the core options *Direct touch* and *Direct
touch: long press* are on *Automatic*: an option that you set to something
else goes first. The core finds a touchscreen by what the system says of its
input devices on Linux and Windows, and takes it for given on Android and
iOS. If it gets that wrong, set the core option, or start the frontend with
the environment variable `RUST_DOS_TOUCHSCREEN=true` or `false`.

The [almanac](#emulator) can have these settings for the game too, from
players who reported them. The core offers them on a device with a
touchscreen, in the window that asks about the almanac's settings. Those
that do nothing yet, for want of a touchscreen or as you set a core option
otherwise, are kept in the profile's `[almanac]` section as lines such as
`touch_later.direct_touch=on`, and the core asks at the first start where
they count. After your yes, they are there as `touch.direct_touch=on`. Each
counts while `[touch]` doesn't have the same setting. A game whose almanac
settings you took before it had these isn't looked up for them again: delete
the section to be asked anew.

On a computer with a touchscreen, a mouse goes on working in a game that is
tapped by its `[touch]` section or the almanac's settings: move it to play
with it, and touch the screen to tap again. So does the gamepad's right
stick, if you turned on *Right stick moves the mouse*. With the core option
*Direct touch* set to *On* yourself, only taps and drags count.

A report to the almanac has the settings of the profile's `[touch]` section,
`touch_hold` only beside a `direct_touch` of `on` or `hidden` there. A choice
that you made only in RetroArch's core options isn't reported: write it into
the section to share it.

### Manuals and extras

A game's manual, code wheel, maps and reference cards can go with its
profile, as PDF documents or PNG, JPEG or GIF pictures, and show over the
game without leaving it: what the copy protection asks is looked up there.
**Ctrl+Shift+M** shows the running game's, and **M** on the Games page any
game's: a list of them, then the one picked over the whole picture, the
game paused. Opened again, they open on the manual that was open, at the
page it was left on. PgUp and PgDn turn the pages, Up and Down scroll, `+` and `-`
zoom (the whole page, its width, 150% and 200%), `[` and `]` scroll
sideways, and Esc goes back. In the window the page is drawn at the
window's own pixels, sharper than the game's picture; in the libretro core
it is drawn into the picture.

They are the profile's `manual=` lines in `[game]`, one a file, with a
title after `|` if it should be listed as something other than its name,
and then the files in the extras folder beside the profile,
`games/<profile>.extras`:

```ini
[game]
name=Pool of Radiance
manual=pool/Manual.pdf|Rule book
manual=~/scans/pool-codewheel.png|Code wheel
```

Relative paths are from the `games` folder, and a path can go into a zip
or 7z archive (`pool.zip/EXTRAS/Rules.pdf`). In the libretro core it can
start with one of [RetroArch's
folders](libretro/README.md#the-same-configuration-on-windows-and-android)
(`${RETROARCH_ROMS}/Manuals/Pool.pdf`). **Ins** in the list adds a
file to the profile. A game played from a [package](GAME-PACKAGES.md) has
the files in the package's `EXTRAS` folder too.
[GAME-PACKAGES.md](GAME-PACKAGES.md) is a guide to manuals and packages.

### Game metadata

A game can come with a metadata file, which says which game and version
it is and whether someone validated its configuration. It is beside the
configuration file and has its name: `games/keen4.meta` for the profile
`games/keen4.conf`, `rust-dos.meta` for `rust-dos.conf`, `game.meta` for
`--config game.conf`. The file and each line in it are optional:

```ini
[game]
title=Commander Keen 4
developer=id Software
release_date=1991-12-15
edition=Shareware

[patch]
version=1.4
latest=true

[configuration]
known_good=true
author=Jane Doe
revision=1.2.0
config_hash=sha256:...

[known_good]
emulator.cpu=486
emulator.cycles=20000
sound.sbtype=sb16
```

| Section | Setting | Meaning |
|---|---|---|
| `[game]` | `title` | The game's title, shown in the window's title while it plays |
| `[game]` | `developer` | Who developed the game, shown in the launch log |
| `[game]` | `release_date` | When it came out. Use `1991` for the year alone, `1991-12` for the month or `1991-12-15` for the day |
| `[game]` | `edition` | Which edition it is, such as `CD` or `Gold` |
| `[patch]` | `version` | The version of the game that is used |
| `[patch]` | `latest` | `true` if that is confirmed to be the latest version, `false` if there is a later one. Leave it out if nobody has checked |
| `[configuration]` | `known_good` | `true` if someone validated that the game runs well with this configuration |
| `[configuration]` | `author` | Who made the configuration and this file |
| `[configuration]` | `revision` | The configuration's revision, `1.0.0` without this line |
| `[configuration]` | `config_hash` | The hash of the `[known_good]` section, written by `rust-dos known-good` |
| `[known_good]` | `section.key` | The settings the configuration was validated with, written by `rust-dos known-good` |

With `known_good=true`, the notice "Known-good configuration" shows at
the top of the picture for four seconds as the game starts, with the
revision and the author. `known_good_notice=false` in `[emulator]`, or
**Known-good notice** on the settings window's Emulator page, turns it
off. In the libretro core, it is the frontend's message. The log has all
of the file, and a warning for each line that can't be read.

![A test program starting with the notice and its title in the window](docs/evidence/known-good-notice/notice.jpg)

*A test program of rust-dos's own as it starts: the notice, and the
game's title in the window's title.*

![The Known-good notice row on the Emulator page](docs/evidence/known-good-notice/setting.jpg)

*The switch for the notice on the settings window's Emulator page.*

#### Known-good settings

Once a game runs well with a configuration, record its settings:

```
rust-dos known-good games/keen4.conf
```

This writes `known_good=true`, `config_hash` and a `[known_good]`
section into the metadata file beside it, keeping its other lines. The
section lists the settings that make the emulated machine and the game
what they are, one `section.key=value` a line: those that differ from
Rust-DOS's defaults, the drives by letter and type (not where the host
keeps them), `[game]`'s `windows`, and the `[autoexec]` and `[launch]`
lines. It leaves out what is the player's: the window and how the
picture is shown, volumes and the mixer, hotkeys, the mouse and
gamepad (`[gamepad]` too), the VR view, the notice itself, and settings
that name host files or the online room. Comments, the order of lines
and settings written out at their defaults don't count.

As the game starts, Rust-DOS compares the configuration with them. If it
has them, the notice "Known-good configuration" shows as before. If not,
a warning shows instead: "Configuration changed since it was validated
(revision 1.2.0)", with the first setting that differs, how many more
do, and the key of the settings window, as "Ctrl+F12 to restore". The
log lists every difference: a setting changed (`emulator.cycles: 20000
-> 30000`), added, or removed, with the default it now falls back to. If
the `[known_good]` section no longer matches `config_hash`, or the
metadata has a `config_hash` without the section, the warning says the
known-good settings were edited. In the libretro core, the warning is
the frontend's message, without the key: restore the settings there
with `rust-dos known-good --restore`. `known_good_notice=false` turns
the warning off with the notice.

While the configuration in use differs, the settings window's Games
page has the row **Restore known-good settings**. Enter lists the
differences and asks; Enter again writes the recorded values back into
the file, through the code F2 saves with, so comments and the player's
own settings stay, and applies them to the machine. A setting added
since loses its line, so that in a game's profile the configuration
below gives it again. Drives and `[launch]` lines are left to change by
hand.

From the command line:

* `rust-dos known-good CONFIG --check` lists the differences and writes
  nothing. It exits with 0 if the configuration has its known-good
  settings, 1 if it doesn't, and 2 if there are none or they were
  edited.
* `rust-dos known-good CONFIG --restore` puts them back. It exits with
  0, with 1 if drives or `[launch]` lines still differ and are listed
  to change by hand, and with 2 if there are none or they were edited.

The metadata file an import copies beside a game's profile has the
package's own known-good settings, which the profile translates, so a
start doesn't check the profile against them. Recording the profile's
settings makes the copy your own file, which a later import leaves
alone. After changing a configuration on purpose, raise its `revision`
and record it again once the game has been tried with it.

A [package](GAME-PACKAGES.md) has its `rust-dos.meta` at its root. So
has a folder that is imported as a whole, such as a GOG install or one
with DOSBox configuration files, whatever those files are called.
Importing a game copies its file beside the profile. Importing or
dropping a package again updates the copy. Importing anything else
again, such as a GOG folder or a configuration file, makes another
profile, with a copy of its own. A `.meta` file you wrote beside the
profile yourself is left alone. Deleting a profile on the Games page
deletes its metadata too. The browser build has no metadata files.

## Game fixes

A few games go wrong in a way the emulator shouldn't copy: on every
real PC too, or without the original disks they check for. Rust-DOS
recognises them and fixes them, which goes beyond the real hardware.
Nothing changes for a program it doesn't recognise. `game_fixes=false`
in `[emulator]` turns them all off, and `game_fixes_off` leaves out the
ones it names. The log has a `[game fix]` line, with the fix's name,
each time one applies. A fix for several builds of a program, such as
M.I.A.'s three, has one name for all of them, and the line says which
build it found.

A game's configuration can list the fixes it takes, such as
`game_fixes=nfl-football-win31-ticks`, so that a fix added to Rust-DOS
later for the same game changes nothing until you add it to the list;
`game_fixes=none` allows none. Only the fixes in the list apply, and
`game_fixes_off` still leaves out the ones it names. A name that a fix
had in an older Rust-DOS still works in both lists, and means the whole
fix: `mia-skipped-film-sa` and `mia-skipped-film-sw` are now
`mia-skipped-film`. A name in either list that no fix has stops the
configuration from loading, with an error that names the setting and the
name: a configuration written for a newer Rust-DOS fails on an older one
that lacks the fix, in place of running without it. When a program that
a listed fix is for starts, by its file name, and the fix doesn't apply
to it (another size or version of the file), the log has a `[game fix]`
line that says so. A fix that patches a DLL gives that line for another
version of the DLL without a list too. A fix that patches a sound
driver's code in memory names no program, and one that patches a data
file names no program that starts, so they get no such line.

A fix for a program made for Windows 3.1 or Win32s often gives it a
compatibility shim, a behaviour of that Windows that Windows 98 lacks,
which the `windows_shims` setting also gives every program. The shims,
each with the sets and the fixes that have it, are listed in
[docs/compatibility-shims.md](docs/compatibility-shims.md).

A fix is written for the game's files as its last patched version has
them, with the last official patch installed (as the game shipped, if
it had none), or as GOG's release has them. A fix for any other version
is written only with a maintainer's approval. Many games came out in
several versions, each with its own executables, and a fix for every one
of them would take a version of the game to test with and a patch of its
own. If a fix doesn't apply to your copy (no `[game fix]` line in the
log), install the game's last official patch, or use the GOG release.

We aim to fix as many of the games' own bugs as we can, in any game
Rust-DOS runs, and a savegame or a [save state](REFERENCE.md#save-states)
from just before one helps most. Attach it to [an
issue](https://github.com/dividebysandwich/rust-dos/issues) (zipped),
with the steps that make the bug happen and the game's version. A save
state holds the machine without the game's files on the host, so it
plays back only on the same version of them.

Some fixes patch the game's code in memory. They look for it each time a
program resets the Sound Blaster's DSP, or looks for the FM chip by
resetting its timer flags with both timers stopped, which a game's sound
driver does before it sets anything up, and patch only code that is
there as the game shipped it. A fix that changes what the driver builds
as it sets up, such as the mixing fixes, also waits for a driver that
hasn't set itself up yet. The patch is part of the game's memory, so a
save state keeps it, and a state saved without it stays unpatched until
the game starts again. Some patch a program's file as DOS loads it, from
the shell or by EXEC, or as the built-in Windows loads a Win32 program,
when every piece the fix checks is as the game shipped it; the file on
the disk doesn't change. A Win32 program whose code a copy protection
such as SafeDisc decrypts after it starts is patched in its memory
instead, once the protection has decrypted the code and the program's
code calls the built-in Windows: its first calls show whether the code
is there as the game shipped it, and a program whose code differs is
left as it is. That patch is in the game's memory too, so a save state
taken after it keeps it. A Windows booted from a disk image loads its
programs itself, so the Win32 fixes don't reach it. Some patch a file as
it is read through DOS: a 32-bit program's, which EXEC never loads, as
its DOS extender reads it, or a game's data file. Others skip a program
the game starts, with the exit code it would have given, or run a Win32
program on the built-in Windows with a few behaviours of the older
Windows it was made for, such as Win32s's; its file and other programs
don't change.

| Name | Game | What goes wrong | What the fix does |
|------|------|-----------------|-------------------|
| `prehistorik2-sb-mix` | Prehistorik 2 | Music and effects click at every note and sit far below the centre line, on a real Sound Blaster too | Patches the driver to mix around the centre |
| `jukebox-sb-mix` | Blues Brothers: Jukebox Adventure | The same driver, with the same clicks | The same, for its build of the driver |
| `jukebox-mod-hang` | Blues Brothers: Jukebox Adventure | The game hangs about 75 seconds into the title screen's music | Takes out the jump to itself in front of the music player's position jump |
| `jungle-jack-opl-delay` | Jungle Jack (with Sound Blaster music) | The scrolling stutters a few times a second, in DOSBox too, and by the same timing on a real PC: the music driver's waits after each FM register write hide the screen's retrace from the game, which then shows a frame twice | Takes the waits out of the driver, `SOUND\SBLASTER.MDI`, which rust-dos's FM chip doesn't need; it writes the same registers and values. Another game with this build of the driver loses the same waits |
| `lol2-virtual-size` | Lands of Lore: Guardians of Destiny | In Huline's cantina, after Baccata speaks, the game stops with "Memory allocation of 1309694 bytes failed!!" | Patches its launchers, LOLG.EXE and SETUPG.EXE, when LOLG.DAT is beside them, to give DOS/4GW 32 MB of virtual memory instead of 24 MB |
| `ishar3-disk-speed-div-zero` | Ishar 3: The Seven Gates of Infinity (GOG `1.00 GOG v2`) | On startup the game exits to DOS with code 1 after switching to graphics mode: its `s.tst` read-speed benchmark divides 9,000,000 by the elapsed 60 Hz ticks without checking for zero, and reads faster than ~9 MB/s (the default `hard_disk_speed=maximum`, `fast` at ~15 MB/s, or a cached drive) take 0 ticks | Patches `START.EXE` as its DOS extender reads it to clamp the elapsed tick count to at least 1, keeping the handle close and fallback path intact |
| `inventor-labs-bulb-buttons` | InventorLabs (the 1996 CD) | After the light bulb experiment in Edison's lab, the gears from an investigation, or from the diary opened at the experiment, show "Script error: Not a digital video sprite", and after Continue none of the buttons at the bottom works any more. The game never forgets the experiment, and closes it a second time where its film no longer is | Patches EDISON.DIR as the game reads it, so that the experiment is forgotten as it closes |
| `pajama-sam-branch-sock` | Pajama Sam: No Need to Hide When It's Dark Outside (the 1996 CD) | On the forest path past the lake, the branch at the top right can be clicked although no sock hangs there, unless the game happened to put one there. The laundry room then opens with no sock in the hand, and a click stops the game with "Internal Error". When a new game hides all socks, it forgets the one on the branch | Patches PAJAMA.HE1 as the game reads it, so that a new game hides that sock too. In a game saved before, the branch can still be clicked. Play this release if you have the choice: in the last scene of the 2002 re-release (PajamaNHD.exe) the game board, the flashlight with its light and the closed left closet door are missing, and its credits cut a line off at the edge of its column. Rust-DOS doesn't change the 2002 release |
| `brickbuster-quit` | Brickbuster (1995 Win16 release, on the built-in Windows) | File > Exit and Alt+F4 close the window but leave the game running. Windows for Workgroups 3.11 also keeps the task alive after its window closes | Patches BUSTER.EXE as the built-in Windows loads it, so its game loop returns the exit code when it receives WM_QUIT |
| `nfl-football-win31-ticks` | NFL Football (Konami, for Windows, the two-floppy release of 1994, on the built-in Windows) | Before a snap or a kickoff the play clock stands still and a click doesn't snap the ball, at `cycles=auto` and at any speed from about 10000 cycles up. The game adds the milliseconds of each frame's GetTickCount divided by 10 to its clock and drops the remainder, so a frame shorter than 10 ms adds nothing. Its clock moves on every millisecond here, and in steps of about 5 ms on Windows 98 SE, so a fast PC stops it there too; on Windows 3.1, which the game was made for, it moves on in steps of 54.925 ms, and the clock runs at any speed. Its helmet animation after the Konami logo also runs through in a fifth of the second reported on Windows for Workgroups 3.11 on a 486 (#4700) | Gives NFL.EXE's task Windows 3.1's GetTickCount, GetCurrentTime and GetSystemMSecCount, with its messages' times and its timers at the same ticks, and Windows 3.1's time for converting its pictures (SetDIBits and its family) and for loading its resources (as the `windows_shims` setting's `win31` does). Other programs keep Windows 98's |
| `nfl-football-coin-toss-flag` | NFL Football (Konami, for Windows, the two-floppy release of 1994, on the built-in Windows) | Choosing File > New at the coin toss leaves the coin toss's waving flag on the screen: it goes on waving over the NFL shield of the title and the training camp, and over the next screens, until the next coin toss. Windows 98 SE shows it too | Patches NFL.EXE's code as the built-in Windows loads it, so that leaving the coin toss stops the animations it left running, as its own buttons do. Windows booted from a disk image runs the game unpatched |
| `nfl-football-penalty-line` | NFL Football (Konami, for Windows, the two-floppy release of 1994, on the built-in Windows) | Some Penalties dialogs leave a red line, 2 pixels wide, at the dialog's right edge beside the referee's box, until the dialog closes. The referee's animation for those penalties places a frame past the box, and draws through a DC of the box's button, which covers the whole dialog. Windows 98 SE draws the line too | Patches NFL.EXE's code as the built-in Windows loads it, so that the animation draws only inside the box. Windows booted from a disk image runs the game unpatched |
| `orpheo-vesa-pitch` | Are You Afraid of the Dark? The Tale of Orpheo's Curse (English DOS CD v1.0) | The intro splits into five copies on the Voodoo3 because the game sets the scanline length through the VGA Offset register | Patches `AFRAID.EXE` as DOS/4GW reads it to use the game's existing VESA BIOS call to set the scanline length |
| `rebel2-gus-port` | Star Wars: Rebel Assault II (the US rerelease of January 1996) | On the first start the game offers to detect the hardware. With the emulator's default sound cards, answering Yes drops back to the DOS prompt and the game doesn't start (answering No and choosing the card by hand avoids it). A real PC with a Gravis UltraSound at 240h has the same bug: the detection sets the card's mixer through the wrong port, the system timer's, and the timer then runs so fast that the launcher crashes | Patches the launcher, `LAUNCH\RA2.EXE`, as DOS/4GW reads it, so the detection sets the mixer on the card. Detection then finishes and the game plays with UltraSound sound |
| `microprose-dswap` | F-117A, F-19, Gunship 2000, Covert Action | DSWAP.EXE wants the original install disk and waits for it | Skips DSWAP.EXE with exit code 1, as if the disk was there |
| `microprose-player` | The same games | Their PLAYER.EXE, the title and cutscene player, loops forever without the copy protection's data | Skips PLAYER.EXE, when DSWAP.EXE is beside it, with exit code 0 |
| `td4-intro-camera` | Test Drive 4 (version 1.2 only, on the built-in Windows) | At 60 frames a second the race is seen from just above the car, or at lower rates from too close or too far, for the whole race | Patches 3.EXE as it loads to move the intro's last camera shot by the game's ticks instead of its frames |
| `cyberswine-texture-leak` | Cyberswine (on the built-in Windows) | At the display setting QUALITY=4 the film stops for good in scene 95, about an hour in, on its last picture with the music still playing; a real PC does the same | Patches PROJECTOR.EXE as it loads so that its search for a free texture descriptor also takes the ones it has lost, which hold nothing and belong to no texture |
| `myth-tfl-15-3dfx` | Myth: The Fallen Lords with Project Magma's unofficial patch 1.5 (build 264), on the built-in Windows | In the 3Dfx mode the ground is black, and the panel at the top and the map are missing. Bungie's 1.3 doesn't have the fault | Patches MYTH_TFL.EXE as it loads so that the 3Dfx mode uses the right texture for the ground's light, draws the panel over the ground, and lays its picture out for the 640x480 pixels that it asks the card for |
| `hardcore-4x4-quit-fade` | Hardcore 4x4 (the European CD, on the built-in Windows) | Quitting a race from the pause menu can stop the game with a divide error, more often the faster the machine; a real PC does the same | Patches 4X4.EXE as it loads so that the quit's palette fade divides by 1 where it would divide by 0 |
| `f111x-frame-time` | Agile Warrior F-111X, version 1.0.1 from the CD, on the built-in Windows | A mission can stop with a divide error after its first frames, and does at the default speed: the game divides by the milliseconds that a frame took, and a frame that takes less than one gives 0. Its code does the same on Windows 98 SE | Patches AW.BIN as it loads so that the game reads the clock again until a millisecond has passed. Longer frames are as before, and the game keeps its limit of 30 frames a second |
| `stratosphere-key-presses` | Stratosphere: Conquest of the Skies (the English CD, on the built-in Windows) | In a mission about half of the key presses, such as B for build mode, do nothing while the game draws faster than its logic's 31 steps a second; it does the same on Windows 98 | Patches STRAT.EXE as it loads so that a frame without a logic step keeps the keys pressed in it for the next step, which reads them; keys read once a frame, such as M for the map, are taken as before |
| `lego-island-read-twice` | LEGO Island 1.0 (the English CD with files of 8 August 1997, on the built-in Windows) | Clicking a saved player's name in the registration book as soon as it has opened, about 5 seconds after the click on the book, can stop the game with a page fault | Patches LEGO1.DLL as it loads so that the thread that reads the films from the CD no longer deletes a read that the rest of the game has already taken from it to delete |
| `hugo-stream-loop` | Hugo: Wild River (the Finnish CD, Hugo Classic 4, on the built-in Windows) | The game stops with a page fault, often within two minutes of play: a short sound that follows a looping one, such as the cart's in the mine, is read as if it looped, past its end; Windows 98 SE does the same | Patches SFX32DIRX.DLL as it loads so that a sound starts without the loop flag of the sound before it |
| `quicktime-rpza-bars` | QuickTime 2.1.1 and 2.1.2 for Windows, 32-bit (Over the Reich's CD has 2.1.1, on the built-in Windows) | Films in Apple Video (`rpza`), such as Over the Reich's opening films at their full size, can have black bars 4 pixels high in 16-bit color, depending on where Windows puts the film's memory; Windows 98 SE does the same when QuickTime draws through GDI | Patches RPZA32.QTC as it loads so that a row of the picture that crosses a multiple of 64 KB is drawn whole |
| `mia-skipped-film` | M.I.A.: Missing in Action 1.02 (the official patch), on the built-in Windows: MIAREL.EXE, MIARELSA.EXE and MIARELSW.EXE, the software renderer | Mission Briefing plays the campaign's film from inside the menu's walk through the mouse events. Esc pressed as the film opens, and again to skip it, frees those events, and the walk goes on with one of them, which can stop the game with a page fault. Windows 98 SE does the same | Patches the program as it loads so that the walk ends when the event it is at has been freed; mouse events from after that wait for the menu's next frame |
| `fur-fighters-level-effects` | Fur Fighters 1.2 (the CD, which has Acclaim's 1.2 patch in it, on the built-in Windows) | Starting a level from the front end quits to the desktop, without a message, at the end of the level's load: the character select's sparkle is still on the game's effect list when the load frees the list's memory and copies the level's sound over it, and the next walk of the list faults. Windows 98 SE on an emulated PC with a Sound Blaster 16 does the same; without a sound card the level starts | Patches FURFIGHTERS.EXE as it loads so that each reset of the game's memory pool first empties the effect list through the game's own call, as quitting a level already does. The effects of the screen being left end there, as they do when the pool's reset frees them |
| `attack-squadron-campaign-load` | Jane's Attack Squadron with Xicat's patch 1.01b, its last (on the built-in Windows) | A campaign saved before its first mission can't be played on: after a load its briefing is blank, and Fly stops the game with a page fault. The game forgets the campaign's names before it reads which mission comes first. Windows 98 SE does the same | Patches JAS.exe as it loads so that the names stay until the whole save has been read. A save made before the fix, 1.00B's included, loads too, unless it was made at the blank briefing: that one has lost the names, and the campaign has to be started again. 1.00B has the same bug and isn't patched: install 1.01b |
| `icconfig-renderer-name` | Impossible Creatures 1.1 with Patch 3 (GOG's release), the configuration tool ICConfig.exe, on the built-in Windows | Once the renderer has been changed in the game's options, the tool ends with a page fault as it opens: the game then writes the renderer's name in lower case to `local.ini`, the tool looks for its own spelling, doesn't find it and reads past the end of its list. A renderer that the graphics card doesn't have, saved with another card, does the same. Windows 98 SE on an emulated PC with a Voodoo3 shows both | Patches ICConfig.exe as it loads so that it looks the name up without regard to case. For a renderer that isn't there it shows its own default renderer, resolution, colour depth and gamma, as it does without a `local.ini`, and Save writes those; the other settings stay as they were saved |
| `messiah-music-loop` | Messiah with Shiny's Update 0.2, its last patch, the Direct3D version MessiahD3D.exe (as in GOG's release), and its last public demo (6 June 2000), MessiahD3D.exe and MessiahGlide3x.exe, on the built-in Windows | A level's music plays once and then stays silent: the game opens the CD audio device before it has a window, so Windows, 98 SE too, has nowhere to send the message that the track has ended, on which the game starts it again | Patches the program as it loads, so that the CD player gets the game's window once it is there. The music needs the game's audio disc in a CD-ROM drive. With GOG's release you don't have to mount one: its folder `Music` becomes that disc when the game starts ([Wrappers beside a game](#wrappers-beside-a-game)) |
| `messiah-stereo` | The same, and the full game's Glide version MessiahGlide3x.exe that GOG's release has beside it (of 17 March 2000), whose music loops without a fix | Films and effects play in mono, since the game sets DirectSound's output to one channel, on Windows 98 SE too | Patches the program as it loads, so that the output has two channels |
| `carma2-hw-watch-toggle` | Carmageddon II, the retail release with SCi's Super Patch V2.0 installed ("Carmageddon II Carpocalypse Now - Patch 2.0 (English blood)"; the menu shows V1.02R), 3dfx version, on the built-in Windows | In a race, T, which shows an opponent's view, stops the game with a page fault when no car is near, such as at the start of Boulder Dash, which has no opponents, once an opponent has been shown, in that race or an earlier one, or picked with Y: the key checks one pointer, to the opponent shown last, which stays set after that car is out of range and from race to race, and then reads the car through another, which is 0; a real PC does the same | Patches CARMA2_HW.ICD in memory, once SafeDisc has decrypted its code, so that T, as it turns watching on, also checks the pointer it reads: with no car near it gives the game's message that there is no car to watch, and watching stays off. Everything else T does is unchanged. The fix needs the Super Patch V2.0: without it the game's programs differ, the fix doesn't apply, and no `[game fix]` line appears in the log |
| `carma2-sw-watch-toggle` | Carmageddon II, the retail release with SCi's Super Patch V2.0 installed ("Carmageddon II Carpocalypse Now - Patch 2.0 (English blood)"; the menu shows V1.02R), software (Direct Draw) version, on the built-in Windows | In a race, T, which shows an opponent's view, stops the game with a page fault when no car is near, such as at the start of Boulder Dash, which has no opponents, once an opponent has been shown, in that race or an earlier one, or picked with Y: the key checks one pointer, to the opponent shown last, which stays set after that car is out of range and from race to race, and then reads the car through another, which is 0; a real PC does the same | Patches CARMA2_SW.ICD in memory, once SafeDisc has decrypted its code, so that T, as it turns watching on, also checks the pointer it reads: with no car near it gives the game's message that there is no car to watch, and watching stays off. Everything else T does is unchanged. The fix needs the Super Patch V2.0: without it the game's programs differ, the fix doesn't apply, and no `[game fix]` line appears in the log |
| `janes-fa18-hat-without-joystick` | Jane's F/A-18 Simulator, the CD release updated to 1.01F with Jane's official patch (F18UPD01.EXE), on the built-in Windows | Without a joystick, the virtual cockpit (F1) turns its view up by itself as soon as it shows, until it looks up through the canopy: the screen is a blue haze, with only a faint reflection of the panels, and the chase view (F8) shows only sky. The game reads a joystick it hasn't found as having its hat pushed forward, which the default keymap binds to turning the view up; a real PC without a joystick does the same | Patches F18.ICD in memory, once SafeDisc has decrypted its code, so that the hat counts as centred while no joystick was found. With a joystick the hat works as before. The fix needs version 1.01F: without the patch the game's program differs, the fix doesn't apply, and no `[game fix]` line appears in the log |
| `janes-f15-stick-without-joystick` | Jane's F-15, the CD release (1.02F) updated to 1.17F with Jane's official patch, on the built-in Windows | Without a joystick, the plane rolls over by itself as soon as a flight starts, and only the autopilot (A) stops it: the game reads a joystick it hasn't found as a stick held all the way forward and to the left. On Windows 98 SE, on an emulated PC without a joystick, the plane rolls over too. The game also reads the hat as pushed forward, which its keymaps bind to the view ahead (F1), so a view picked with Shift, Ctrl or Alt goes back to that one as soon as the key is let go | Patches F15.EXE as it loads so that the stick and the hat count as centred while no joystick was found: the plane flies straight on, and the view stays the one that was picked. The game has no keys for the stick: from the keyboard only the rudder steers and, in the Expert keymap, the trims (Alt and the arrow keys), which move the stick up to a quarter of its way. Flying needs a joystick or a gamepad, connected before the game starts, with which everything works as before. The fix needs version 1.17F: without the patch the game's program differs, the fix doesn't apply, and no `[game fix]` line appears in the log |
| `mechcommander-2-unlisted-card` | MechCommander 2, version 00.01.06.2522 (the CD's; no patch by Microsoft was found), on the built-in Windows | With a 3D card that isn't in the game's list of cards, VIDCARD.CSV, which has nVidia's cards up to the GeForce 3, such as the ToadForce, the game draws everything itself after the intro, at a few pictures a second: the terrain is made of blocks, and a mission has no panels. For a card that isn't in the list, the game takes what the card can't do from the memory in front of the list, and Windows 98 has the size of the list's memory block there, which reads as a card too slow for 3D | Patches MC2REL.EXE in memory, once SafeDisc has decrypted its code, so that a card that isn't in the list counts as one without limits, as cards do whose line in the list says None. Cards in the list keep theirs |
| `mechwarrior-4-mechlab-after-load` | MechWarrior 4: Vengeance with Microsoft's Patch 3 (version 1.30.4.1908), on the built-in Windows | After LOAD on the campaign map, even with CANCEL in the list of saved games, a mission started from Instant Action stays on its loading picture for good, though it runs behind it. The LOAD button opens the MechLab's 3D view as the MECHLAB button does, the game doesn't close it, and it goes on drawing nothing in place of the mission | Patches MW4.ICD in memory, once SafeDisc has decrypted its code, so that the campaign map closes a MechLab view that is still open when the map opens. The fix needs Patch 3: without it the game's program differs, the fix doesn't apply, and no `[game fix]` line appears in the log |
| `lunicus-win32s` | Lunicus (the CD's version, on the built-in Windows) | The game stops at once with "bad lock use count", on Windows 98 too, which lists it as incompatible | Runs LUNICUS.EXE with Win32s's behaviours: GlobalFlags without the lock count, Windows 3.1's GDI heap, where its LUNIFX.DLL finds the bitmap it draws its frames with, and UTLinearToSelectorOffset's tiled selectors, without which the last rows of the 3D view are noise |
| `cyberflix-demo-win32s` | Lunicus's CD: the demo player of Cyberflix's games | The demos stop with "bad lock use count" in the same way | The same for PREVIEWS\JDEMO.EXE |
| `chip-esd-win31` | CHIP CD-ROM (its shop, on the built-in Windows) | The shop, SYSTEM\ESD.EXE, stops with "Das Programm läuft nur unter WINDOWS 3.1x im erweiterten Modus": it takes only Windows 3.1x, and the built-in Windows gives 16-bit programs Windows 95's 3.95. It also needs Windows 3.1's enhanced-mode VMM | Gives the shop's task Windows 3.1's version, 3.10, from GetVersion and INT 2Fh AX=1600h, and the 16-bit programs Windows 3.1's VMM (as the `windows_shims` setting's `win31` does) until none of them runs. Other programs keep Windows 95's version, and without the shop the 16-bit programs keep Windows 98's VMM |
| `bad-mojo-win31-ticks` | Bad Mojo (the 1996 CD, on the built-in Windows) | In most runs the screen stays black, or one colour, after the first films, and the menu never comes. A film ends only when QuickTime's work, which a multimedia timer starts every 35 ms, finds a message of the game's own timer waiting, and that timer of 50 ms can miss the other for ever, with Windows 98's ticks too. On Windows 3.1 it comes at ticks of 54.925 ms, which soon meet it | Gives BADMOJO.EXE's task Windows 3.1's timers, with GetTickCount, GetCurrentTime and GetSystemMSecCount and its messages' times at the same ticks (as the `windows_shims` setting's `win31` does). Other programs keep Windows 98's |
| `vampires-coffin-win31-ticks` | The Vampire's Coffin (Victor Vector & Yondo, on the built-in Windows) | The opening runs ahead of a real PC: each scene waits for GetTickCount to pass a time, and its milliseconds move on every millisecond here but once a tick of the PC's timer, every 54.925 ms, on Windows 3.1 | Gives VAMPIRE.EXE's task Windows 3.1's GetTickCount, GetCurrentTime and GetSystemMSecCount, with its messages' times and its timers at the same ticks (as the `windows_shims` setting's `win31` does). Other programs keep Windows 98's |
| `hell-cab-win31-palette` | Hell Cab (the 1993 CD, on the built-in Windows with a desktop of 256 colours) | The airport hall after the intro is black and white, on Windows 98 too: the film player closes a window whose palette holds 254 of the 256 colours, and Windows 98 leaves them on the screen, since the game's own window has a palette, where Windows 3.1 lets the game's palette have them | Gives HELLCAB.EXE's task Windows 3.1's behaviour when a window with a palette is destroyed |
| `whales-voyage-vesa-intro` | Whale's Voyage (the 1993 CD release) | The CD intro (the "CD-EDITION" title and the story screens) plays in its blocky 320x200 version instead of the sharp 640x400 Super VGA one the CD edition added, on a real PC with VESA in its video BIOS too: its VESA check gives the BIOS a 35-byte buffer for 256 bytes of mode information, which overwrite the intro's code | Patches INTRO.EXE, when WVD.EXE is beside it, as it loads to take the mode information into a 256-byte buffer it no longer needs by then, so the intro finds the 640x400 mode and plays in it. The game after the intro is 320x200 either way |

The two Titus games share a sound engine that turns each signed sample
into an unsigned 0 to 63 and scales it by the note's volume without
taking off its centre first, and starts each block of the mix at 0. So
every note that starts, stops or changes volume moves the centre line,
which clicks, and the output sits far below the middle. A real card
plays it the same way. The fix scales the samples around their centre
and starts each block at the middle; the music and effects themselves
don't change.

Jukebox Adventure's music player has a `cmp bx,0Bh` in front of its
handler for effect Bxx (position jump), and a `je` back to that `cmp`:
with interrupts off, the game stops for good on the first Bxx. The
title song has one at its end, about 75 seconds in, and the title
screen doesn't leave on its own, so a player who waits on it hangs the
game on a real PC too. The fix was made for BLUES.EXE of 25096 bytes,
MD5 `4e4e60dbc63bdd867f7ff65725b7e8b4` (TOSEC's [h1] release), which is
Razor 1911's version. Prehistorik 2's player, the same engine, has no such check.

Lands of Lore 2's launchers, LOLG.EXE and SETUPG.EXE (which runs the
setup program first), start the game (LOLG.DAT, with DOS/4GW bound in)
with `DOS4GVM=...VirtualSize:24M...` in its environment, which holds
DOS/4GW's virtual memory to 24 MB whatever the machine has. The game
puts up to 16 MB in its heap as it starts and asks DOS/4GW for more as
it needs it. The cantina scene needs more than the 24 MB allow, so
DOS/4GW refuses the block (DPMI error 8016h) and the game exits. GOG's
copy does the same in DOSBox, and the game's `-LOWMEM` switch avoids
it. The fix changes the 24 to 32 in the launcher as it loads, which the
20 MB swap file the same setting asks for covers with 16 MB of memory,
the default up to a Pentium, or more. The fix was made for GOG's copy,
version 1.30: LOLG.EXE of 2847 bytes, MD5
`1036beaf32bf4d25de4109d4a245d1a0`, and SETUPG.EXE of 2262 bytes, MD5
`6f4b513ea0dcd4af601446bfab178b38`.

MicroProse's DSWAP.EXE checks the install disk with sector reads, and
PLAYER.EXE checks a buffer the copy protection fills. Neither is needed
for play. PLAYER.EXE is a common name (Millennia's intro player has it
too), so only the one with DSWAP.EXE beside it is skipped.

Test Drive 4 shows four camera shots of the cars before a race, each
40 of the game's ticks long (35 a second). The last one starts the
camera far behind the car and moves it closer by the same step in every
frame drawn, and the race keeps the camera where the shot left it. The
shot was made for 35 frames a second, where it ends at the distance of
the race's chase view. At 60, the rate a Voodoo 2 synchronised to a 60
Hz display gives on a fast PC, the camera ends just above the car; at
30 it stops a little farther out, and below that far behind. A real PC
does the same. The fix moves the step from the frame to the tick, so
the shot ends at the chase view's distance at any frame rate. It is
for version 1.2, which the game's patch TD42UP.EXE makes: 3.EXE of
451072 bytes, SHA-256
`cce7cb8904a9e9d9976504dbe7989629f766f08dd9f0b0ad24cbcb08c7062601`.
Without the fix, on version 1.0 or on a Windows image, F4 in the race
steps through the camera views, each at its own distance; the fifth
press reaches the chase view. `fps_cap=30` ([frame rate cap](#frame-rate-cap))
holds the intro to 30 frames a second, where the shot ends a little
behind the chase view's distance.

Hardcore 4x4 keeps a frame's length as a number of 1/60 s, made from
GetTickCount in steps of 5 ms. Its palette fade divides the time left
by the frame's length times 4, which gives how many frames the fade has
left. When a race is quit from its pause menu, the game truncates the
length before it multiplies. After a frame of 1 to 3 of the clock's
steps (one of 5 to 15 ms always is, one of 1 to 4 or 16 to 19 ms
sometimes) the length is 0.3 to 0.9, the product is 0, and the game
stops with a divide error. Windows 98 gives the game the same clock, so
a real PC fast enough to draw the pause menu at 60 frames a second
crashes on most quits. The fix makes a product of 0 into 1, so that
frame of the fade takes a small step and the fade goes on as after any
other quit; other products divide as before. It is for 4X4.EXE of
565248 bytes, from the European CD, SHA-256
`bb7566f117ff008db41667cb3864e064f13fbb18223d174e2cafb82ce7d3fcb2`. We
found no official patch of the game.

To add a fix: an entry in `FIXES` in `src/game_fixes.rs` with a name of its
own, the game, the reason, and how to recognise it; a test that runs it
(`tests/program/game_fixes_tests.rs`, `tests/dos/exec_tests.rs` for a
program skipped as it starts, `tests/win32/win32_tests.rs` for a Win32
program, `tests/win32/win32_library_fix_tests.rs` for a DLL,
`tests/win32/win32_shims_tests.rs` for one given shims, or
`tests/win16/win16_version_tests.rs` for a Win16 program given them); and
a row in the table above. Write it for the game's last patched version,
with the last official patch installed (as the game shipped, if it had
none), or for GOG's release. A fix for any other version needs a
maintainer's approval first.

## Wrappers beside a game

Releases for today's Windows, such as GOG's, put DLLs beside some old
games that stand in for parts of the old Windows: nGlide for a 3dfx
card, ogg-winmm or DxWnd's `winmm.dll` for the music CD, and others for
DirectDraw. The built-in Windows has its own WINMM.DLL and DDRAW.DLL,
and with a 3dfx card GLIDE2X.DLL and GLIDE3X.DLL. Rust-DOS knows many of
these files by their name, size and SHA-256 (`LIST` in
`src/wrappers.rs`), and doesn't load them:

* The game gets the built-in DLL of that name, or no such DLL where the
  machine has none: GLIDE2X.DLL and GLIDE3X.DLL without a 3dfx card
  (`machine=svga_voodoo3` or `voodoo=true`). This is unlike Windows,
  which loads a file that the game names by its path, and one that isn't
  a DLL of its own from the game's folder.
* A folder `Music` beside ogg-winmm or DxWnd's `winmm.dll` that holds
  `Track02.ogg` and so on, and nothing else (but the `tracklen.nfo` that
  DxWnd writes), is an audio CD, in the first free drive letter from D:
  on, when the game starts. A track that has no file is 4 seconds of
  silence, so that the others keep their numbers. If you mounted a CD
  drive yourself, no other is added. The game's folder has to be on the
  host, or in an archive, and not in a disk image. The drive goes when
  you start a program from another folder at the prompt, boot a system
  or mount something else in its letter, and saving the settings leaves
  it out.

The log has a `[wrapper]` line for each. Nothing on your disk changes,
and a DLL that isn't on the list loads as before.
`bypass_wrappers=false` in `[emulator]` turns all of this off: there is no
music CD, and a wrapper loads where any other DLL beside the game would.
A DLL that the built-in Windows has too, such as WINMM.DLL or DDRAW.DLL,
loads from the game's folder only if the game names that folder, so most
games have no music from such a wrapper with this off either.

Files that a release changed the game itself to use are not on the list,
as the game doesn't start without them: `patch.dll` of Omikron,
`win32.dll` of Interstate '76 and `_inmm.dll` of Dark Reign and Dark
Reign 2.

You can mount such a folder yourself too, with
`MOUNT D "C:\GAMES\GAME\Music" -t cdrom`: a folder that holds nothing but
files named `Track02.ogg` and so on (Ogg Vorbis, FLAC, MP3 or WAVE), and
perhaps DxWnd's `tracklen.nfo`, is an audio CD.

## RetroAchievements

[RetroAchievements](https://retroachievements.org) has achievements,
leaderboards and rich presence (the line the site shows of what you are
doing) for many DOS games. Turn it on and log in on the settings window's
**Achievements** page; it keeps the site's token in `[achievements]`,
never your password. The page lists the game's achievements, which are
unlocked and how far along the others are, and its leaderboards.
Unlocks, leaderboards started and entries submitted show at the bottom of
the picture, and the value of a leaderboard being attempted in the
corner.

The site knows a game by the files of the zip (or `.dosz`)
it came in, so achievements are for games launched from their
[profiles](#game-profiles), and the profile says which version of the game
it is, in `[game]`:

```ini
[game]
name=Commander Keen 4
achievements=~/dos/archives/keen4.zip
```

`achievements` is the archive, relative to the `games` folder, or its hash
(32 hex digits). A zip dropped onto the window becomes a profile that
has its hash already; for other games, the Achievements page's
**Game's archive** row picks the archive and puts its hash in the profile.
Rust-DOS lays out the memory the MS-DOS sets read as they expect it:
the game's memory from 120h bytes below the
first program's PSP, so a game run from the prompt is where the sets
expect it. A game that isn't the first program (a TSR loaded before it)
may not be.

**Hardcore mode** (`hardcore`) takes effect when the next game starts:
states can't be loaded, rewind and the Cheats page are off, and unlocks
and leaderboard entries count as hardcore. Leaderboards only run in
hardcore mode, as in RetroArch. It is off while the debug server runs.
Loading a state or rewinding in softcore mode starts the achievements'
logic over, as they wait for their conditions to be false again.

## Mounting drives

If a program looks for `C:\GAME\PLAY.EXE`, make the folder that contains
`GAME` drive C:. For example, if the file is in `DOS Files\GAME`, start
Rust-DOS with `rust-dos --dir "DOS Files"`. To keep that choice, put
`C = "DOS Files"` under `[drives]` in the configuration file. A relative
path there starts at the folder containing the configuration file. The
settings window does the same: under **Ctrl+F12 > Drives**, press
**Enter** on C:, choose the folder and **Mount**, then press **F2** to
keep it for the next start.

At the DOS prompt, C: already has a folder. To change it as in DOSBox,
unmount it first. If C: is current, the prompt switches to Z:. Mount the
new folder and switch back to C:. Use a host path, since a path on the
old C: no longer works after you unmount it.

```dos
MOUNT -u C
MOUNT C "DOS Files"
C:
```

Unmounting closes open files on C: and leaves the drive empty and
read-only until you mount the new folder. The old folder stays on your
computer. To keep it available in DOS too, use `REMOUNT C D` instead of
`MOUNT -u C` if D: is free. For a folder on that drive, you can then use
`SUBST C: D:\GAME` and switch back with `C:`.

A save made while C: is empty restores it empty. Older builds reject
that mapping. In older saves an empty C: looks like an image held in
memory, so loading one keeps the current C: as before.

Dropping something onto the window uses it: a GOG game's folder or a DOSBox
configuration file is [imported](#game-profiles) as a game and launched, a
folder or hard disk image is mounted on the first free drive from D:, a CD
image goes into the CD-ROM drive (or a new one), a floppy image into A:,
and a program or batch file is started from its folder. A game's
[package](GAME-PACKAGES.md), a zip or 7z archive (or `.dosz`)
or a folder with a `rust-dos.conf` at its root, becomes a game profile
with the package as C:, read where it is, its changes in the game's saves
(see [Game profiles](#game-profiles)), and is launched. The package's
`rust-dos.conf` gives the profile its settings, drives, manuals and
commands, its paths from the package's root; without commands, a single
program to start the game (setup and install programs aside) starts, else
the prompt is left on C:. Dropping it again launches the same profile, and
`--import` and the Games page's Import row take packages too.

Dropping the same things onto the program's icon (Windows, and Linux
through its launcher) starts Rust-DOS with them, as the `PATH` argument
of [Command-line options](#command-line-options) says: a folder becomes
drive C:, the rest is used as dropped onto the window.

C: and the built-in Z: always exist, and so does X: with the Ultrasound
patches unless the configuration moves or removes it. Mount more drives at
the prompt:

```
MOUNT                                     list drives
MOUNT A ~/dos/floppy                      mount a host directory
MOUNT D ~/dos/cd -t cdrom -label GAMECD   same, with -t for the type
MOUNT D ~/game-files/my-game/disc.cue     mount a CD image
MOUNT D C:\GAME\CD\GAME.CUE               the same, by its DOS path
MOUNT A disk1.img disk2.img               floppy images; Ctrl+F4 changes disks
MOUNT A disk*.img                         the same, with a wildcard
MOUNT C ~/dos/hdd.img                     a hard disk image as C:
MOUNT -u A                                unmount (MOUNT A -u too)
A:                                        switch to drive A:
```

`MOUNT` takes DOSBox Staging's syntax, in which MOUNT took in `IMGMOUNT`:
the options can go anywhere on the line, and `IMGMOUNT` is the same
command, so the batch files made for either work unchanged. An image is
looked for by its DOS path first (`C:\GAME\CD\GAME.CUE`, or `GAME.CUE` in
the current directory) and then as a host path, and a directory on the host
first. A wildcard in the last part of a path (`disk*.img`, `CD\*.CUE`)
mounts the files that match as a list, in natural order (`DISK2` before
`DISK10`). Relative host paths are relative to the emulator's working
directory, or with `-pr` to the configuration file's folder. `-ide 1m`
to `2s` puts the image on an IDE channel of a booted system (see [Booting
a disk image](#booting-a-disk-image)). DOSBox's `-freesize` and CD-ROM
access options are taken and ignored. A drive number instead of a
letter (`MOUNT 2 hdd.img`) mounts an image for the BIOS alone, as in
DOSBox (see [Booting a disk image](#booting-a-disk-image)). `MOUNT /?`
lists the options. Each drive keeps its own current directory, as in DOS.

The type of a drive is the word after the path in `[drives]`, or `-t` at
the prompt:

| Type | Behaves like |
|---|---|
| `hdd` or `dir` (default) | A fixed disk. BIOS unit 80h and up. A host folder shows DOS a 1 GB disk of 16 KB clusters with 512 MB to 1 GB free, which drops as files are written; the built-in Windows sees more (see [docs/builtin-windows.md](docs/builtin-windows.md)). A folder with more than 400 folders or 20,000 files in it, such as a whole disk of the host, counts as 64 MB in use, and what programs write to it. The folder is judged when a program first asks for the free space, and stays as it was judged while it is mounted. A save state loaded after a restart of rust-dos has it judged again. |
| `floppy` or `fdd` | A removable 1.44 MB disk whose free space reflects its files. |
| `cdrom` or `iso` | A read-only drive that programs detect through MSCDEX (INT 2Fh AX=15xxh) and as a remote drive. From a CD image it is a whole disc: raw and cooked sector reads, the volume descriptors, the table of contents, and audio tracks that play through the Sound Blaster mixer's CD volume. From a directory, only its files are available, and a directory with more than 400 folders or 20,000 files shows as a full disc of 333,000 sectors. A directory that holds nothing but audio files named `Track02.ogg` and so on is an audio CD (see [Wrappers beside a game](#wrappers-beside-a-game)). |

`-ro` makes any drive read-only.

A zip, 7z or `.dosz` archive is a drive with its files, read
from the archive where it is: a stored file as it is wanted, a compressed
one decompressed in memory the first time it is opened (a 7z file with
the others of its solid block). An archive whose files are all in one
folder has that folder as the drive's root, and a `.dosz` with a
`<parent>.parent` file in it has the parent archive's files under its own.
An archive of a disk or CD image (its one CUE sheet or image, and no
programs) mounts the image instead, but as C:, which can't be a CD-ROM
drive, an archive of a CD image has its files. A path into an archive
(`game.zip/CD/GAME.CUE`, `game.zip/CD`) mounts the image or folder there,
and a list of images can be in one archive. An archive can't be written:
without `-overlay` the drive is read-only, and with it the changes go to
its folder, a disk image's to a delta file there. A game profile's
archives always get one (see [Game profiles](#game-profiles)).

`-overlay DIR` leaves a host directory as it is: what DOS writes, creates,
renames or deletes on the drive goes to `DIR` (made if it isn't there),
and the drive shows the directory with those changes. A file is copied to
`DIR` when it is first written, and one deleted from the directory is
listed in `DIR/.rust-dos-deleted`. Deleting `DIR` takes the drive back to
the directory as it is. DOSBox's `MOUNT C DIR -t overlay` gives the
directory mounted as C: the overlay `DIR`, and an imported DOSBox
configuration keeps it. A booted system's [shared
disks](#booting-a-disk-image) write their changes to the overlay too.
`MOUNT` lists where each drive's changes go.

A floppy or hard disk image with `-overlay DIR` is left as it is too: what
is written to it goes to `DIR/<image name>.rdelta`, the same kind of delta
file a hard disk image has beside it without `-overlay` (see [Disk
images](#disk-images)). That makes one image the base of many setups, a
Windows 95 install with each game's changes in its own folder:

```
MOUNT 2 win95.img -overlay saves/carmageddon
MOUNT 2 win95.img -overlay saves/fury3
```

Two images with one file name (`Disk 1/GAME.IMG` and `Disk 2/GAME.IMG`)
can share the folder: the second one's changes go to
`GAME.IMG.2.rdelta`.

An image in an archive gets a delta file in the overlay folder in the
same way (one copied there whole by an older Rust-DOS is still used).
`-inplace` and `-overlay` can't be given together.

A: and B: are always floppy drives, whatever type the mount gives, and
can't hold a CD or a partitioned hard disk image. Programs see them the way
they see a real 1.44 MB drive: in the BIOS equipment word and CMOS, as
INT 13h units 0 and 1 with the diskette parameter table of INT 1Eh, as
removable drives, and with a 1.44 MB diskette's layout in the drive
parameter block and IOCTL 440Dh (device type 07h, FAT12), or a disk image's
own layout. A disk on B: alone makes a two-drive machine with A: empty.

Host files and directories whose names aren't valid 8.3 names get short
names the way Windows 98 SE makes them: the start of the name and the first
number that makes a short name no other entry has, given in sorted order per
directory. `Day Of The Tentacle.BIN` and `Day Of The Tentacle.cue` are
`DAYOFT~1.BIN` and `DAYOFT~1.CUE`. Both the long and the short name open the
file. So does the short name DOSBox gives it, `DAYOFT~2.CUE` for the cue
sheet, where no other entry has that name: DOSBox configurations, and
programs installed with older versions of rust-dos, may name files that way.

### Another C:

To have a folder of your own as C:, or the whole of your computer's C:\,
and keep the drive that is C: at the start under another letter:

1. Open the settings window (**Ctrl+F12 > Drives**) and press **Enter**
   on C:.
2. Change **Drive** to a free letter, such as D:, and press **Enter**.
   The old C: is D: now, and C: is empty.
3. Press **Enter** on the empty C:, choose the folder or type `C:\`, and
   **Mount**.
4. Press **F2** to keep both for the next start.

In the configuration file these are two lines:

```ini
[drives]
C="C:\"
D="C:\Games\rust-dos\dos"
```

If you don't want the old C: at all, press **Del** on it in step 1 and go
on with step 3, or leave out the `D=` line.

A folder mounted this way is the real one: what a DOS program writes or
deletes on C: is written or deleted on your disk. With the whole of C:\
mounted, that includes Windows and your documents. To keep them safe, set
**Read-only** to yes in the dialog (`-ro` after the path), or give **Write
to** a folder for the changes (`-overlay DIR`), which leaves the disk as
it is.

`[autoexec]` in your own `rust-dos.conf` can mount any folder too, with
`REMOUNT C D` and then `MOUNT C C:\`. Use either those or the lines under
`[drives]`: **F2** saves the drives there, and from then on the commands
in `[autoexec]` find both letters taken and only print errors. The file
`C:\AUTOEXEC.BAT` can mount only what is in the drives that are there
already: any DOS program can write that file, and could give itself the
rest of your disk at the next start ([What programs can
mount](#what-programs-can-mount)). DOS programs can't write to your
`rust-dos.conf`.

### CD images

A CD image always makes a read-only CD-ROM drive, labelled with the disc's
volume name unless `-label` says otherwise. It can be a CUE sheet (`.cue`,
GOG's `.ins`, GOG's `.bdn` for BloodNet, or a file of any other name that
is at most 64 KiB and reads as a sheet; with BINARY, MOTOROLA or WAVE
files, any number of tracks and gaps), a CD image in MAME's compressed CHD
format (`.chd`, as `chdman createcd` makes them; its data and audio tracks,
decompressed as they are read), a BlindWrite 5 or 6 image (the `.b5t` or
`.b6t` descriptor, with its `.b5i` or `.b6i` data files and the `.b00`,
`.b01`... BlindWrite split them into, beside it), a CloneCD image (the
`.ccd` descriptor that CloneCD and DiscImageCreator write, with the `.img`
of the same name beside it; discs of one session, data tracks stored
unscrambled), an Alcohol 120% image (the `.mds` descriptor, version 1 as
Alcohol 120% writes it, with its `.mdf` data file beside it; a CD's, of
any number of sessions), or a bare image of a data track in 2048, 2336 or
2352-byte sectors (`.iso`, `.bin`, `.img`, GOG's `.gog`). The data track
can be ISO 9660 or High Sierra, the format of discs mastered before ISO
9660. Audio tracks can be Ogg Vorbis, FLAC or MP3 files (FILE ... MP3, OGG
or FLAC, or WAVE as many sheets call them), and WAVE files at other rates:
they are decoded to CD audio as they play. Programs run from the image as
from any other drive. DOS programs see the disc's ISO 9660 names as
MSCDEX shows them, using 8.3 aliases for longer names. Built-in Windows
uses the disc's Joliet names where present. On ISO 9660 discs without
Joliet, it shows the original primary names, including names longer
than 8.3.

An image of whole 2352-byte sectors (a BIN, a CHD, a CloneCD image, or a
BlindWrite or Alcohol 120% image read in raw mode) keeps each data
sector's EDC, and a sector whose EDC doesn't match its data reads as a
drive reads it: as an error (MEDIUM ERROR, unrecovered read error, on the
IDE drive; a CRC error through MSCDEX, and a data error when DOS reads a
file over it). Some copy protections, SafeDisc 1 among them, master such
sectors on purpose and refuse to run when reading them succeeds, so an
image as Redump or CloneCD makes it passes their check, and an ISO of the
same disc fails it. Sectors with an EDC of 0, which tools that turn an ISO
into a BIN leave, aren't checked.

CopyLok (CodeLok) discs have a band of a few hundred to a few thousand
such sectors. Redump's images keep them as redumper writes a sector it
couldn't read, with sync and header and 55h bytes for the rest, so their
EDC fails and they read as errors. Opening an image of a CopyLok disc
says so in the log, from the mark the protection leaves in the primary
volume descriptor, and warns when the image keeps only 2048 bytes of
each sector (an ISO), which can't pass the check.

A stored sector of a data track that is all zeros, its sync included,
or that doesn't start with the sync, reads as the same error as a sector
whose EDC doesn't match, from the track's INDEX 01 on. Every data sector
on a disc starts with the sync, by which a drive finds it. Dumpers that
don't keep a sector they couldn't read as redumper does write zeros in
its place, or the bytes the drive gave for it. The pregap before
INDEX 01 reads its zeros and its sectors without the sync, as some dumps
keep it that way, and the sectors of a gap that the image doesn't store
read as zeros.

READ CD MSF reads as READ CD does, from a starting minute, second and
frame up to, and without, an ending one, where sector 0 is at 00:02:00.

The first track's pregap, the two seconds before sector 0 (00:00:00 to
00:01:74, LBA -150 to -1), reads as a real drive reads a pressed disc's. The
drive doesn't reach its first 50 sectors, and reads the last 100. A CUE
sheet that keeps sectors of the pregap before track 1's INDEX 01, a CUE
sheet with a companion `<stem> (Track 0).bin` or `<stem> (Track 00).bin`
file beside it (logged when opened), and an Alcohol 120% or BlindWrite image
that keeps them before sector 0, give the stored sectors. Most images keep
none of it. Two settings choose how the other sectors of those 100 read
then: `-pregap` on a CD drive's line (or `MOUNT`'s), and `cd_pregap` in
`[emulator]` for every CD drive whose line doesn't have `-pregap`. Both
take:

* `zeros`: each reads as a sector of the track's mode with zero data, as
  they did from the pressed disc that a real drive was tested with.
* `unreadable`: they fail, as other sectors a drive can't read do.
* `auto`, the default: what is known of the disc decides, and where nothing
  is, the program that reads them.

With `auto`, this decides for each sector, the first that applies:

1. The record of the pregap, `<stem>.pregap.json`, which disc-archiver
   writes beside a CUE sheet. A sector that it has as `empty` reads with
   zero data, and one that the dump's drive didn't return (`failed`) or
   returned with errors (`damaged`) fails. One with `data` reads from the
   `(Track 0).bin`. Without that file it fails for every program, in place
   of data that isn't there.
2. An image that keeps some of the pregap: the sectors before those it keeps
   read as zeros.
3. The program. The discs of SafeDisc 2.80 and later are taken to hold data
   there, which the image lost, so the sectors fail for a game with that
   protection (The Sims 2, IGI 2: Covert Strike). They read as zeros for a
   game with an earlier SafeDisc and for every other program.

The log file says what the record has when the disc is mounted. It also says
why a record isn't used: one that isn't whole, is in a version of the format
that Rust-DOS doesn't know, or is another image's, whose first track has
another length. `zeros` and `unreadable` don't look at the record. It counts
for every program and in a booted system too.

Where the program decides, the log file says what it got and why, once it
reads the pregap. Rust-DOS finds the version in the program that the
built-in Windows starts, so a sector of which nothing is known reads as
zeros in a booted system, such as a Windows 98 image, and for DOS programs.
If a game with SafeDisc 2.80 or later crashes as it starts or asks for its
disc there, try `unreadable`.

```ini
[drives]
D="~/game-files/game/disc 1.cue" cdrom -pregap unreadable
```

`cd_pregap` is what the almanac takes and gives for a game, as it never
stores drives. A drive's `-pregap` wins over it, `-pregap auto` too. A
change of `cd_pregap` reaches the discs in the drives at once.

```ini
[emulator]
cd_pregap=unreadable
```

The IDE drive also reads each sector's subchannel: READ CD returns it after
the sector (raw P-W, formatted Q, or R-W), and READ SUB-CHANNEL reports the
Q at the head (where audio plays, or else the last sector read or sought)
and the disc's catalog number. A BlindWrite or Alcohol 120% image read with
subchannel (2448-byte sectors) keeps what the disc had, deliberately bad Q
included, and so does a subchannel file beside a CUE sheet, CloneCD
descriptor, Alcohol 120% descriptor or bare image: a file in the same
folder, named as the sheet, the descriptor or one of its data files, with
the extension `.sub` (CloneCD's and DiscImageCreator's, each channel's 12
bytes after the one before, from sector 0) or `.subcode` (redumper's, raw
and interleaved, from the lead-in on), 96 bytes a sector. Which of the two
layouts a file has, and where it starts, is found from the Q positions in
it, whatever its extension. A file whose size isn't whole sectors, or whose
Qs don't put the disc's sectors where its tracks have them, is left alone,
and the next one named so is looked for. A file that stops before the disc
ends, or starts after sector 0, gives the sectors it has, and the others get
P and Q made from the layout. Where an Alcohol 120% image keeps subchannel
of its own, that is read, and the file only for the sectors it keeps none
of. The log file says which file is read, or why one found isn't. A dump
made with redumper or DiscImageCreator writes its subchannel to such a file:
keep it beside the CUE sheet, under the sheet's name, or beside
disc-archiver's `.mds`, under its name. A CUE sheet with only its BIN files
has no subchannel of the disc's own. For other images and sectors the drive
makes P and Q from the disc's layout, with R-W empty. A Q whose CRC is bad
reads back as it is through READ CD, and READ SUB-CHANNEL reports the
layout's position in its place, as a drive keeps the last good one. MSCDEX's
Q channel reports the same position. The catalog number and the tracks' copy
and pre-emphasis flags come from a BlindWrite descriptor, a CloneCD
descriptor's CATALOG and control bits, or from a CUE sheet's CATALOG and
FLAGS, and both the IDE drive and MSCDEX report them; the flags also come
from an Alcohol 120% descriptor. The data position measurement (DPM) that
BlindWrite keeps in its descriptor or a `.bwa` file, and Alcohol 120% in its
descriptor, says where the pressed disc had its sectors, and the drive takes
the time to reach them there when it times a read. Reads on the IDE drive,
and ASPI requests with an event on the built-in Windows, take the time a 40x
drive takes to move its head, wait for the sector to come round and read it
([#630](https://github.com/dividebysandwich/rust-dos/pull/630)), or the
drive `cd_speed` sets; without DPM data the sectors lie on a pressed disc's
usual spiral. Copy protections such as SecuROM 4.8 time reads to check where
sectors are.

#### CD-ROM speed

`cd_speed` in `[emulator]` gives the CD-ROM drives a real drive's speed:
`max`, the default, or `1x` to `72x` (`2x` or `2`), every speed 86Box
offers. At `max` the IDE drive is the 40x drive above, and DOS's, MSCDEX's
and the built-in Windows' reads take 1 ms of emulated time each, or none if
the sectors are those of the last read, or the 64 after it once a program
reads on. The built-in Windows also keeps the last 1.25 MB it read of
files. A Windows program's long read is made in pieces of 16 or 32 KB. The
millisecond is for programs that time a read and divide by what it took, as
Betrayal in Antara does. With a speed, these take the time a drive of that
speed takes, from where its head last was, and once the drive is done with
what it was reading before:

- DOS's reads, by handle and by FCB, MSCDEX's sector reads and seeks, and
  the built-in Windows' file calls, CopyFileA included. A read that goes
  on in the sector the last one ended in reads only the sectors after it,
  as MSCDEX keeps the last sector it read in its buffers (`/M`).
- A program's start, and a DLL's load: what its loader reads. DOS's EXEC
  reads an EXE file's load module, not what follows it, such as a
  self-extracting archive's data or a bound DOS extender's program, which
  the program reads itself. Windows reads the headers and the code and
  data of an NE or PE file at the load, where Windows 3.1 and 95 read
  some of them later, as the program first uses them.
- A video's or a sound's open on the built-in Windows: what a player
  reads to open it, an AVI file's headers and index or a WAVE file's
  format. The frames and samples it plays take no time (#3746).

- Drives up to 12x keep the spiral passing at their speed everywhere on the
  disc (CLV): 75 sectors a second at 1x, 150 at 2x. Faster ones spin at a
  constant rate (CAV) that reaches their speed at the outer edge, and read
  the inside of the disc at about 40% of it.
- A seek takes what the drives' data sheets give for a random access over
  a third of the disc, half a turn's wait included: 360 ms at 1x (Apple
  CD-300), 295 ms at 2x, 190 ms at 4x (Sony CDU-77E), 160 ms at 8x (Sony
  CDU-311), 105 ms at 12x (Plextor PX-12TS), and 85 to 100 ms from 16x to
  72x; speeds between two of them on a line over the speed's logarithm.
  A read that goes on from the last one needs no seek, and the drive's
  read-ahead keeps the last 64 sectors.

A DOS program waits for its read with interrupts on, as on a slow hard disk
(below). On the built-in Windows, the thread that read waits, and the
others run; a Win16 task keeps the turn, so the other tasks wait too, but
its timers' and sound devices' functions are called meanwhile, as Windows
3.1 calls them at interrupt time. A program that Windows starts waits for
what its start read before its first instruction. A
game made for a slow drive, which plays its opening, videos or sounds by
its reads, wants the speed it was made for in its own settings, such as
`cd_speed=2x` for one of 1993.

[docs/copy-protection.md](docs/copy-protection.md) says which image a
protected disc needs, and which protections run.

### Disk images

A floppy or hard disk image holds a FAT12, FAT16 or FAT32 file system that
programs read and write like any other drive's; what they write to a hard
disk image goes to a delta file beside it (below), and what they write to a
floppy goes into the image. A FAT32 drive mounts at any `dos_version`, as
programs reach its files through DOS; the functions of before FAT32 (INT 21h
AH=36h, 1Ch) report no more than just under 2 GB of it, as MS-DOS 7.1 does,
and the FAT32 functions tell the rest (see `dos_version`). An image whose
size is a floppy disk's (160 KB to 2.88 MB, as in DOSBox's table), or named
`.vfd`, `.flp`, `.360`, `.720`, `.1200` or `.1440`, is a floppy, anything
else a hard disk: an image of a whole disk with a partition table, whose
first FAT12 or FAT16 partition (else its first FAT32 one) is the drive, or
of a single volume. The hard disk's geometry comes from its partition table
or boot sector; where it can't, `-chs C,H,S` (or DOSBox's `-size 512,S,H,C`)
gives it. `-t floppy` or `-t hdd` overrides the choice, and an image file
that can't be written, or `-ro`, makes a write-protected disk. `MOUNT C
hdd.img` puts a hard disk image in place of C:'s directory.

A hard disk image mounted without `-overlay` is left as it is: what is
written to it goes to `<image>.rdelta` beside it (`win98.img.rdelta` for
`win98.img`), 64 KB at a time, and the rest is read from the image. Every
run that mounts the image, from any configuration, takes up the same
delta file, so the disk is as the last run left it, as an image written
in place would be. State files of a system booted from it keep only its
changes (see [Booting a disk image](#booting-a-disk-image)). The log, and
the console at startup, name the delta file each image writes to.
Deleting the delta file takes the disk back to the image.

Other programs (an emulator, a disk tool, a loop mount) see the image
without the changes. To write them into the image:

```
COMMIT C:
rust-dos commit ~/images/win98.img
```

`COMMIT` takes a drive mounted from an image, by letter or disk number,
while no booted system has it, and mounts it again over the image with
the changes in it. `rust-dos commit IMAGE` does the same from the host's
shell, for an image no running Rust-DOS has mounted; `--delta FILE` names
a delta file elsewhere, such as one in an overlay folder. Both delete the
delta file, and save states of the disk from before no longer load. A
commit cut short (a crash, a power cut) leaves the delta file marked: a
mount refuses it, and the next commit finishes it.

The delta file is made for its image, and holds the image's size,
modification time and a hash of its first MB and last 64 KB. If the image
changes after (put in anew, or written by another program or with
`-inplace`), the delta file no longer fits it: it is set aside as
`<image>.rdelta.stale-<time>`, the log says so, and the disk is the image
as it is now. An image that was written in place before simply gets a
delta file over it on its next mount.

What that means for the usual tasks:

- To start a disk again from the image, delete its delta file
  (`<image>.rdelta` beside the image, or in the `-overlay` folder).
- To keep several setups over one image (a clean install, and a copy of
  it for each game), mount it with `-overlay DIR`, a folder for each
  setup: each gets its own delta file there. A new folder starts from the
  image as it is; to start a setup from another one, copy that one's
  delta file into the new folder, under the same name. Without
  `-overlay`, every configuration that mounts the image shares the one
  beside it. A `COMMIT` of one setup writes the image the others are
  over, so their delta files no longer fit it and are set aside.
- To back up a setup, copy its delta file while no run has the image
  mounted; the image needs copying only once.
- To move a setup to another folder or machine, copy the image and its
  delta file together, with the image's modification time kept (`cp -p`,
  Explorer, `robocopy`, and `rsync -t` from rsync 3.1 keep it; a plain
  `cp` doesn't, and an older rsync keeps only the seconds). The time has
  to match to the nanosecond, so a copy to a drive that keeps times less
  exactly (FAT32, exFAT, or NTFS for an image from Linux or macOS)
  doesn't fit, and neither do the save states of a system booted from
  it. `COMMIT` the changes into the image before such a move; the save
  states from before don't load after it either.
- To give the disk to another program, or to share the image with its
  changes in it, `COMMIT` it first.

`-inplace` writes the image itself, and state files then keep a whole
copy of the disk. It leaves out a delta file that is beside the image,
which the log tells: once the image is written, those changes no longer
fit it, so `COMMIT` them first to keep them. A floppy image and one in an
archive (which takes `-overlay`) have no delta file either, nor does an
image where no file can be made beside it, which the log tells. A
read-only mount (`-ro`, or a file that can't be written) makes no delta
file, and shows the changes of one that is there.

86Box's 86F floppy images (`.86f`, found by their contents whatever their
name) mount like the others. They hold each track's FM or MFM bit cells,
which are decoded into the disk's 512-byte sectors, the geometry coming
from the tracks. A sector written is encoded back into its track in the
file, so the image stays an 86F image (in memory, as from an archive or the
web page, the changes stay with its sectors, and it downloads as an
`.img`). A sector whose data doesn't match its CRC reads with INT 13h's
CRC error (10h) and a missing one isn't found (04h), as a real drive
reports them, and so does a booted system's floppy controller. The built-in
DOS has no controller, so copy protections that depend on its timing don't
see them there; sectors of other sizes aren't kept, and weak bits read the
same each time. The image's write-protect flag write-protects the disk.

The BIOS sees the images as disks: INT 13h reads and writes their sectors by
cylinder, head and sector and reports their real geometry, and DOS's absolute
disk read and write (INT 25h/26h) reach the sectors of the volume. Programs
that check for their original disk with these find what's on the image.
Drives from host directories have no sectors; INT 13h reports success for
them without reading anything, which passes simple presence checks.

### Changing discs

**Ctrl+F4** changes the CD or floppy in a drive while a program runs. A
message says which one is in, as in "D: disc 2 of 3" or "D: Tactics CD,
disc 2 of 2". When a game starts from a disc that has others, a message
names the key once. Which disc Ctrl+F4 puts in depends on the drive:

- **The disc is one of a set.** Images in one folder whose names differ
  only in the disc's number, such as `Game (Disc 1).cue` and
  `Game (Disc 2).cue` or `disk1.img` to `disk5.img`, are one. A number
  without such a word before it, as in `gk2-1.iso`, counts only for CDs
  whose volume labels have it too. Mount any of them, and Ctrl+F4 goes
  through all of them in order.
- **The disc isn't.** A small window lists the other images of its folder,
  and those of the same game in the folders beside it. **Enter** puts the
  selected one in, *Pick another file...* finds one elsewhere, and
  **Left** and **Right** go to the other drives. Once every disc of the
  folder was in, Ctrl+F4 changes them without asking.
- **You mounted a list of images** (`MOUNT A disk1.img disk2.img
  disk3.img`, `MOUNT A disk*.img`, or the same in `[drives]`). Ctrl+F4
  changes every drive with a list to its next disk, as in DOSBox, and
  leaves the other drives alone.

The other discs aren't found for an image in an archive, or for one that a
batch file mounts from a drive with an [`-overlay`](#mounting-drives)
folder: pick them with *Pick another file...*, or mount a list.

A drive without a list is changed by itself: the one that was read or
changed last. You can also drop an image on the window while a program
runs. It goes into the CD-ROM drive (a floppy into A:), and the disc that
was in it stays among those Ctrl+F4 changes, as after a change on the
settings window's Drives page (there, a disc inside an archive doesn't).
Saving with **F2** keeps the drive as you mounted it, and once a game
started from the Games page has ended, the drive has the disc from before
it again.

In the [libretro core](libretro/README.md), Ctrl+F4 changes only the
drives mounted from a list. The frontend's *Disc Control* changes them too
([Changing discs](libretro/README.md#changing-discs)).

Files a program has open keep reading the disk they were opened on, and
INT 13h's disk change line tells the program another disk went in. A CD
image that you change in the settings window or with `MOUNT`, or unmount,
keeps its open files too, so an installer that asks for disc 2 and then
for disc 1 again goes on where it was.

### New disk images

`MAKEIMG` makes an empty disk image, as DOSBox Staging's command does,
once you answer Y to where it will go:

```
MAKEIMG floppy.img -t fd_1440kb -label MYDISK   a 1.44 MB floppy
MAKEIMG hdd.img -t hd -size 500                 a 500 MB hard disk
MAKEIMG C:\IMAGES\HDD120.IMG -t hd_120mb -d     in a DOS directory
MOUNT D hdd.img                                 then mount it
```

`-t` is the kind of disk: a floppy (`fd_160kb`, `fd_180kb`, `fd_320kb`,
`fd_360kb`, `fd_720kb`, `fd_1200kb`, `fd_1440kb`, `fd_2880kb`), a hard
disk of a preset size (`hd_20mb`, `hd_40mb`, `hd_80mb`, `hd_120mb`,
`hd_250mb`, `hd_520mb`, `hd_1gb`, `hd_2gb`), or `hd` with `-size` in MB
or `-chs C,H,S`. A floppy gets the layout DOS's FORMAT gives it; a hard
disk a partition table with one active partition from its second track,
whose file system is FAT12 up to 16 MB, FAT16 up to 2 GB and FAT32 above,
with clusters as small as that allows. `-fat 12`, `-fat 16` or `-fat 32`
and `-spc` (sectors per cluster) choose for themselves, `-label` names the
volume, and `-noformat` leaves the image all zeros. The file is a host
path (relative to the directory rust-dos started in, `~` for the home
directory), or with `-d` (`-writetodos`) a DOS path on a drive mounted
from a host directory. An existing file stays unless `-force` is given,
and one a drive has mounted always does. A FAT32 partition is of type 0Bh
within the BIOS's 1024 cylinders (8 GB) and 0Ch past them; MS-DOS reads it
from version 7.10 (Windows 95 OSR2) on. The boot code
says the disk has no system until one is put on it; a hard disk's loads
its active partition's boot sector, as FDISK's does.

### Disk speed and noises

By default disks are as fast as the host. As in DOSBox Staging,
`hard_disk_speed` in `[emulator]` slows hard disks down to those of the
mid-1990s (`fast`, ~15 MB/s), the early 1990s (`medium`, ~2.5 MB/s) or the
1980s (`slow`, ~600 kB/s), and `floppy_disk_speed` floppies to extra-high
(`fast`, ~120 kB/s), high (`medium`, ~60 kB/s) or double density (`slow`,
~30 kB/s). Reading, writing, opening and loading files and INT 13h and INT
25h/26h sector transfers take that long in emulated time; the machine runs
on meanwhile, so music and animations don't stop. These settings don't apply
to CD-ROMs, which `cd_speed` slows (see [CD-ROM speed](#cd-rom-speed)): at
its default the IDE CD-ROM drive takes a real drive's time of its own (see
[CD images](#cd-images)), and CD reads through MSCDEX or the built-in
Windows' file functions take 1 ms each at most.

`hard_disk_noise` and `floppy_disk_noise` in `[sound]` add the drives'
noises, with DOSBox Staging's recordings: `seek-only` plays the heads
moving on each access, and `on` adds a hard disk spinning up and humming
and a floppy's motor running while it is in use. They sound best with a
disk speed below `maximum`.

## Booting a disk image

`BOOT` starts a system of its own from a disk image, as DOSBox's command
does: MS-DOS, Windows 95 or another system a PC boots.

```
IMGMOUNT C ~/images/win95.img    the hard disk
BOOT -l C                        boot from it
BOOT disk1.img disk2.img         floppies in A:, Ctrl+F4 changes them
```

The built-in DOS steps aside: memory is cleared, the BIOS is all that is
left, and the boot sector of the disk in the drive `-l` names (A: by
default) runs. The BIOS has what such systems look for: the disks through
INT 13h with its extensions, the keyboard's buffer, the memory map (INT 15h
E820h), a Plug and Play BIOS, APM 1.2, and with an S3 card or a 3dfx one a
PCI BIOS. BIOS services work in virtual-8086 mode and through the page tables of
the system that calls them. The first two floppy drives are always there,
empty or not; hard disk images are the drives C: and D:.

A drive number instead of a letter mounts a disk image for the BIOS alone,
as DOSBox's `IMGMOUNT 2 hdd.img` does: 0 and 1 are the floppy drives (INT 13h
units 00h and 01h), 2 and 3 the first two hard disks (80h and 81h). The
image needs no DOS file system: a booter game's floppy, a blank hard disk
to install a system on, or one with a file system DOS doesn't read. It has no drive letter, and takes its unit
before A:, B: or the hard disk drives, which fill the hard disk units it
leaves. `BOOT -l 2` boots from it, and so does `BOOT -l C` where C: isn't a
disk image; `-fs none` with A: to D: means the numbers 0 to 3, and `MOUNT -u
2` unmounts it. The built-in DOS's programs reach it through INT 13h too.
`BOOT booter.img` puts a floppy without a file system in unit 0 this way.

```
IMGMOUNT 2 ~/images/linux.img          a hard disk DOS can't read
IMGMOUNT 0 install1.img install2.img   floppies to install from
BOOT -l A
```

The hard disks are ATA disks on the IDE channels of the booted machine as
well, the same images INT 13h reads and writes: the first (80h) the
primary channel's master (ports 1F0h-1F7h and 3F6h, IRQ 14), the second
its slave. A system's own IDE driver (Windows 9x's 32-bit disk access,
Linux, a DOS ATA driver) finds them there, by LBA or by cylinder, head
and sector with no more than 16 heads (1024/64/63 for INT 13h is
4096/16/63), and the CMOS lists them as the user-defined type 47. A CD
image or folder mounted as a CD-ROM drive
(`MOUNT D ~/game-files/my-game/disc.cue`) is an ATAPI CD-ROM drive on
the secondary channel's master (ports 170h-177h and 376h, IRQ 15), and
without one there is an empty drive (see below). Windows 95 finds the
channels through the Plug and Play BIOS with its own driver, reads the
disc and plays its CD audio; Ctrl+F4 or another `MOUNT` changes the
disc, and Windows notices. With more than one CD-ROM drive, the first
drive letter with a disc is the one.

MOUNT's (and IMGMOUNT's) `-ide 1m`, `1s`, `2m` or `2s` puts the disk or CD-ROM
drive on the primary or secondary channel's master or slave instead, as
DOSBox-X's `-ide` does; the others take the free places. A hard disk past
the fourth place, or on a channel whose IRQ a sound or network card has,
stays with INT 13h alone. `ide_hard_disks=false` in `[emulator]` leaves all
hard disks to INT 13h, as before rust-dos had IDE disks.

Windows 95 and 98 take a disk over with their 32-bit disk access only once
they have seen the BIOS drive it through the IDE ports: starting, they trap
the ports and call INT 13h. So INT 13h's reads and resets, where the ports
are trapped, go through the port accesses a BIOS makes (select the drive,
READ SECTORS, wait, read the data) on their way out, as DOSBox-X's
`int13fakev86io` has them, and otherwise leave the disk's registers as
such a BIOS does, which Windows for Workgroups' 32-bit disk access checks.
The first start of a Windows installed without the IDE controller finds it
as new hardware and asks to restart; after that, **System Properties** →
**Performance** shows the hard disk without "MS-DOS compatibility mode".

Booted systems have a floppy controller enabled by default for images
mounted as A: and B: (or disks 0 and 1). Their own floppy drivers can read
and write those images directly. Changing a disk with Ctrl+F4 or
`IMGMOUNT` signals a disk change to the guest system. The built-in DOS
continues to access floppy images through INT 13h.

The first start of a Windows installed without the floppy controller finds
it as new hardware (**Standard Floppy Disk Controller**) and may ask to
restart; after that, **System Properties** → **Performance** no longer lists
A: and B: as using "MS-DOS compatibility mode". If it doesn't find it, run
**Control Panel** → **Add New Hardware** and let it detect the hardware.

Set `floppy_controller=false` in `[emulator]` to disable the controller
and leave floppy access to the BIOS (INT 13h). The controller uses ports
3F0h–3F5h and 3F7h, IRQ 6 and DMA channel 2. Transfers without DMA are
not supported.

### Operating systems by name

Hard disk images of installed systems in the `os` folder of rust-dos's
configuration folder (`~/.config/rust-dos/os` on Linux, `os` beside the
executable in a portable install; the libretro core's `system/rust-dos/os`) can be named
without their path or extension: `IMGMOUNT C WIN98SE` mounts `win98se.img`
(or `.vhd`) where no file of that name is in the folder MOUNT starts from,
and so does `REMOUNT WIN98SE C`. `REMOUNT` alone lists them. In a game
profile, whose drives keep their changes apart (`overlay=true`), each game
gets the image's changes in its own delta file, and the image stays as it
was installed.

VHD images can be fixed, dynamic (growing as they are written) or
differencing: the changes to another VHD, its parent, which is looked for
by the name the image gives it, beside it and then in the `os` folder
(see [an operating system](GAME-PACKAGES.md#an-operating-system) for
packages that ship a game's install this way).
A `.vhd` mounts like any other hard disk image, and a zip or `.dosz` that
holds one mounts it. The settings window's Drives page makes new ones
(**Create a disk image...**, **Format**).

An archive (`.dosz`, `.zip`, `.7z`) or a folder in the `os` folder is a
system of files rather than a disk image, Windows 3.1 say, which runs on
rust-dos's DOS: `REMOUNT WIN311 C` mounts `win311.dosz` as C:, and a game
package's `os=win311` puts the system on C: and the game on D:. An image
of the same name comes before it. It can't be booted or mounted by
number.

`REMOUNT C D` moves C: to D: and leaves C: empty. A system booted from an
image then mounted on C: can use D: as its shared disk (see below). Run
`MOUNT` first to find a free letter. If D: is taken, use a free letter
in its place in the REMOUNT and SUBST commands below.

To make a game's folder the root of C:, run these commands at the DOS
prompt or in `[autoexec]`:

```dos
REMOUNT C D
SUBST C: D:\GAME
C:
```

`SUBST E: C:\GAMES\KEEN` makes a folder a drive of its own. Writes go
where the folder's drive puts them (a game's changes folder for an
archive). `SUBST E: /D` takes the drive away again. Removing C: this way
leaves it empty. When a game ends, the drives it changed this way are as
they were.

### Host folders in a booted system

A booted system reads disks, not the host's folders, so a folder mounted
as a drive reaches it as a disk made from the folder: as a CD it can have
at any time, or as a hard disk it gets when it boots and whose changes go
back into the folder.

**As a CD.** A folder mounted on a CD-ROM drive letter goes into the
booted system's CD-ROM drive as a disc: ISO 9660 with Joliet names, so
Windows 95 sees the long names and DOS the 8.3 ones. Mount it while the
system runs (the settings window's Drives page, or `MOUNT E ~/stuff -t
cdrom` before booting), and Windows notices the new disc. The disc is what
the folder held when it went in; Ctrl+F4, or R on the Drives page, puts it
in again with what the folder holds now. Its files are read from the host
as the system reads them, so a big folder takes no memory. The booted
system has one CD-ROM drive: `boot_cdrom=true` in `[emulator]` (the
default) gives it one even with no CD mounted at the boot, on the first
free letter from D:, and a CD mounted on any letter later goes into it
while it is empty. With `boot_cdrom=false` it has one only when a CD is
mounted as it boots.

**As a hard disk.** A folder mounted on D: to Y: as a hard disk
(`MOUNT D ~/share`) is a hard disk of a system booted with it: a FAT16
disk of 2 GB made at the boot with the folder's files on it, long names
and all, which DOS, Windows 3.1 and Windows 95 read. It comes after the
disk images (C: stays 80h; D: is 81h) and is an ATA disk on the IDE
channels like them. When the system shuts down (Windows' **Shut Down**),
what it created, changed and deleted on the disk goes into the folder;
S on the Drives page (or `POST /api/drive/sync` of the debug server)
copies its new and changed files while it runs, without deleting or
emptying any, as its caches may not have written everything yet, and so
does quitting Rust-DOS while it runs, or closing or restarting the content
in RetroArch. What the host changes in the folder while the system runs
reaches the disk at its next boot. A file both changed keeps the host's
version, and the system's goes beside it as `name (from guest).ext`; a file
the host changed is never deleted. Windows' Recycle Bin stays on the disk.
The folder may hold up to 1536 MB, which the disk holds in memory; files
whose names FAT can't have are left off it (the log says which). `-noshare`
keeps a folder for the built-in DOS alone, and `-share` shares C: too; a
folder mounted `-ro` is shared, but nothing goes back into it. A shared
drive can't be unmounted while the system runs. Save states and rewind keep
the disk and what was copied back with the system: loading an older state
takes the disk back, and files copied into the folder since stay there.

```
MOUNT D ~/share          Windows 95 has it as a hard disk
MOUNT E ~/downloads -t cdrom
IMGMOUNT C ~/images/win95.img
BOOT -l C
```

### Booting at startup

A disk image in `[drives]` with `-boot` boots whenever Rust-DOS starts,
after the `[autoexec]` lines (which can mount more for it) and in place of
`C:\AUTOEXEC.BAT`, as `BOOT -l` with its drive would:

```ini
[drives]
C=~/images/win95.img -boot
```

The settings window's Drives page sets it too: the mount dialog's
**Auto-boot**, saved with F2 like the other drives. One drive boots at a
time; marking another takes it from the one before. B on the Drives page,
or the dialog's **Boot**, boots a drive's image right away instead, while
no program runs (over a booted system, it starts over from that disk).
`--no-boot`, or a game profile launched at startup, starts at the DOS
prompt without booting.

Turning the machine off (Windows' **Shut Down**) brings back the DOS prompt;
restarting (Ctrl+Alt+Del, or Windows' **Restart**) boots the disk again. A
system booted from a floppy starts from the first hard disk when the floppy
drive is empty by then, as a PC that boots from A: and then C: does.
Changes to the hardware settings wait for the prompt.

What the system writes to a hard disk image goes to its delta file
(`<image>.rdelta` beside it, or in the [`-overlay DIR`](#mounting-drives)
folder), and the image stays as it is until `COMMIT` writes the changes
into it (see [Disk images](#disk-images)); with `-inplace` it goes into
the image. [Save states](REFERENCE.md#save-states) and rewind keep the disks
in step with the system's memory: in a run, the disks go back with a
state through a journal of what the system wrote over (the last 256 MB of
it), and a state file keeps each disk beside it, which loading it puts
back:

- A disk with a delta file keeps only its changes: a copy of its delta file
  as it was at the state (`slot1.C.rdelta` for `slot1.state`, or
  `slot1.2.rdelta` for the disk mounted as 2), a few MB to a few hundred for
  a Windows session. Its header names the image, with the image's size,
  modification time and a hash of its first MB and last 64 KB. The changes
  go back only over that image, with its changes in a delta file again. With
  no image in that drive (a folder as C:, or nothing), the drive is mounted
  as the state had it. A load over an image that is gone, has changed (a
  `COMMIT` since changes it), or is mounted with `-inplace` is refused, and
  the message names the drive and the image. So is one over a disk mounted
  read-only (`-ro`), unless it has the state's contents already.
- Any other disk (`-inplace`, a floppy) is copied whole (`slot1.C.img`,
  which takes no room where the filesystem shares data between files), and
  for an image of 64 MB or more the log says how big the copy is.

What the state has of a disk goes back only into the file that its system
wrote to: the image, or the delta file, by its path. So a state of one game
doesn't replace the changes of another over the same Windows image, or
another floppy. If the drive writes to another file, the load is refused
before anything is written, and the message names both files. A few others
are taken:

- a delta file without changes: to load a state into a copy of its image, or
  without touching what you have, mount the image with `-overlay` and a new
  folder. Once the system has written there, the state needs another new
  folder;
- the same delta file at another place, as when you move or rename the
  folder with your games, if there is none at the old place any more. Each
  delta file has a number of its own for that, which states of older
  versions don't have. A copy of the folder has the same number: if you play
  on in a copy, and rename or delete the first folder, a state of the first
  replaces what the copy has, as an older state of the same game would;
- an image with the same contents as the state's copy, and a floppy with
  those that the image had when it was mounted for the run that saved the
  state, if that image isn't at its old place any more. So a game that you
  moved still loads its states if its floppies weren't written to since.

If the system wrote to the right file after the state was saved, a load
takes these changes back, since the state's memory belongs to the disk as it
was.

The browser's slots can't hold disks and refuse a booted system's state.

### Windows 95

A Windows 95 installed in DOSBox-X on its S3 card (`machine=svga_s3`)
starts as it would there, with the settings it was installed with:

```ini
[emulator]
machine=svga_s3
memsize=64
```

A DOSBox-X configuration's `IMGMOUNT` and `BOOT` lines work as they are,
such as these, which mount the Windows image by number and a CD on the
secondary IDE channel:

```
imgmount 2 win95.img -size 512,63,16,520 -t hdd -fs none
imgmount D game.iso -t cdrom -fs iso -ide 2m
boot -l c
```

The S3 driver shows the desktop up to 1024x768 in 32 bits per pixel with
its accelerated drawing and hardware cursor; the Sound Blaster 16 plays
Windows' sounds and FM music; the PS/2 mouse and APM work (Shut Down turns
the machine off). MS-DOS Prompts run in a window or full screen
(Alt+Enter), and **Restart in MS-DOS mode** works. Windows keeps the
hardware it was installed on in its registry, so an image installed on
other hardware may look for devices this machine hasn't.

Windows 95, OSR2 included, is the system the booted machine was built and
tried with, and Windows 98 SE runs too (see below). Windows 98 First Edition
and ME have no recorded run. The machine
has APM and no ACPI, and its Sound Blaster
is a legacy card that Windows finds at the resources [`[sound]`](#sound)
gives it (DOSBox-X's `sbtype=sb16vibra` is an ISA Plug and Play card).
`memsize` is capped by the CPU, at most 512 MB with `cpu=pentium_mmx` (see
[`[emulator]`](#emulator)).

### Windows 98

Windows 98 SE runs on the same machine, with a Pentium Pro or Pentium II
for its processor support:

```ini
[emulator]
machine=svga_s3
cpu=pentium_ii
memsize=128
```

An image installed in DOSBox-X (archive.org has such packs, with their
`dosbox.conf`) starts as it is, imported as a game or mounted by hand, and
one installed in another emulator, 86Box say, as well. Windows finds this
machine's IDE and floppy controllers as new hardware at its first start and
asks to restart; an image installed elsewhere also asks for the Windows 98
CD for its drivers (mount it as a CD-ROM drive, or, where Windows can't read
it yet, copy its `WIN98` folder to `C:\WIN98` from the built-in DOS and
give Windows that folder). After that, **System Properties** →
**Performance** says the system is configured for optimal performance: the
hard disk and the floppy drives in 32 bits, the Sound Blaster 16 playing,
the S3 driver up to 1024x768 in 32 bits per pixel, MS-DOS Prompts,
**Restart in MS-DOS mode**, Shut Down, and save states.

A few things an image may bring with it:

* **All drives in MS-DOS compatibility mode:** Windows switches its IDE
  driver off for good when it fails once, as it can in other emulators,
  with the value `NoIDE` in the registry key
  `HKEY_LOCAL_MACHINE\System\CurrentControlSet\Services\VxD\IOS`.
  Delete the value with `regedit` and restart.
* **The network card:** Windows keeps the NE2000's port and interrupt as
  the image was set up with. Give rust-dos the same ones (`nicbase`,
  `nicirq` in [`[network]`](#network)), or change the adapter's resources
  in Device Manager to rust-dos's, and Windows gets its address from the
  router and reaches the internet.

To install Windows 98 SE on a new disk, make the disk with `MAKEIMG` (a
partition formatted FAT32, so Setup needn't partition and format it) and
boot the Windows 98 boot floppy with the CD in the CD-ROM drive:

```
MAKEIMG win98.img -t hd -size 2000 -fat 32
```

```ini
[drives]
0=win98boot.img floppy
2=win98.img
D=win98se.iso cdrom

[autoexec]
boot -l A
```

Choose **Start Windows 98 Setup from CD-ROM**. When Setup offers to make a
startup disk, cancel it and unmount drive 0 (the settings window's Drives
page, or the debug server): its restarts then start from the hard disk.
The installation takes about a quarter of an hour at full speed, and ends
on the desktop with everything above working. An empty disk image works
too: partition it with the floppy's FDISK (with the partition active),
restart and format it with FORMAT, then run Setup from the CD (`OEMSETUP`
in `D:\WIN98` on an OEM CD). An OEM boot floppy lacks FORMAT.COM, which
`A:\EXTRACT /L A:\ A:\EBD.CAB FORMAT.COM` puts on the floppy.

## Networking at a glance

Rust-DOS has two separate pieces of networking, and most people only ever
need the first one:

| You want to | You need | Setup |
|---|---|---|
| Play a DOS game in multiplayer (Doom, Duke Nukem 3D, Warcraft 2, Descent, C&C) | the **IPX driver** and a **room** | join a room, then pick the game's IPX option |
| Play a serial or modem game with one other player | a **room** | join a room, then pick the game's null modem or modem option |
| Play a DirectPlay game (Moto Racer, most Windows 9x games) on the built-in Windows | a **room** | join a room, then pick the game's IPX or TCP/IP connection |
| Browse the web, telnet, FTP or IRC from DOS, Windows 3.x or Windows 9x | the **NE2000 network card** | `ne2000=true`, plus a driver in the guest |
| Play a network game on a Windows 9x image, or share files between two Windows guests | the **NE2000 network card** and a **room** | both of the above |

### The words

* **IPX** is the network protocol most DOS games used for multiplayer on
  1990s office networks. Games don't care whether there is a real network
  behind it, only that an IPX driver answers. The built-in DOS has one,
  so you don't load `IPX.COM`, `IPXODI` or anything else.
* A **room** is a virtual network cable between rust-dos instances.
  Everyone in a room is on the same network, as PCs plugged into one hub
  would be. Instances in different rooms don't see each other. A room has
  a name (`lobby` unless you choose one) and maybe a password.
* A **relay** is the program that holds the rooms and passes traffic
  between their members. Any rust-dos can be one (`LAN HOST`, or *Make
  room* in the settings window), and so can `rust-dos-relay` on a server.
  The public relay at `relay.rust-dos.com` is one that anyone can use.
  If you have used DOSBox, the relay does what an `IPXNET` server does,
  but the protocol is different: DOSBox and rust-dos can't play together.
* The **NE2000** is an emulated network card, a real piece of hardware
  that guest systems need a driver for. A system you boot from a disk
  image (Windows 95, Windows 98, a DOS with its own network setup) only
  sees a network through this card, never through the built-in IPX
  driver.
* The **router** is a small home router built into each rust-dos. It
  sits between the NE2000 and your computer's own internet connection.

### What the relay does and doesn't do

The relay only passes network packets (Ethernet frames) between the
members of a room, the way a network switch does. It doesn't hand out IP
addresses, it isn't a name server, and it doesn't connect anybody to the
internet. Your internet traffic never goes through it.

All of that is the job of the router in your own rust-dos:

```text
  guest system (Windows 95, DOS with mTCP, ...)
        |
    NE2000 card ─────┬────────────── room on a relay ─── other players' instances
        |            |               (LAN traffic only)
  IPX driver ────────┘
  (built-in DOS)
        |
  router in this rust-dos:  DHCP  10.0.2.15 for the guest
        |                   DNS   10.0.2.3, asks your computer's resolver
        |                   NAT   the guest's connections become your computer's
        v
  your computer's internet connection
```

* **DHCP:** the router gives the guest its address: 10.0.2.15, with the
  router at 10.0.2.2 and the name server at 10.0.2.3. Leave the guest's
  network settings on "obtain an address automatically" (DHCP or BOOTP).
  In a room, each instance's router hands out a different address
  (10.0.2.20 plus the member number), so guests in one room don't clash.
* **DNS:** the router's name server looks names up with your computer's
  own resolver, so whatever names your computer finds, the guest finds.
* **NAT:** the guest's TCP connections and UDP packets are made by
  rust-dos as ordinary connections of your computer. No administrator
  rights, network bridge or TAP device are needed. 10.0.2.2 stands for
  your computer itself: with `hostaccess=true` in
  [`[network]`](#network), a web server on your computer's port 8080 is
  `http://10.0.2.2:8080/` in the guest
  ([What programs can reach](#what-programs-can-reach)).

What the router doesn't do:

* **No incoming connections from the internet:** nothing outside can
  connect to a server in the guest, and there are no port forwards.
  (Players in the same room can connect to each other's guests, since
  they are on the same LAN.)
* **No ping to the internet:** only the router's own addresses (10.0.2.2
  and 10.0.2.3) answer pings. A ping to a web site getting no reply
  doesn't mean the internet is down; try a browser or `HTGET` instead.
* **IPv4 only**, and name lookups for IPv4 addresses only, which is all
  programs of the time ask for.
* **Modern HTTPS doesn't work** in browsers of the time, which is a
  limit of the browsers, not of rust-dos. See [Network card](#network-card).

### Ports and firewalls

Rooms use UDP port 21213. To find rooms on your home network, rust-dos
broadcasts to that port, so a firewall on the computer that hosts the room
has to let UDP 21213 in. Joining the public relay only sends from your computer, so
it works behind a home router without any setup. Hosting a room for
players elsewhere on the internet (`LAN HOST`, then they `LAN JOIN` your
address) needs UDP 21213 forwarded to your computer in your router; the
public relay or `rust-dos-relay` on a server avoids that.

### Which systems can use what

| System | IPX games | Internet (TCP/IP) | LAN with other instances |
|---|---|---|---|
| Built-in DOS | built-in IPX driver | NE2000 + packet driver + mTCP or similar | IPX; TCP/IP over the NE2000 |
| Windows games on the built-in Windows | DirectPlay's IPX and TCP/IP connections, both over the built-in IPX driver | not yet | DirectPlay sessions |
| Windows 3.1 started from the built-in DOS | DOS games in a DOS box: no IPX (see below) | NE2000 + packet driver + WINPKT + Trumpet Winsock | TCP/IP over the NE2000 |
| Windows for Workgroups 3.11 with its own network setup | its own IPX over the NE2000 | its own NE2000 driver and TCP/IP-32 | its own networking over the NE2000 |
| Windows 95/98 booted from an image | its IPX/SPX protocol over the NE2000 | its NE2000 driver and TCP/IP | its networking over the NE2000 |

The built-in IPX driver belongs to the built-in DOS and to the built-in
Windows's DirectPlay: inside Windows 3.x, and in systems booted from a
disk image, games need that system's own IPX over the NE2000. The steps
for each system are under [Network card](#network-card).

Tested so far: IPX games between instances (Doom, Heretic, Descent);
DirectPlay on the built-in Windows between two instances (a race of
Moto Racer's demo; and in a room of the public relay, one on IPX and one
on TCP/IP, the demos of Age of Empires and Midtown Madness from finding
the game to playing it, and Monster Truck Madness 2's lobby); the
internet from DOS with mTCP, from Windows 3.11 with Trumpet Winsock and
Netscape, and from Windows 95 with Internet Explorer. Not tested yet:
Windows 95's IPX against the built-in IPX driver, two Windows guests on
one LAN, and Windows for Workgroups' own TCP/IP-32. Reports are welcome.

## Playing over a LAN

rust-dos instances on different computers play DOS games over IPX as PCs
on one network would. The instances join a room of a relay, which passes
the network traffic of each on to the others over UDP; no network driver
or special privileges are needed on the host. One instance on the
network can host the relay, or the public relay at `relay.rust-dos.com`
can, or a server of your own:

```text
LAN HOST                      on one computer
LAN JOIN                      and on the others, on the same network
LAN JOIN /ONLINE /ROOM:doom   or on every computer, at the public relay
LAN JOIN 203.0.113.7          or at the host's address, over the internet
```

The settings window (Ctrl+F12) finds rooms too: *Find or make a LAN
room* on its Network page lists the rooms on this network (those of
every instance there that hosts a relay), or with Tab those online at
the relay `relay` names, the fullest first, narrowed down as a search is
typed. Which one it shows is *LAN rooms* on the page (`online`), on this
network unless set otherwise. Enter joins the room selected, asking for
its password if it has one; *Make room* (or Ins) makes one, with a
password or open to all, and joins it: on this network, on a relay this
instance hosts, as `LAN HOST` does. While the instance hosts the room it
is in, the browser shows that room instead: its players, *Leave*, after
which the one there longest hosts it, and *Disband*, which ends it for
everyone.

Then start the game's network play as usual (for Doom and Heretic,
`IPXSETUP -nodes 2`). `LAN` shows where the instance is: the IPX driver,
the room, the members in it and the round trip to the relay.

* **The IPX driver** is Novell's interface in the built-in DOS (INT 2Fh
  AX=7A00h), installed with the first `LAN HOST` or `LAN JOIN` unless
  `ipx` in [`[network]`](#network) says otherwise. It works for DOS
  programs and for protected-mode games that call it through their DOS
  extender, such as Descent (Doom and Heretic reach it through
  IPXSETUP), and it carries the built-in Windows's DirectPlay (below).
  It is not there for systems booted from a disk image, nor for programs
  inside Windows 3.x.
* **`LAN HOST [port]`** relays rooms on a UDP port (21213 unless given)
  and joins one. `LAN STOP` stops relaying. Over the internet, that port
  has to reach the host through its router.
* **`LAN JOIN [host[:port] | /LOCAL | /ONLINE]`** joins a room at a
  relay, and makes the room if it isn't there. Without an address it is
  where `online` in [`[network]`](#network) says: at the first relay that
  answers on this network (the default), or at the relay `relay` names
  (`relay.rust-dos.com` unless set); `/LOCAL` and `/ONLINE` ask for one
  or the other. It waits a few seconds for the room (a key stops waiting;
  joining goes on). The instance keeps its place with keepalives, and
  joins again when the relay comes back after a restart. `LAN LEAVE`
  leaves.
* **`LAN LIST [host[:port] | /LOCAL | /ONLINE] [/ROOM:text]`** lists the
  rooms of a relay, or on this network those of every relay that
  answers, the fullest first, with their players and whether they want a
  password; with `/ROOM:text`, those with the text in their names.
* **Rooms** keep several games on one relay apart: `/ROOM:name`, or `room`
  in `[network]` (default `lobby`); a name with spaces goes in quotes,
  `/ROOM:"doom 2 dm"`. A room is there while anyone is in it. The instance
  that makes a room gives it a password with `/PASSWORD:text` (or
  `password`), and everyone joining after has to know it; a relay with a
  password of its own (`LAN HOST /PASSWORD:text`, `rust-dos-relay
  --password`) wants that one for all its rooms instead. Instances prove
  they know a password without sending it, and a relay keeps only a key
  made from it, never the password itself. Nothing else crossing the relay
  is encrypted: whoever can watch the traffic of the instance that made a
  room can join it.
* **The host** of a room is the instance that made it, and once that one
  leaves, the one there longest. `LAN DISBAND` ends the room for everyone
  in it, who aren't let back in for a minute; only the host can. `LAN`
  shows who is in the room, by `player` in [`[network]`](#network), or as
  "Player" and a number without one.
* **What goes over the relay** is Ethernet frames: the IPX driver's
  packets are on the same LAN as the network cards of other instances, in
  the frame type `ipxframe` sets (Ethernet II by default), where the IPX
  protocol of a system booted with a card can take them.

### DirectPlay games on the built-in Windows

Windows 9x games played with `windows=builtin` find each other through
DirectPlay, Windows' own multiplayer library, which the built-in Windows
has: its sessions go through the room like the IPX driver's packets do.
Join a room, start the game on each computer, and pick its network play:

* The game lists two connections, **IPX Connection For DirectPlay** and
  **Internet TCP/IP Connection For DirectPlay**, as Windows 98 does with
  both protocols installed. Either works, and players may pick different
  ones: both are the room underneath. A host address the game asks for
  with TCP/IP isn't needed, and isn't used.
* One player makes the game (the game's *Create*, *Host* or *New game*);
  the others see it in the game's list of sessions, with its players, and
  join it. Every member of the room sees every session hosted in it.
* When the player who made the game leaves, a game that asked for it
  (DPSESSION_MIGRATEHOST) goes on with another host; otherwise the others
  go on playing, and no one can join any more. A player whose instance
  stops answering is taken out of the game after 20 seconds.
* Before a room is joined, sessions are found in this instance only. The
  first game that picks a connection installs the IPX driver; with
  `ipx=false` there is none, and the sessions stay in the instance.
* Messages a game sends as guaranteed arrive in order, whatever the
  relay's UDP loses; the others are sent once, as on a real network.
* DirectPlay's protocol here is rust-dos's own: a game on a Windows 95 or
  98 image in another instance doesn't see these sessions, nor these
  games its. The lobby (games started by a lobby program such as the
  Zone) isn't there.
* Games that play through DirectPlay 8, DirectX 8's, find no connection
  for network play yet, and play alone.

### Serial and modem games

Games that play over a serial cable or a modem (Doom's and Heretic's
SERSETUP, Descent, Warcraft, Duke Nukem 3D, Command & Conquer) play
between the first two players in a LAN room: joining a room is all it
takes, for IPX and serial games alike. A third player and later ones
aren't linked; `LAN` says so. The port that goes to the other player is
the first `modem` or `nullmodem` in [`[serial]`](#serial), COM2 by
default; set the game up for that port, at any speed.

* **Null modem games** (Doom's `SERSETUP -com2`, Descent's *Establish
  null-modem link*) just start on both computers. On a `nullmodem` port
  each end's DTR is the other's DSR and DCD, as over a cable. A `modem`
  port works too: what a game sends that isn't an AT command goes to the
  other player, and the modem is online to them until the game ends.
* **Modem games** set the modem up with AT commands and dial. Any phone
  number calls the other player in the room (`SERSETUP -com2 -dial 555`
  on one computer, `-answer` on the other), whose modem rings; `ATA`
  answers, or `ATS0=1` beforehand answers the first ring.
* **Hosts on the internet:** a number with a dot, a colon or a letter in
  it is a TCP address, port 23 unless given: `ATDT bbs.example.com` or
  `ATDT 192.0.2.7:5000`. With `modemlisten` another rust-dos, or
  DOSBox's modem, can call this one. To call a program on this computer,
  give it a number in your [`[phonebook]`](#phonebook), such as
  `555-0100 = localhost:2323 raw My other DOS`, or set `hostaccess`
  ([What programs can reach](#what-programs-can-reach)).
* **The phonebook:** a number in it calls a bulletin board on the
  internet instead of the other player, by telnet: `ATDT 555-0101` dials
  Level 29. Rust-DOS knows a few boards that are still running; the
  settings window's *Modem phonebook* (Serial page) lists them, fetches
  more from rust-dos.com when you ask it to, and copies the command that
  dials one. Numbers of your own go in [`[phonebook]`](#phonebook).
* **A call sounds and takes as long as a real one:** the modem's speaker
  plays the dial tone, the number as touch tones (`ATDT`) or pulse clicks
  (`ATDP`), the other end ringing, and a real modem's handshake, about 25
  seconds in all; CONNECT comes when the handshake ends. A host on the
  internet dials a seven-digit number of its own. `ATM0` turns the speaker
  off, `ATM3` keeps it quiet while dialing, and `ATL0`..`ATL3` set its
  volume; the call takes as long either way. `modem` in
  [`[mixer]`](#mixer) is its volume in the mix. A key during the dialing
  or the handshake ends the call.
* The modem knows the usual commands: `ATZ`, `AT&F`, `ATE`, `ATV`, `ATQ`,
  `ATH`, `ATA`, `ATO`, `ATD`, `ATP`, `ATT`, `ATL`, `ATM`, `ATI`,
  `ATS0=`..`ATS15=` and `ATSn?`,
  `A/`, and the escape `+++` with a second's pause before and after; it
  answers the settings of error correction and compression with OK.
* The link is reliable and in order over the relay's UDP, and needs a
  relay that knows serial links (the relay of a rust-dos with serial
  ports, or its `rust-dos-relay`); `LAN` says when the relay is older. The
  settings window's room browser shows which player the link goes to.
* The BIOS (INT 14h) and DOS's `COM1`-`COM4` devices go through the
  ports too: `ECHO ATDT555 > COM2` dials.

### What programs can reach

A program in the machine can reach the internet and the other computers
of your home network, as any program you run on this computer can:
bulletin boards and friends' computers are what the modem and the network
card are for. That includes devices such as your router with its settings
page.

It can't reach this computer itself, by any of its names and addresses,
10.0.2.2 included: the network card's connections are refused, and the
modem gets NO CARRIER. A web server or a database that you run for your
own use often asks for no password, and a game you downloaded has no
business there. Rust-DOS says so over the picture when a program tries,
once until DOS is back at its prompt; the log has each port. Virtual
machines and containers on this computer count as other computers. Packets
for every computer of your network, such as one to 192.168.1.255, aren't
sent.

LAN rooms don't go by this: `LAN HOST`, `LAN JOIN` and `LAN LIST` work
between two rust-dos on one computer as between two computers, also when
a program runs them.

To let programs reach a server on this computer, write `hostaccess=true`
under [`[network]`](#network) in your own configuration file and start
rust-dos again. For the modem alone, put the address in your own
[`[phonebook]`](#phonebook) and dial its number. A game's configuration
can do neither. Even then, programs don't reach the [debug
server](docs/llm-debugging.md) of their own rust-dos, but that of another
one on this computer can be among the services this opens.

### A relay on a server

A relay on a server lets players meet over the internet without setting
up their routers, as the public one at `relay.rust-dos.com` does.
`rust-dos-relay` is a small program of its own, beside rust-dos in the
Windows, macOS and Linux packages except the AppImage, that needs neither
a display nor SDL or a sound library (to build it alone: `cargo build
--release --no-default-features --bin rust-dos-relay`, which needs neither
SDL's development files nor ALSA's).
`rust-dos --relay [PORT]` does the same without starting the emulator.

* `--port` is its UDP port (default 21213), which the server's firewall
  has to let in, and `--bind` the address it listens on (default all).
* `--name` is the name room browsers and `LAN LIST` show.
* `--password` gives all its rooms one password, for a relay of your
  own. Without it, the one who makes a room decides whether it has a
  password.
* It prints joins, leaves and wrong passwords with the time. It holds up
  to 1000 members, 200 in a room and 32 from one IP address.

On Linux with systemd, a service keeps it running
(`/etc/systemd/system/rust-dos-relay.service`, then `systemctl enable
--now rust-dos-relay`):

```ini
[Unit]
Description=rust-dos LAN relay
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/bin/rust-dos-relay --name "rust-dos public relay"
DynamicUser=yes
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

### Network card

`ne2000=true` in [`[network]`](#network) puts an NE2000 in the machine,
the network card every DOS packet driver, Windows for Workgroups and
Windows 95 know, at ports 300h and IRQ 10 unless set otherwise. It is on
the same LAN as the IPX driver: the cards of instances in one room see
each other's frames, as cards on one Ethernet would.

* **The internet:** the card sits behind a router of its own, as a PC
  behind a home router does. It hands out the address by DHCP (or BOOTP):
  the guest is 10.0.2.15, the router 10.0.2.2 and the name server
  10.0.2.3, which looks names up with the host's resolver. The guest's TCP
  connections and UDP traffic become the host's own, so it needs no
  special rights, and no setting. 10.0.2.2 is the host itself, for
  programs that you let reach it with `hostaccess`
  ([What programs can reach](#what-programs-can-reach)): a server on the
  host's port 8080 is then `http://10.0.2.2:8080/` in the guest. The
  router answers pings to its own addresses only.
* **DOS:** load the Crynwr packet driver, `NE2000 0x60 10 0x300`
  (software interrupt, IRQ, ports), from the Crynwr packet driver
  collection or FreeDOS's `crynwr` package. Programs that use a packet
  driver then work; with mTCP, `DHCP` sets it up, and `HTGET`, `TELNET`,
  `FTP` and `IRCJR` reach the internet.
* **Windows 3.x with Trumpet Winsock:** before Windows, load the packet
  driver and the Crynwr collection's WINPKT (`NE2000 0x60 10 0x300`, then
  `WINPKT 0x60`). In Trumpet's setup, turn off its dialler's SLIP and PPP,
  set the packet vector to 60 and the IP address to `bootp` (in
  TRUMPWSK.INI: `ppp-enabled=0`, `slip-enabled=0`, `vector=60`,
  `ip=bootp`). Trumpet then gets its address from the router, and
  Netscape and the other Winsock programs reach the internet. A browser
  set up for a proxy of a dial-up service goes through that proxy, so
  turn it off in the browser's options if the proxy is gone. Trumpet
  doesn't give the packet driver back when Windows ends: to start Windows
  again with it, start rust-dos again first.
* **Windows 95:** in Control Panel, Network, add the adapter "Novell/Anthem",
  "NE2000 Compatible", and the protocol "Microsoft", "TCP/IP". In the
  adapter's properties (Resources), set the I/O address range 300-31F and
  the interrupt 10, as rust-dos has them. Windows copies its drivers from
  its setup files (CD or `C:\WINDOWS\OPTIONS\CABS`), restarts, gets its
  address from the router (`winipcfg` shows it), and Internet Explorer and
  the other programs reach the internet. Its IPX/SPX-compatible protocol
  is on the LAN of the room too; the built-in DOS's IPX driver sends
  Ethernet II frames, the frame type to give Windows' protocol for the two
  to meet.
* **Windows for Workgroups** has its own NE2000 driver for its network
  and for Microsoft's TCP/IP-32.
* **Web browsers** of the time speak plain HTTP and SSL 3.0 at most, which
  today's sites refuse: sites made for them, such as frogfind.com and
  theoldnet.com, and plain `http://` ones work.
* Instances in one [LAN](#playing-over-a-lan) room reach each other's
  cards as well, as PCs on one Ethernet do: TCP/IP between them (DirectPlay
  games, sharing files), and IPX/SPX. In a room, each router hands out an
  address of its own, 10.0.2.20 and the instance's member number (member
  2 gets 10.0.2.22), so the guests don't clash; a guest that got its
  address before joining gets the new one at its next start, or with
  `winipcfg` (Release, then Renew).

rust-dos's LAN is its own protocol: it doesn't reach DOSBox's IPX servers,
and `IPXNET` lines in imported DOSBox configurations are left out.

## 3D scene and VR

With `[vr] mode=desktop` (or `--vr-desktop`), the window shows the picture
on a screen in a 3D scene instead of filling it. With `mode=headset` (or
`--vr`), a VR headset shows the scene through OpenXR (SteamVR, Monado), and
the window shows the left eye's view. With no `scene`, the scene is a room
with the screen floating ahead and a small PC tower beside it, a dark floor
and a dark blue sky with an orange sunset.

The PC's lights are the machine's: the power light, the turbo light while
the CPU runs faster than 1000 instructions a millisecond (an XT's or a slow
AT's speed is below it), the hard disk light while a hard disk's files or
sectors are read or written, and the floppy drive's light while a floppy's
are.

With `spatial_audio` on, the left and right channels come from the
screen's left and right sides: turn your head (or the window's camera) and
the sound turns with the room; come closer and it gets louder. From where
the scene starts it sounds exactly as without the scene. It adds no delay
to the sound.

The picture goes on the screen through the [CRT shader](#crt-shaders), but
flat: the screen has its own shape. It is drawn at twice its size (1024 to
2048 pixels across) with smaller copies for the distance, so that scanlines
and masks don't shimmer as the view moves. Its light falls on what is in
front of it as a CRT's does in a dark room: the parts of the picture light
the room in their colours, a bright picture lights the keyboard and the
desk, a dark one leaves them dark, and things in front of the screen cast
soft shadows. 3dfx pictures drawn with OpenGL go on it too.

The scene's lights and the screen cast shadows, corners and gaps get less
of the light from all around (ambient occlusion), and the light bounces
around the room once or twice, the way a sunlit patch on a wall lights
the rest of it. The bounced light is worked out when the scene loads, the
first time in a second or so, and kept in `vr-cache` in the configuration
directory for the next start. The `quality` setting chooses how much of
this is done.

The keyboard and the mouse work as without the scene. The mouse points at
the screen through the camera: where the pointer is over the screen is
where the program's cursor goes, and off the screen it stays where it was.
A captured mouse (Ctrl+F10, Ctrl+Alt, a click) moves it as always.

While **Ctrl+Shift** is held, the mouse flies the window's camera instead,
and the machine sees neither it nor these keys:

| Input (with Ctrl+Shift held) | What it does |
|---|---|
| Moving the mouse | Look around |
| Dragging with the left button | Slide sideways and up and down |
| Dragging with the right button, or the wheel | Move ahead and back |
| Q / E (held) | Move down / up |
| Home | Back to where the scene starts; with a headset, center its view where you look |

### Scenes from Blender

[docs/vr.md](docs/vr.md) is the full guide to building rooms: the screen,
the speakers, the PC's lights, materials, exporting and checking a room.

A scene is a glTF 2.0 file. In Blender, File > Export > glTF 2.0:

* Format **glTF Binary (.glb)**, or glTF Separate with its files beside it.
* Include: tick **Custom Properties** if the screen is marked with one.
  Transform: **+Y Up** (the default). Mesh: **Apply Modifiers**.
* Lighting mode **Unitless** keeps lights about as bright as Blender's
  numbers; a scene's custom property `rustdos_exposure` scales all lit
  colours (1 by default).

The **screen** is the mesh whose object (or mesh) is named `screen`, or that
has the custom property `rustdos_screen` set to true or 1. Its UV map is
where the picture goes: unwrap it to fill 0 to 1 with the picture upright,
as an image texture would show it. Any shape works, flat or curved. The
picture keeps its proportions and is letterboxed in the screen's shape.

Optionally:

* An empty named `spawn` is where the eyes start, looking along the
  empty's front (Blender's +Y with no rotation). Without it, the first
  camera is, else a point 1.2 m above the origin looking along Blender's
  +Y.
* Lights (point, spot and sun, at most 8) light the scene; without any it
  is lit by the sunset. Materials take their base colour and emissive
  colour and textures (PNG or JPEG), alpha blend and clip, and double
  sidedness. An unlit material (Blender's "Background" shader exported as
  KHR_materials_unlit) shows its colour as it is, for baked lighting.
* The scene's custom property `rustdos_sky` set to false leaves out the
  sunset sky and its haze, for a closed room.
* Meshes named `led_power`, `led_turbo`, `led_hdd` and `led_floppy` (or
  with the custom property `rustdos_led` set to `power`, `turbo`, `hdd` or
  `floppy`) are the PC's lights: they glow in their material's emissive
  colour (or else its base colour) while lit, and not while dark.
* Empties named `speaker_left` and `speaker_right` are where the sound's
  channels come from, instead of the screen's sides.

A scene that can't be read, or has no screen, gives the test room
instead, and the log says why.

### VR headsets

The headset is driven through OpenXR, which needs the OpenXR loader: on
Linux, your distribution's `openxr` package (`libopenxr_loader.so.1`,
`libopenxr-loader1` on Debian and Ubuntu, which the `.deb` recommends), or
else the `libopenxr_loader.so.1` beside `rust-dos`, which the `.tar.gz` has
(all but the `-musl` one); on Windows, `openxr_loader.dll` beside
`rust-dos.exe`, which the `.msi` and the `.zip` have (built yourself, take
it from the Khronos OpenXR SDK's releases). The active runtime (SteamVR,
Monado, ...) draws with the window's OpenGL context, in one of three ways
(`[vr] graphics`):

* OpenGL through GLX (X11) on Linux and WGL on Windows, which SteamVR
  takes. With `--vr` and a runtime that takes it, rust-dos opens its window
  through X11, under XWayland on a Wayland desktop.
* OpenGL through EGL (`XR_MNDX_egl_enable`), which Monado takes, under
  Wayland too, or under X11 told to make EGL contexts.
* Vulkan (`XR_KHR_vulkan_enable2`), for a runtime that takes Vulkan only:
  each eye is still drawn with OpenGL, into an image Vulkan shares
  (`GL_EXT_memory_object_fd`), then copied into the runtime's. OpenGL and
  Vulkan must use the same graphics card and driver.

`auto` asks the runtime as rust-dos starts and tries what it offers in
that order; if one fails, the next is tried. Without a loader, runtime or
headset, the scene is shown in the window and the log says why.

What happened goes to `vr.log` in rust-dos's own directory (the run before
is kept as `vr.log.1`): what the runtime offers and which way was taken,
the eye size, the session's states, the controllers the runtime reports
(their interaction profiles), and every 10 seconds how the frames keep up
with the headset (late frames, time spent drawing). `--vr-probe` writes
what the runtime and OpenGL offer to `vr-probe.log` and the console, makes
a session each way it can, and quits: the first thing to run on a new
headset. Hands tracked without controllers point and pinch to click where
the runtime has `XR_EXT_hand_interaction` (not on Windows).

Where OpenGL can draw both eyes in one pass (`GL_OVR_multiview2`, as Mesa
has it, Zink on a Steam Frame included), the scene is drawn once for both,
straight into the headset's images; elsewhere one eye at a time. On a
standalone headset's own graphics chip (Adreno, Mali and the like), the
`auto` settings go easier on it: medium lighting, no ambient occlusion,
2x multisampling, 72 Hz, and as much of each eye's image drawn as there is
time for (see `[vr] resolution`). `vr.log` says which, and every 10
seconds how long the graphics chip takes for a frame, by pass. A standalone
headset runs rust-dos on its own desktop or as a Steam shortcut; started
over SSH without one, rust-dos refuses to take the headset's display.

The eyes start where the scene's `spawn` is: the view is centered on your
head the first time the headset shows the scene. Ctrl+Shift+Home, the
controllers' menu button held for a second, or **Center the view where you
sit now** on the settings window's VR page centers it again where you are
and look. The `scene_scale`, `seat_*` settings fine-tune it from there.

The headset is drawn on a thread of its own, at the headset's rate (90 Hz
and the like), with the newest picture the machine finished: a long
moment of the machine's (a program loading, the recompiler at work)
doesn't make the headset miss frames, and the view follows your head
whatever the machine does. The window shows the left eye's view at the
window's own rate. The machine's own frame rate, 70 Hz for VGA, judders a
little against the headset's.

The controllers (Index, Touch, Vive, Windows Mixed Reality and any that
SteamVR maps to them; SteamVR's controller binding settings change them)
with `controllers=both`:

| Control | What it does |
|---|---|
| Trigger, on the hand last pulled with | Points a laser; where it meets the screen is the mouse, the trigger its left button |
| Grip, on the pointing hand | The mouse's right button |
| Thumbsticks (Vive: trackpads) | The joystick's two sticks |
| A / B (right), X / Y (left) | The joystick's buttons A, B, X, Y |
| The other hand's trigger and grip | The right trigger is button A, the right grip B, the left trigger X, the left grip Y |
| Menu (Index: left thumbstick click) | Opens and closes the settings window, which the laser clicks in; held a second, centers the view |

The controllers are the first gamepad, so a game's [gamepad
mapping](#gamepad-mappings) maps them too: the grips are its shoulder
buttons and the triggers its triggers. With `controllers=pointer` they only
point and click; with `gamepad` both hands are the gamepad, triggers and
grips included. Keyboard and mouse input go to the window, which has to
keep the focus.

### The VFX1 headset

With [`[vfx1]`](#vfx1) `enabled=true`, the machine has a Forte VFX1: the
VIP card at `VIPPORT` and the VFX1.COM driver's interface on INT 33h,
which games find without a driver of their own. Its head tracker and
CyberPuck are your headset and right controller. The VFX1 itself lies on
the desk of the 3D scene, beside the joystick.

In the headset, take the VFX1 with the grip button and bring it to your
face, whichever way round: it goes on as it comes to your eyes (or as
you let go of it near them). The room goes away, each eye sees the
picture the game draws for it, ahead of it wherever you turn, on black,
as the VFX1's two screens showed it, and your head is the game's head
tracker, level and ahead where you were as you put it on. To take it
off, grip next to your head and pull it away, then put it down or throw
it; it goes on again only once it has been away from your head. Should
it come to rest out of reach, on the floor, it is back on the desk.
While you wear it, the controllers are a gamepad and point at nothing;
the right controller is the CyberPuck as well, its tilt the puck's and
its trigger, grip and A button the puck's three buttons.

Start a game with its VFX1 switches:

| Game | Command | Notes |
|---|---|---|
| Descent (1.4 and later) | `DESCENT -vfx -vfxtrak` | Set `steer=true`. Enter re-centres the head, Shift+F7 swaps the eyes, Shift+F6 changes the detail |
| Descent 2 | `VR_type=1`, `VR_tracking=1` in DESCENT.CFG (its SETUP) | Set `steer=true`; see below for more pixels |
| Comanche 3 | `C3`; in flight, Video > Stereoscopic, then Alt+F12 | Interlaced 320x400, which `auto` shows as lines |
| Quake 1.08 | `VFX1QK QUAKE.EXE +vid_mode 7 +lcd_x 1` | VFX1QK from forte-vfx1-vr; `stereo=lines` |
| System Shock (CD) | `CDSHOCK`, VFX1 in its options | Full-screen view |
| MechWarrior 2 | VFX-1 under Cockpit Controls | Head tracking |
| Magic Carpet | `-vfx` | Head pitch and roll only |

[docs/vfx1.md](docs/vfx1.md) has how many pixels each eye gets in these
games, and how to get more. Descent 2 sets up its headset in DESCENT.CFG,
which its SETUP writes: `VR_type=1` is the VFX1, and draws 320x200 for each
eye, with the head tracker (`VR_tracking=1`). Its shutter glasses' setting
draws far more: with `VR_type=6` (LCDBIOS) and `VR_resolution=4` it draws
800x300 for each eye in an 800x600 mode (`3` is 640x240 in 640x480), which
the VFX1 shows through `stereo_bios`, though without its head tracker, which
Descent 2 reads only in its VFX1 setting.

Descent, Descent 2 and Comanche 3 were tried with rust-dos; the other games
are as the [forte-vfx1-vr](https://github.com/LeonG-ZA/forte-vfx1-vr)
project found them. Descent draws its heads-up display in the left eye only,
as it did on a VFX1. Without a headset, `RUST_DOS_VFX1_HEAD=yaw,pitch,roll`
(in degrees) holds the head turned, and `RUST_DOS_VFX1_DUMP=<folder>` writes
the eyes' pictures there as `left.png` and `right.png` once a second, to try
a game out; `RUST_DOS_VR_WEAR=1` starts with the VFX1 on.

## Command-line options

Options on the command line override the configuration file's settings for
that run; the settings window saves only what you change in it. `rust-dos
--help` lists them.

| Option | What it does |
|---|---|
| `-d, --dir DIR` | Make the host directory or disk image `DIR` drive C: (default: the configuration's C:, or the current directory); one that isn't there is an error. It reads no game profile: start a profile, with its CD images and commands, with `--game` |
| `PATH...` | Files or folders to open as if dropped onto the window, as dropping them onto the program's icon gives them: the first plain folder is drive C: (unless `-d` gives C:, or the configuration's C: is a disk image or a drive boots, when it is mounted on a free drive); images and other folders go in once the startup commands have run their own lines; a game, package, program or batch file starts at the prompt, one at a time. A path that isn't there is an error |
| `-c, --config FILE` | Use this configuration file (see [Configuration file](#configuration-file)) |
| `--no-config` | Read and create no configuration file |
| `--portable` | Use [portable mode](#portable-mode) for this run |
| `--log FILE` | Write the [log](REFERENCE.md#log-file) to `FILE` instead of `rust-dos.log` in the configuration directory; stop if it cannot be created |
| `--no-boot` | Start at the DOS prompt, without booting the disk image marked `-boot` in `[drives]` |
| `-s, --scale N` | The window scale factor, 1 to 16 |
| `--fullscreen` | Start fullscreen (`fullscreen=true`), whatever the configuration file or a game profile says; neither is changed |
| `--windowed` | Start in a window (`fullscreen=false`), whatever the configuration file or a game profile says; neither is changed |
| `--vrr` | Show frames at the machine's refresh rate, for a VRR display (`vrr`) |
| `--fps-cap FPS` | The most frames a second a program may show, `auto`, `off` or 10 to 240 (`fps_cap`, see [Frame rate cap](#frame-rate-cap)) |
| `--toadforce-identity NAME` | The card a ToadForce tells Windows programs it is, `geforce4_mx` (default) or `toadforce` (`toadforce_identity`, see [ToadForce](#toadforce)) |
| `--hidden` | Keep the window hidden; the picture is still drawn with OpenGL, the 3dfx card's with `voodoo_renderer=auto` or `opengl` included, for runs driven through the debug server (on a host without OpenGL 3, SDL's renderer and the software rasterizer draw it, as with a visible window) |
| `--audio-output OUTPUT` | What plays the sound: `auto`, `sdl` or `null` (`audio_output` in [`[mixer]`](#mixer)) |
| `--mute` | Start with the sound off, as Ctrl+F8 does: the sound device plays silence, and the debug server's stream and recordings keep the sound |
| `--vr` | Show the picture in a 3D scene in a VR headset ([`[vr]`](#vr) `mode=headset`) |
| `--vr-desktop` | Show the picture in a 3D scene in the window (`mode=desktop`) |
| `--vr-scene FILE` | The 3D scene, a glTF file from Blender (`scene`); on its own it means `--vr-desktop` |
| `--vr-graphics API` | How the headset's pictures get to OpenXR: `auto`, `gl`, `egl` or `vulkan` (`graphics`) |
| `--vr-resolution PERCENT` | The headset's eye images in percent of the recommended size, 30 to 150 (`resolution`) |
| `--vr-probe` | Write what the OpenXR runtime and OpenGL offer a headset to `vr-probe.log` and quit (with `--vr`, start after) |
| `--cycles N\|max\|auto` | The CPU speed (`cycles`) |
| `--core auto\|dynamic\|normal` | What runs the instructions (`core`) |
| `--game NAME` | Launch a [game profile](#game-profiles) by file name without `.conf` or by name. The `games` folder is beside the active configuration or in the [portable data folder](#portable-mode). |
| `--import PATH` | Import a game set up for DOSBox as a game profile, and launch it |
| `--debug-server [ADDR]` | Start the [debug server](REFERENCE.md#debug--remote-control-server) (default `127.0.0.1:8086`; port 0 takes a free port, printed on stdout) |
| `--exit-with-parent [PID]` | Quit when the process that started rust-dos ends, or the process `PID`, as `POST /api/control/quit` does, with exit code 4. A process that has ended already ends rust-dos at once (see [docs/llm-debugging.md](docs/llm-debugging.md#the-journal-what-happened-in-order)) |
| `--trace-capacity N` | Entries in the debug server's instruction trace (default 1,000,000) |
| `--deterministic` | Run on emulated time alone, so that the same input gives the same run every time: a fixed speed, a clock that starts at `--start-time`, and the debug server's input delivered at emulated times. With `--debug-server` the machine starts paused (see [docs/llm-debugging.md](docs/llm-debugging.md#deterministic-runs)) |
| `--start-time "YYYY-MM-DD HH:MM:SS"` | The date and time the clock starts at with `--deterministic` (default 1995-04-11 12:34:56) |
| `--unpaced` | With `--deterministic`, run as fast as the host can rather than at real time: each host frame runs one input tick (10 ms) of emulated time, or a sixtieth of a second while OpenGL draws a 3D card, and doesn't wait for the next. The run is the same as a paced one, and the debug server's requests are still taken between frames; while the machine is paused, a frame waits for the next request, or a frame's time at most. The sound is muted (see [docs/llm-debugging.md](docs/llm-debugging.md#deterministic-runs)) |
| `--input-script FILE` | Play an input script from the start: the events `POST /api/input/batch` takes, waits for the machine included (see [docs/llm-debugging.md](docs/llm-debugging.md#scripts-from-files-and-recording-the-windows-input)) |
| `--record-input FILE` | Record the window's keyboard and mouse input to `FILE` as an input script, written when rust-dos exits. With `--deterministic`, `--input-script FILE` replays it as the same run |
| `--relay [PORT]` | Relay [LAN](#playing-over-a-lan) rooms on this UDP port (default 21213) instead of starting the emulator |
| `--relay-password TEXT` | One password for all the rooms of `--relay` (without it, whoever makes a room gives it one or none) |
| `--no-run-lock` | Take no [run lock](#the-run-lock) (`run_lock=off`) |
| `--run-lock DIR` | Keep the run lock in `DIR`, and exit instead of running without it when it can't be taken |
| `--run-lock-exclusive` | Take the run lock exclusive, for a measurement: wait for the other runs to end, and keep new ones out while this one runs |
| `--run-lock-wait SECONDS` | Wait at most this long for the run lock, then exit with code 3 before opening a window (default 0, no limit) |

### The run lock

Scripts and agents that drive rust-dos often run several jobs on one
machine at once: emulator runs, builds, tests. Most of them can share it,
but a timing measurement (a benchmark, a frame-time capture) can't: any
other emulator or compiler beside it spoils the number. The run lock lets
them share the machine: every rust-dos run takes it shared, a measurement
takes it exclusive and runs alone, and a measurement that waits keeps new
shared runs out until it has run.

It costs a player nothing. A run that takes it shared locks two small files
in a `run-lock` folder in the per-user configuration directory (the table
in [Configuration file](#configuration-file)) and writes a record of a few
hundred bytes; after that it does nothing until rust-dos ends. It waits
only while a measurement runs or waits on the same machine. Where the
folder can't be written, rust-dos says so in one line and runs without the
lock; with `--run-lock`, `--run-lock-exclusive` or `--run-lock-wait` it
exits instead, since the run asked for the lock.

* `--no-run-lock` or `run_lock=off` takes no lock.
* `RUST_DOS_RUN_LOCK_DIR`, `run_lock=DIR` or `--run-lock DIR` moves it.
  Programs exclude each other only when they use the same folder, so a
  machine that moves it does so in the environment, which every program
  that takes the lock reads.
* While it waits, rust-dos prints `run-lock: waiting for ...` on standard
  error, naming the holders. A wait that `--run-lock-wait` ends exits
  with code 3, before any window or sound device opens. With
  `--exit-with-parent`, a run whose watched process ends while it waits
  exits with code 4 and doesn't start.
* `rust-dos run` takes it as the emulator does, but reads no
  configuration file, so `run_lock` doesn't apply to it: give it
  `--no-run-lock` or `--run-lock DIR` instead (`rust-dos --no-run-lock
  run ...`). `rust-dos unpack`, `rust-dos commit`, `rust-dos report`
  and `rust-dos known-good` take no lock. The libretro core and
  `rust-dos-relay` take no lock either.

`rust-dos-lock` holds the lock around any command, so that builds and
scripts count too, and lists who holds it. `rust-dos lock` does the same
for a machine with only the emulator installed:

```sh
rust-dos-lock shared -- cargo build
rust-dos-lock exclusive --wait 600 -- bash bench.sh
rust-dos-lock status
```

It exits with the command's exit code, or with 3 and without running the
command when `--wait SECONDS` runs out. `--name NAME` labels the hold in
`status` (by default the command's name), `--dir DIR` picks the folder,
and `status --json` prints the records. A program the wrapper starts, and
rust-dos above all, inherits its hold through `RUST_DOS_RUN_LOCK_HELD`
and `RUST_DOS_RUN_LOCK_DIR` and takes nothing, so a measurement script
under `exclusive` starts emulators without waiting for itself; an
exclusive take inside a shared hold exits with 3. On Windows the wrapper
runs the command in a job object, so killing the wrapper ends the command
and its children too; on Linux and macOS a process the command leaves
running in the background isn't held.

A hold is the OS's lock on a file, which ends with the process however it
ends, so a killed run leaves nothing to clean up. The protocol, for
programs that take the lock themselves, is in the module comment of
[`crates/runlock`](crates/runlock/src/lib.rs).

### Running DOS tools from the host's shell

`rust-dos run COMMAND [ARGS...]` runs a DOS program, batch file or built-in
command without a window, as a tool of the host: what it prints through DOS
and the video BIOS goes to standard output (what it writes to handle 2 to
standard error), standard input is typed at its keyboard, and its exit code
is rust-dos's. A command that isn't found exits with 127, and a program that
still waits for keys once standard input has ended is stopped with 255.

```sh
rust-dos run LHA a DOCS.LZH README.TXT
echo y | rust-dos run -d ~/dos INSTALL.BAT
```

It reads no configuration file, and the machine has the default hardware.

| Option | What it does |
|---|---|
| `-d, --dir DIR` | The folder that is drive C: (default: the current directory) |
| `--cycles N` | Instructions per emulated millisecond (default 100000); the run doesn't wait for real time |
| `--mem MB` | The machine's memory, 1 to 256 MB (default 16, or 64 with `--builtin-windows`) |
| `--screen` | Print the text screen at the end when nothing was printed through DOS, for programs that write to the screen's memory |
| `--builtin-windows` | Have the built-in Windows on from the start, as `builtin_windows=true` does; without it, it starts for the first Windows program (`builtin_windows=auto`) |

### Unpacking installer archives

`rust-dos unpack ARCHIVE` lists or extracts a Windows game's installer
archives on the host, without running its setup program: an
InstallShield 5 or 6 cabinet set by its header (`data1.hdr`, or a
`data1.cab` that holds the header; the other `dataN.cab` volumes are
found beside it) or an InstallShield 3 archive (`_SETUP.1`, a `.Z`
file). Each file is checked as it is expanded, by MD5 in version 6 sets
and by size in the others. A file the set holds more than one of at one
path is left out unless `--group` names a group that places it.

```sh
rust-dos unpack --list /cdrom/SETUP/DATA1.HDR
rust-dos unpack --to ~/game-files/oni/installed --group "Files (Data)" /cdrom/DATA1.HDR
rust-dos unpack --old-compression --to out /cdrom/DATA1.CAB
```

| Option | What it does |
|---|---|
| `-l, --list` | List the file groups, the files with their sizes, entries and groups, and the entries that can't be read, with why |
| `-t, --to DIR` | The folder to extract into (default: the current directory) |
| `-g, --group NAME` | Extract only the files of this file group; it may be given more than once |
| `-O, --old-compression` | Read compressed files as raw deflate ending each chunk with `00 00 FF FF`, as some version 0 sets have them (Unshield's `-O`) |

It exits with 1 when the archive doesn't open, a group isn't in it, or a
file fails its check. A game profile's
[`[install]`](#unpacking-the-installer) section unpacks the same
archives from the game's drives.

The host command also accepts selected GOG Inno Setup 5.5.0, 5.5.6,
5.5.7, and 5.6.0 to 5.6.2 Unicode setup executables. It reads an
installer without running it, reconstructs direct files and multipart
files, and checks the format's CRC32, SHA1 and MD5 values. The reader
tries the matching header layouts and accepts one only when its file
and data tables agree. It extracts payload rows without evaluating
installer selection conditions such as Components, Tasks, Languages or
Check. An installer whose data is in slices beside it, as GOG's larger
ones have it, needs them in its folder under the names GOG gives them:
`setup_game-1.bin`, `setup_game-2.bin` and so on for `setup_game.exe`.
Each slice's signature and length are checked. Other Inno versions,
encrypted data, more than one slice per disk and unfamiliar
BeforeInstall/AfterInstall transformations are refused. This does not
add Inno support to a game profile's `[install]` section.

The destination constants `{app}`, `{tmp}`, `{commonappdata}` and
`{sys}` become subdirectories beneath `--to`; they never write to the
host's system locations.

Data chunks are streamed, including chunks larger than 128 MB. Each
file is limited to 2 GB of output and the whole inventory to 8 GB.
Shared directories use the first spelling seen in the inventory, even
when later rows use a different case. Matching output rows are
extracted once. When direct rows at the same path point to different
locations with matching size and Inno SHA1, both are decoded and
compared by SHA256 before the output is accepted. Distinct `{tmp}` files
at the same path are kept under separate names with `.inno-variant-N`
suffixes. A GOG Galaxy icon followed by a different direct `.ico` row
keeps the Galaxy icon's path and places the direct icon at a name with
`.inno-variant-N` before its extension. Repeated rows for an already
renamed variant reuse that output. Other conflicting game paths are
refused; the reader cannot choose a language or component variant
without evaluating its selection conditions.

```sh
rust-dos unpack --list setup_game.exe
rust-dos unpack --to ~/game-files/game/new-install setup_game.exe
```

For Inno, `--to` must name a directory that does not yet exist. The
reader creates it, and never overwrites an earlier extraction. If a
file fails a check, the command exits with 1 and leaves the earlier
extracted files in that new directory for inspection. `--group` and
`--old-compression` apply only to InstallShield. An existing destination
is refused even when its contents match or the installer version differs;
there is no Inno overwrite option.

### Reporting a game to the almanac

`rust-dos report PROGRAM` tells
[almanac.rust-dos.com](docs/compatibility.md#the-almanac-first) how a game
plays, as *Report settings to Almanac* in the settings window does, without
starting the emulator. `PROGRAM` is the file that players start: the almanac
knows the game and its version by its name, size and checksums. It is a file
on the host, or, where the host has no file of that path, a full DOS path on
a drive the game starts with, such as `D:\GAME.EXE` on a CD image: the
profile's drives, and the others as the machine has them, C: from `-d`, else
the configuration, else the current folder. Rust-DOS reads that one from the
drive as the game would, from an ISO, CUE, CHD or disk image too, with the
changes the game made in its saves folder, and writes nothing to the drive.
Without `PROGRAM`, the report is of the program that `[launch]`'s `game`
starts. The settings sent are the ones Rust-DOS would start the game with:
the configuration file's (or `--config`'s), the options given before
`report` (`--cycles`, `--core`, `--fps-cap`), and with `--game NAME` the
game profile's over them. As from the settings window, only the machine's
settings, the profile's own [gamepad mapping](#gamepad-mappings) and [touch
settings](#touchscreens) and, with `--speed-range`, the two speeds go: no
drives, paths or commands. `report` prints the mapping and the touch
settings that it sends. Those in a profile that came with its game aren't
sent, nor a mapping that the almanac would refuse, which `report` tells you.
Of the settings, the report has the ones that you, the profile or the
almanac chose, and says that the game ran with the defaults besides ([a
setting's value, its default, or
nothing](#a-settings-value-its-default-or-nothing)). A CD drive's `-pregap`
goes as `cd_pregap`, in place of the setting's own value. The almanac takes
`zeros` and `unreadable` for it, so `auto` isn't sent.

```sh
rust-dos --game "Lands of Lore 2" report /games/lol2/LOLG.EXE
rust-dos -c rebel2.conf report 'D:\REBEL2.EXE'
rust-dos --game "Rebel Assault II" report
rust-dos -c u7.conf report --name "Ultima VII: The Black Gate" --year 1992 \
    --rating yellow --notes "Needs the mouse driver" /games/u7/ULTIMA7.COM
```

The report goes to the game and version whose file matches, else to the
game named `--name` (which gets the file as a new version), else to a new
game of that name. A file the almanac doesn't know needs `--name`.

| Option | What it does |
|---|---|
| `--rating green\|yellow\|red` | How it plays: runs great, playable with some problems, or not playable (default `green`) |
| `--name NAME` | The game's name, to find it by or to add it as (default: the profile's) |
| `--year YEAR`, `--publisher TEXT` | For a game the almanac has no year or publisher of (default: the profile's) |
| `--notes TEXT` | What players should know: what the game needs, a problem left (default: the profile's) |
| `--key UUID` | The report's key: a later report with the same key on the same game replaces it |
| `--no-gamepad` | Leave the profile's gamepad mapping out |
| `--no-touch` | Leave the profile's `[touch]` settings out |
| `--speed-range` | Send the two speeds of `cycles=auto 10000-60000`: you played the game at both, it was worth playing at the first and ran as it should at the second. Without it the report says `cycles=auto` |
| `--dry-run` | Print the game the report would go to, its settings, its gamepad mapping, its touch settings and its speed range, and send nothing |

A report from a game profile is sent with the profile's `uuid`, which
the profile gets if it has none, and keeps the year, publisher and notes
in the profile, as a report from the settings window does: report again
from it and the almanac replaces the report. `--key` goes over the
profile's `uuid`, and becomes it where the profile has none. Without a
profile or `--key`, the report gets a new key, which `report` prints;
give it with `--key` to replace that report later.

The almanac limits how many games, versions and reports one address may
add. A moderator seeding it with many reports puts the token the
almanac's `POST /api/v1/auth/login` gives in `RUST_DOS_ALMANAC_TOKEN`,
which Rust-DOS then sends with every request to the almanac, and the
limit doesn't apply. `report` exits with 1 when the program can't be
read, the almanac can't be reached, or it turns the report down.

### Making a game's configuration

`rust-dos make-config PROFILE DIR` writes a configuration for the game
whose folder is `DIR`, with its disc images in it, without starting the
emulator. It takes the game's name and year from the folder's name when
it is written as `Name (Year)`, the disc images from the folder (CUE
sheets, ISO, CHD and the other [CD image](#cd-images) formats, in the
order of their names, one image of each disc, as one drive D:), and the
installer from the first disc: the program its `AUTORUN.INF` opens,
else its `SETUP.EXE` or `INSTALL.EXE`. It asks
[almanac.rust-dos.com](docs/compatibility.md#the-almanac-first) for the
game's settings, finding the game by `--slug`, by the checksums of an
installed `--program`, or by its name and year, and puts them over the
profile's own. With `--game-program`, the game starts from a
[`[launch]`](#launch) section that runs the installer the first time.
Without it, the almanac's launch for the game, the program and installer
its players gave, makes that section, and its installer takes the place
of the one found on the disc. Without either, or with a program from the
almanac that lacks the extension the install test needs, the configuration
runs only the installer, and says so: make it again with `--game-program`,
or write the `[launch]` section, once the install shows where the game's
program is. Made again, a configuration that only ran the installer keeps
those lines, or, once `--game-program` or the almanac gives the program,
gets the `[launch]` in their place, with the installer they ran unless
`--installer` or the almanac names another.

The profile says where the files go and how they name the game's:

| Profile | Files | C: |
|---|---|---|
| `exo-layout` (or `exo`) | `NAME.conf` and `NAME.bat` in `COLLECTION\!LAUNCHERS\YEAR\NAME` of a collection in the eXo layout (below), with paths from there; `DIR` is `COLLECTION\YEAR\NAME`, and the batch file starts `Emulators\Rust-DOS\rust-dos.exe` at the tree's root | `Game` in `DIR` |
| `rust-dos` | `games/ID.conf` beside Rust-DOS's configuration file (`--config`'s, else [the usual one](#configuration-file)), a [game profile](#game-profiles) with `overlay=true`, started with `--game` | `installed` in `DIR` |
| `package` | `rust-dos.conf` in `DIR`, which makes it a [game package](GAME-PACKAGES.md): the libretro core in RetroArch, Batocera or ROCKNIX loads the folder as a game | `DIR` itself, its changes in the saves folder |

`exo-layout` and `rust-dos` make the C: folder when it isn't there.
For a Windows game (an installer that is a Windows program, or the
almanac's `builtin_windows=true`), the profile starts from a Pentium II with
128 MB and the built-in Windows 98 SE, on the ToadForce for
`exo-layout`, as the configurations of collections in that layout have
it, and on the Voodoo3 for the others.

The settings window makes the `rust-dos` profile too, without the
command line: *+ Install a game from its CD images* on the Games page
(Ctrl+F12) picks `DIR`, shows the game, the installer and the
almanac's game it found, and writes the profile on *Create*. Left and
Right pick another installer among the programs on the first disc that
may be one (the one `AUTORUN.INF` opens, `SETUP.EXE`, `INSTALL.EXE` and
the like), as `--installer` does, and where the almanac has several
games of the name, the window lists them to pick one, as `--slug` does.

A profile that only runs the installer, as the game's program isn't
known, is finished in the settings window. When the installer has ended
and the game's settings are taken back, the window lists the programs on
the game's C:, those its Start Menu shortcuts start or, without any, its
program files, and puts the one picked in a `[launch]` in place of the
installer's commands. It doesn't open by itself with
[`open_games_after_setup`](#emulator) off. Enter on the game on the
Games page shows the list again, where **I** runs the installer.

**Collections in the eXo layout.** The `exo-layout` profile (`exo` is
another name for it) works on a popular folder layout for game
collections, named for the eXo collections, the best-known that follow
it. A tree's root holds the collection folders, and the batch file looks
for Rust-DOS in `Emulators\Rust-DOS` there. A collection keeps each
game's files in `YEAR\NAME`, with `YEAR` four digits, and the game's
launchers, its `.conf` and `.bat`, in `YEAR\NAME` of a folder whose name
starts with `!`. `make-config` takes `DIR` as a game in this layout when
exactly one `!` folder of its collection holds `YEAR\NAME` with
`NAME.conf` or `NAME.bat` in it. It stops on a folder where no `!`
folder has them, or two do. A collection named `eXoDOS`, `eXoWin3x` or
`eXoWin9x`, in any case, is taken by its name before its folders are
looked at, with its launchers in `!dos`, `!win3x` or `!win9x`, so a game
there gets its files even before its launcher folder is made.

**A configuration that is there already.** With `exo-layout`, the game's
`.conf` in the `!` folder, with `rust-dos`, the profile in `games` whose C:
is the folder the game installs to, and with `package`, the folder's
`rust-dos.conf`, is read before it is replaced (which takes `--force`). Its
settings go over the almanac's, so what was set for the game by hand stays,
and so do its `[game]` lines other than `name`, `year` and `publisher`. Only
a `machine`, `cpu` or `memsize` of `default` makes way for a value that the
almanac, or the profile for a Windows game, has. A `[launch]` section in it
stays, after its `[autoexec]` lines, with `--installer`, `--game-folder`,
`--args` and `--exit` put over it; one that can't be read stops
`make-config`. `--game-program` replaces the section, except its `patch`
lines and, for the same installer, its `installer_args`. One [without a
`game`](#before-the-game-is-installed) keeps all its lines, with the options
put over them, and gets the `game` that `--game-program` or the almanac
gives. Without a `[launch]`, its `[autoexec]` becomes one when it ends in
the usual pattern: an `IF NOT EXIST` test of the game's program (its path in
quotes or not) that runs the installer, with or without arguments, the `C:`
and `CD` lines to the program, the program itself (or `CALL` of a batch
file), and an optional `EXIT`. A program outside the folder that a `CD` line
went to, such as `..\CDRUN PREH.SQZ` after `CD PREH`, gives `[launch]` that
folder as its `folder`, so the game runs where the lines ran it. The lines
before that pattern, such as `SET TEMP=C:\`, stay in `[autoexec]`, with
`--game-program` too. Commands that start the game in another way, from a
CD's menu program, with `GOTO` and `CHOICE`, with `BOOT`, or with an
installer whose arguments name files of another folder than its own, stay as
they are, and `make-config` says so. Commands that test for one program and
start another on the same drive are a mistake, and `make-config` stops with
both paths: give the right one with `--game-program`, and with
`--game-folder` the folder that has to be current while it runs, when that
isn't the program's own folder.

```sh
rust-dos make-config exo-layout "D:\Collection\Win9x\1998\Monster Truck Madness 2 (1998)" \
    --game-program 'C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE'
rust-dos make-config rust-dos ~/game-files/enemy-infestation --name "Enemy Infestation"
rust-dos make-config package "/roms/dos/Outpost 2 (1997)" --dry-run
```

| Option | What it does |
|---|---|
| `--name NAME`, `--year YEAR` | The game's name and year (default: the folder's) |
| `--slug SLUG` | The almanac's game, the last part of its page's address, when the name finds several |
| `--program FILE` | The game's program on the host, installed already: the almanac finds the game and version by its checksums |
| `--offline` | Ask the almanac nothing: the profile's settings alone |
| `--disc IMAGE` | A disc image, once for each disc, in order (default: those in `DIR`) |
| `--installed DIR` | The folder that is C: (default: the profile's) |
| `--game-program PATH` | The game's program once installed, as the emulated machine sees it: a full DOS path from the root of a drive in `[drives]`, such as `C:\GAME\GAME.EXE`, with long names or short ones ([`[launch]`](#launch) says more): `[launch]`'s `game=`. A path on your computer or one from the current folder (`GAME.EXE`, `..\GAME.EXE`) doesn't work |
| `--game-folder PATH` | The folder that is current while the game runs, as the emulated machine sees it: a full DOS path from the root of a drive in `[drives]`, such as `C:\PREH` ([`[launch]`](#launch) says more): `[launch]`'s `folder=`. A path on your computer or one from the current folder (`PREH`, `..\PREH`) doesn't work. The game looks for the files it opens in this folder; give it when that isn't the folder its program is in. It replaces a folder that make-config found in the old commands or `[launch]`, and empty means the program's own folder |
| `--installer PATH` | The installer, as the emulated machine sees it: a full DOS path from the root of a drive in `[drives]`, such as `D:\SETUP.EXE` (overrides the almanac's installer, a saved installer and the one found on the first disc). A path on your computer or one from the current folder doesn't work |
| `--args TEXT` | What follows the game's program on its command line |
| `--exit true\|false` | Close Rust-DOS when the game ends (default: `true` for `exo-layout`) |
| `--config-dir DIR` | The folder of Rust-DOS's configuration file, for `rust-dos` |
| `--force` | Replace files that are there |
| `--all` | Every game in `DIR`, a collection's `!` folder, for `exo-layout` (below) |
| `--dry-run` | Print the files, and write nothing |

`make-config` doesn't replace a file that is there without `--force`.
It exits with 1 when the folder isn't there, the almanac can't be
reached or finds several games for the name (it lists them, to give one
with `--slug`), or a file can't be written. A game the almanac doesn't
have gets the profile's settings, with a line on standard error saying
so.

**DOSBox games in that layout.** A collection of DOS or Windows 3.x
games set up for DOSBox keeps each game in a folder of its `!` folder,
three folders below the tree's root, with the game's `dosbox.conf` and a
batch file that starts DOSBox on it from the root. `make-config` takes
`DIR` as such a game when its parent's name starts with `!` and it holds
both: a `dosbox.conf` with one of DOSBox's own sections, such as
`[dosbox]` or `[cpu]`, and the launcher, a batch file named
`Name (Year).bat`, or the only one besides `install.bat`. In the `!dos`
and `!win3x` folders of collections named `eXoDOS` and `eXoWin3x`, a
`dosbox.conf` is enough. Given that folder, `make-config exo-layout`
imports the `dosbox.conf` as Rust-DOS does when it loads one (its
settings, the drives its `MOUNT` and `IMGMOUNT` lines make, its
commands), and writes `Name (Year).conf` beside it with the drives'
paths from there, and `Name (Year).bat` in place of DOSBox's, starting
`Emulators\Rust-DOS\rust-dos.exe` at the tree's root. Both take the name
of the collection's batch file, whatever `--name` and `--year` say, and
replacing it takes `--force`. The `dosbox.conf` stays, and each run
makes the configuration from it again, so `--force` also replaces what
was changed by hand in the one an earlier run wrote. The commands become
a `[launch]` where they end in the pattern above; a game started from a
batch file of its own (`CALL RUN`) gets it as the `game`, and the lines
before, such as a `PATH`, a `SET` or a memory manager, stay in
`[autoexec]`. Where DOSBox's commands end with `EXIT`, the `[launch]`
gets `exit=true`, and commands that stay as they were end with `EXIT`
again, unless `--exit false` is given. `--disc` and `--installed` don't
apply to these games, whose `dosbox.conf` says their drives.

**A whole collection.** `--all` with a collection's `!` folder makes the
configuration of every game in it: its folders that are DOSBox games, as
above, or else each `YEAR\NAME` there with a `NAME.conf`, as the game in
`YEAR\NAME` of the collection. It asks the almanac nothing, as the
collection's configurations hold the settings chosen for each game, and
takes none of the options that give one game's name, year, files or
programs. It prints a line for each game that doesn't start from a
`[launch]` (commands of its own, a program that isn't known, a file that
couldn't be written), then the counts, and exits with 1 when a game's
files weren't written. With `--dry-run` it writes nothing and only
counts, which shows how much of a collection moves to `[launch]` before
any file changes:

```sh
rust-dos make-config exo-layout --all --dry-run "D:\Collection\DOS\!dos"
rust-dos make-config exo-layout --all --force "D:\Collection\Win9x\!win9x"
```

## What Rust-DOS sends

Nothing that Rust-DOS does online is needed to run a game. Each request
runs on a thread of its own with a time limit, so without a connection it
goes on as it would with one.

| What | To | When | What is sent |
|---|---|---|---|
| The check for a newer version (`version_check`) | rust-dos.com | At each start, once you have agreed | The name and version of Rust-DOS, and the time |
| Automatic almanac lookup (`almanac_auto_lookup`) | almanac.rust-dos.com | As a game starts, once you have agreed | The program file's name, size and checksums, then a request for the game's settings |
| [RetroAchievements](#retroachievements) | retroachievements.org | After you have logged in, and with a login that is kept at each start | Your login, the game's checksum, what you unlock, your leaderboard entries, and what you are doing in the game, every two minutes |
| A [LAN room](#playing-over-a-lan) or a network that your configuration names | Your network, or the relay you named | As Rust-DOS or the game starts | The game's network traffic, and your player's name |
| The phone book's list of boards, and the list of 3D scenes | rust-dos.com | When you ask for the list in the settings window | Nothing more |
| Downloads: 3D scenes, the AWE32's and Sound Canvas's ROMs, 3dfx's GLIDE2X.OVL | The address that the window shows, or GitHub or archive.org | When you start the download in the settings window | Nothing more |
| *Fetch settings from Almanac* and *Report settings to Almanac*, installing a game from its CD images in the settings window, and the commands `make-config` and `report` | almanac.rust-dos.com | When you use them | As for lookups, the game's name to search for, or the report |

Like any request, these show the server your internet address, and most
have the version of Rust-DOS with them. What a program in the emulated
machine sends over its modem or network card is the program's own.

Rust-DOS starts the first two by itself, so it asks you first. A window asks
at the first start, with a line for each that you can switch off, and Esc
asks another time. Your answer is written into your own configuration file
as `version_check` and `almanac_auto_lookup`, where you can change it, as on
the settings window's Emulator page. A line that you wrote there yourself is
an answer too. If you have no such file, or it can't be written, the answer
is in the file `asked` in your configuration folder.

Another configuration file, such as one that came with a game or one that
`--config` names, can switch the two off for its runs. A line in it that
switches one on is no answer: Rust-DOS asks you once, and your answer holds
whichever file you start with. So if you always start with `--config` and a
file of your own, you are asked once too, even if that file has both lines.

The libretro core looks games up too, but doesn't check for a newer
version. It asks with the first game that would be looked up, as its
[README](libretro/README.md#settings-from-the-almanac) says.

You are only asked about what would be sent. A setting that is off has no
line, nor has the almanac while a game starts, or your configuration has,
[known-good settings](#known-good-settings) that still match. You are asked
about it with the first game that would be looked up. Deterministic mode,
`--hidden`, `--input-script`, `--record-input` and the debug server don't
ask, and send nothing that you haven't agreed to. A copy [shipped with a
game](#shipping-rust-dos-with-a-game) never asks.

The version check waits at most a second at startup, and a failure only
goes to the console. A lookup waits at most three seconds as the game
starts, and a failure only goes to the log.

## Shipping Rust-DOS with a game

A store or an installer that ships Rust-DOS with a game, and keeps it at
the version it tested, sets it up like this:

* Ship one configuration file for the machine, `rust-dos.conf`, next to the
  executable or passed with `--config FILE`, with these lines:

  ```ini
  [emulator]
  version_check=never
  almanac_auto_lookup=never
  ```

  Your players then never see a question from Rust-DOS itself, and nothing
  is sent: it doesn't ask rust-dos.com for a newer version or say there is
  one, and doesn't look a game's settings up in almanac.rust-dos.com. Both
  settings are left out of the settings window. The lines have to be in
  this file, as a game profile's settings are for its game alone. A file
  with only one of them asks nothing either, and what it doesn't set is
  off.
* Put each way of starting the game (the game, its setup program, a
  network game) in a [game profile](#game-profiles) in the `games` folder
  beside that file, and give each its own shortcut:
  `rust-dos --config rust-dos.conf --game "Setup"`. This is what GOG's
  pairs of DOSBox files (`dosboxGame.conf` and `dosboxGame_single.conf`)
  become. Use `--portable --import` to write the profile's drive paths
  relative to the `games` folder on the same volume. Otherwise check
  for absolute paths and make them relative before shipping it.

Rust-DOS needs no internet connection: see [What Rust-DOS
sends](#what-rust-dos-sends).

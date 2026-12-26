# Drives {#drives}

The drives DOS sees. Most games need just one: a folder on your computer
mounted as **C:**, with the game in it.

- **Ins** (or *+ Mount a drive*) mounts a folder, a CD image (`.cue`,
  `.iso`) or a floppy or hard disk image as a new drive.
- **Enter** changes what a drive holds: this is how to put in the next
  CD or floppy when a game asks for it.
  Give **C:** another folder this way, and **F2** keeps it for the next
  start.
- **Del** unmounts a drive. C: stays in the list, empty: **Enter** on it
  picks what it holds next.
- **B** boots from a floppy or hard disk image, as `BOOT` does: for
  Windows 95, 3.1 or a game on its own boot disk.

To have another folder, or your whole disk, as **C:** and keep the one it
has now: **Enter** on C:, change *Drive* to another letter and mount.
Then **Enter** on the empty C: picks the folder, and **F2** saves both.

A drive marked *boot* boots when Rust-DOS starts, in place of DOS: set
it with *Auto-boot* under **Enter**. One marked *ovl* keeps its folder or
archive or disk image as it is, its changes in the folder *Write to*
under **Enter** names.

A system booted from an image, such as Windows 95, sees disks, not your
folders. A folder on D: or later marked *share* becomes one of its hard
disks when it boots (*81h* and so on while it runs), and what it changes
there goes back into the folder when it shuts down. **S** copies its new
and changed files over while it runs. A folder mounted as a **cdrom**
goes into its CD-ROM drive as a disc (marked *CD*), at any time; **R**
puts it in again with what the folder holds now.

Mounts made here last until Rust-DOS quits; **F2** saves them for the
next start. **Ctrl+F4** changes the CD or floppy without this window: to
the next of a list, and in the rust-dos program also to the next of its
set (`Game (Disc 1).cue`, `Game (Disc 2).cue`) or to one you pick.

> You can also drop a game's folder, a CD image or a zip file onto the
> window.

# Mount a drive {#mount}

- **Drive**: the letter DOS sees it as. **C:** for the game's folder,
  **D:** for its CD, **A:** for floppies. Past the letters are the BIOS
  disks **0** and **1** (floppies 00h and 01h) and **2** and **3** (hard
  disks 80h and 81h): an image there has no DOS drive, but a system
  booted from the disks finds it, as with `IMGMOUNT 2 disk.img`.
  Another letter for a mounted drive moves it there as it is. C: is then
  empty, for another folder.
- **Path**: a folder, a zip or 7z archive, or an image file: a CD
  (`.cue`, `.iso`, `.bin`), a floppy or a hard disk image (`.img`,
  `.vhd`).
  *Browse...* picks one. On Windows the buttons over its list, or
  **Left** and **Right**, go to the other drives.
- **Type**: **cdrom** for a game CD, so the game finds its disc;
  **floppy** for floppy disks; **hdd** for the rest.
- **Label**: the volume name (not for a BIOS disk). Some games check
  their CD's label; leave it empty to use the image's own.
- **Read-only**: keeps programs from changing the files. Without it or
  *Write to*, what they write and delete in a folder is written and
  deleted on your disk.
- **IDE slot**: where a system booted from an image, such as Windows 95,
  finds a hard disk or CD-ROM drive: the primary or secondary channel's
  master or slave. *first free* suits most.
- **Write to**: if set, any changes are written to this folder and the
  folder, archive or image stays as it is (an image's changes go to
  `<image>.rdelta` there); delete the folder to undo it all.
- **Auto-boot**: for a floppy or hard disk image, boot from it when
  Rust-DOS starts instead of starting DOS. Only one drive boots; **F2**
  saves it.

**Tab** goes to the next field, **Enter** mounts. *[ Boot ]* mounts the
image and boots from it right away.

# Create a disk image {#new-image}

Makes a new, empty floppy or hard disk image file and mounts it, for
instance to install Windows or a game onto, or as a blank disk a game
wants to save to.

- **File**: where the image goes on your computer.
- **Type**: a floppy size, or a hard disk.
- **Size**: a hard disk's size in MB.
- **Format**: a hard disk's file: a raw image, or a VHD (as Virtual PC
  and Hyper-V make them) that grows as it is written (*dynamic*) or takes
  its whole size at once (*fixed*).
- **Mount as**: the drive letter it gets.

# Games {#games}

Press **C** for the files in use and where **F2** saves. *Single config*
means one settings file, even if a launcher opened it for a game. With
*Merged config*, the running profile overrides its base. Selecting a row
doesn't switch profiles. Press **Enter** to start one.

- *+ New game from the current settings*: mount the game's folder first,
  get it running, then make a profile of it: it keeps what you changed,
  C:, the drive of the game's directory and the CD drives.
- *+ Import a game's package, a GOG game or DOSBox .conf*: turns a
  game's package, a game bought on GOG or one set up for DOSBox into a
  profile with its settings, CD and manuals.
- *+ Install a game from its CD images*: makes a profile from a folder
  with them, with the almanac's settings. Its first start installs.
- *+ Install a game from an installer file*: the same for a game that
  comes as a `SETUP.EXE` or a download, with no CD.
- *Restore known-good settings*: shown while the configuration in use
  no longer has the settings its metadata says the game was validated
  with. **Enter** lists what differs and asks; **Enter** again writes
  the validated values back into the file, keeping its comments and
  your own settings, such as the window, volumes and hotkeys. Drives
  and `[launch]` lines are changed by hand.

While a profile runs, **F2** saves changed settings to that profile.
The pages of settings mark the values it sets with *this game*, and
**R** on one takes the base's value again. Without a profile running,
**F2** saves to the base file. **Del** deletes a profile and leaves the
game's files in place.

**M** shows the game's manuals. **P** opens the game's gamepad mapping,
to change what each button presses.

*Installed in Windows* lists the shortcuts Windows setups made, by
group: **Enter** starts one, **A** adds it to the games as a profile
that starts it. A group on another C: is launched from its profile.
`WIN` at the prompt opens this list. Turn on **Emulator > Portable mode**
and restart to share one library across launcher configurations.

A game's own drives keep its files as installed: what it writes, such
as saved games, goes to `saves` beside the games folder. **R** deletes
that, taking the game back to how it was installed.

# Manuals {#manuals}

A game's manuals and extras: its manual, code wheel, maps and reference
cards, as PDF documents or PNG, JPEG or GIF pictures, for the copy
protection's questions. **Ctrl+Shift+M** shows the running game's.

- **Enter** opens one; **Ins** adds one, which goes in the profile.
- Opened again, the manual open last comes back on its page.
- The files in `games/<game>.extras` are listed too.
- **PgUp**/**PgDn** turn the pages, **Up**/**Down** scroll, **+**/**-**
  zoom, **[** and **]** scroll sideways.

# New game {#new-game}

Makes a profile of the settings as they are now, and the drives you
mounted:

- **Name**: what the Games page lists it as.
- **Directory**: the DOS folder the game is in, such as `C:\KEEN4`.
- **Command**: the program that starts it, such as `KEEN4E`.
- **Year**, **Publisher**, **Notes**: what the almanac is told of the
  game when you report it, each left empty if you like. The notes say
  how it plays and what it needs, and show with your report.

# Import a game {#import}

Pick a game's package (a zip or 7z archive, or a folder with a
`rust-dos.conf`), the folder of a GOG game (the one with a
`goggame-*.info` file), or a DOSBox `.conf` file. The game becomes a
profile with its settings, drives, CD images and manuals, and **Enter**
on the Games page launches it.

# Install a game from an installer file {#installer-game}

Pick the installer, such as `SETUP.EXE` or `INSTALL.BAT`. Unpack a zip
first: an installer often needs the files beside it.

- **Game's name**: what the Games page lists it as.
- **Install into**: an empty folder for the game, which becomes its
  **C:**. It is made if it isn't there. *Browse...* picks another. Keep
  it outside the installer's folder, which you may want to delete.
- **Install** makes the profile and runs the installer. Its folder is
  **D:**, and stays as it is: what an installer writes there goes to the
  game's saves. If it asks for a drive, take **C**.
- The game can read all of the installer's folder, so give the installer
  a folder of its own, away from your other downloads.

When the installer has ended, the window lists the programs it
installed. Pick the one that starts the game: from then on **Enter** on
the game starts it. To be asked again later, press **Enter** on the game.

Keep the installer's folder where it is: the game doesn't start when the
folder of one of its drives is missing. The game and its saves are in
the folder you installed into, and **R** on the Games page leaves them.

# Install a game from its CD images {#disc-game}

Pick the folder that holds the game's CD images, named after the game
and its year, such as `Enemy Infestation (1998)`. The almanac finds the
game by that name. The profile mounts the images as D:, and the
`installed` folder it makes beside them as C:.

- **Installer**: the setup its first start runs. **Left**/**Right**
  picks another program on the disc: the one the disc's autorun opens
  is often a menu, and `SETUP.EXE` the setup itself.
- When the almanac has several games of the name, pick yours. *None of
  these* uses Rust-DOS's own settings for the game. If the lookup fails,
  choose *Use local settings* to continue without the almanac.
- **Create** writes a new profile. If the folder already has one, the
  Games page selects it. Press **Enter** to start it and **F2** while
  playing to save changes to that profile.

When the almanac supplies the game's program, the profile starts it
after installation. Otherwise the window asks which of the programs
installed starts the game, once the setup has ended.

# States {#states}

Save states store the whole game at one moment, so you can save anywhere,
even in games that don't let you.

- **Ins** saves to the slot selected, **Enter** loads it, **Del** empties
  it.
- **Ctrl+F1** saves and **Ctrl+F2** loads without opening this window;
  **Ctrl+F3** picks the next slot.

Each game profile has slots of its own.

# Hotkeys {#hotkeys}

The emulator's keys, such as the ones that save and load states. A
hotkey's key doesn't reach the program.

- *Profile* picks another emulator's keys, or a custom profile. Keys
  marked *changed* stay when you pick another emulator's.
- **Enter** binds the action to the next keys you press, **Ins** adds
  them as another key, **Del** leaves it without one, **R** gives it
  the profile's keys again. Keys another action has are moved only
  once you say so.
- *Save as a custom profile* keeps the keys under a name, to load from
  *Profile* later.
- **Ctrl+Shift+H** (*Hotkey list*), outside this window, pauses and
  lists the keys bound now.

F2 saves the keys in the configuration file.

# Cheats {#cheats}

Finds a number in the game's memory, such as lives or money, and changes
it:

- *Value size*: **8-bit** fits most counters; **16-bit** or **32-bit**
  for money or scores above 255.
- *Search in*: **conventional memory** for most games, **all memory**
  for DOS/4GW and other protected-mode games.
- Type the value the game shows (say, 3 lives) in *New search*, and press
  **Enter**.
- Close the window, play until the value changes (lose a life), open it
  again, and at *Narrow down* pick *equal to* and type the new value.
- Repeat until one or a few addresses are left. **Enter** sets one to a
  new value; **Ins** freezes it so it never changes, **Del** drops it or
  unfreezes it.

For a bar without a number (energy), search with no value, then narrow
down by *decreased* or *increased* as the bar changes.

# RetroAchievements {#achievements}

Achievements, leaderboards and rich presence from
retroachievements.org, for games launched from their profiles.

- Turn *RetroAchievements* on, type your user name and password, and
  pick *Log in*. The site's token is kept in the configuration file,
  not your password.
- Launch the game on the Games page. A zip dropped on the window gets a
  profile that says which version it is; for other games, pick the
  zip or `.dosz` the game came in at *Game's archive*.
- The list shows the game's achievements: **√** unlocked, and the
  progress of those that count something.

*Hardcore mode*, from the next game on: no save states, rewind or
cheats, and the unlocks count as hardcore.

# The game's archive {#achievements-archive}

The zip or `.dosz` the game came in, as RetroAchievements knows it
(the files in it, not how they are packed). Its hash goes into the
game's profile, as `achievements=` in `[game]`.

# Stats {#stats}

How well the game runs: **FPS**, the frames a second it draws, and
**CPU**, how busy the emulator keeps one core of your computer. The game
waits while the window is open: **Space** (a gamepad's Start, or the
RetroPad's Y) runs it behind this page, to measure it, and pauses it
again.

When **CPU** is near 100% (red), your computer can't keep up: set a
lower *CPU speed (cycles)* on the Emulator page, or use a simpler CRT
shader.

While the game shows its frames through the *Frame rate cap* (Display
page), the **Cap** lines say what the cap does each second: the frames
it let through (*shown*), those that waited for their turn (*held*),
those that came after it (*late*), those from which it started its
schedule again (*resets*), and the share of the time those fresh starts
made frames wait (*lost*). A game whose logic steps once a frame runs
slow by at most *lost*: if it stays above a few percent, raise the cap
or turn it off.

**Ctrl+Shift+F12** shows these two numbers over the game while it runs,
with a line of the frames the cap held and the time lost under them.

# The window's keys {#window-keys}

**Tab** and **Shift+Tab** go to the next page and the one before, as
do **Ctrl+Right** and **Ctrl+Left**, or **Ctrl+PgDn** and **Ctrl+PgUp**;
a click on a page's name goes to it. **Up** and **Down** select a
setting, **Left** and **Right** change it, **Enter** lists its values
or types one, **F2** saves and **Esc** closes the window. With Num Lock
off, the keypad's keys are the ones printed under the digits: its **0**
is **Ins** and its **.** is **Del**.

# More settings {#more-settings}

The settings few games need, such as a card's ports, IRQ and DMA
channels, its memory and identity, the floppy controller or the
network card's details, are under *More settings* at the end of a page.
**Enter** (the gamepad's choose button) or **Right** shows them under
it, and **Enter** or **Left** folds them away again. The row counts them,
and says how many differ from Rust-DOS's defaults, so a changed one is
never out of sight without a word. Each page keeps its rows shown or
folded until Rust-DOS quits.

# Sound Blaster {#sb-type}

The sound card nearly every DOS game supports. **SB16** works for almost
everything; pick **SB Pro 2** or **SB 2.0** for an older game that
doesn't recognise the SB16, or **none** to remove the card.

**SB AWE32** is an SB16 with Creative's EMU8000 wavetable synthesizer,
which games with an *AWE32* music option (Doom, Rise of the Triad, many
Miles and HMI games) play their music on. It needs the AWE32
ROM for its instruments.

In a game's setup program, choose *Sound Blaster* (or *Sound Blaster 16*)
for both sound effects and music, and keep the settings it detects.

**Game Blaster** is Creative's card before the Sound Blaster, the
Creative Music System: two Philips SAA1099 chips with twelve square-wave
voices, at the port set below. Pick it for games that offer *CMS* or
*Game Blaster* music, such as Elvira, Silpheed and the Sierra games of
1988-1990. It has no digitized sound and no FM chip of its own.

# Sound Blaster port, IRQ and DMA {#sb-ports}

Where the Sound Blaster sits in the PC. A game's setup asks for these:
give it the same values as here, **220**, IRQ **7**, DMA **1** and HDMA
**5** unless you changed them.

Leave them as they are unless a game only works with other values.
Left and Right pick a field, Enter lists its values.

# CMS chips on the SB 2.0 {#cms}

The SB 2.0 has sockets for the Game Blaster's two SAA1099 chips, which
Creative sold as an upgrade (the first Sound Blaster had them fitted).
**on** fits them, at the Sound Blaster's first four ports, for games
that play *CMS* music on a Sound Blaster. Real cards came without them,
so it starts **off**.

# AWE32 ROM {#awe32-rom}

The AWE32's 1 MB sample ROM, `awe32.raw`, with the General MIDI
instruments its music plays with. It is Creative's and doesn't come with
Rust-DOS. Enter picks the file, Left goes back to **default**, which looks
in Rust-DOS's configuration directory and the working directory.

Without it the card still works: games that load their own instruments
(Impulse Tracker, Cubic Player) play, but the ROM's instruments are
silent. Where the page has *Download the AWE32 ROM...*, that fetches the
copy the libretro PCem core keeps, checks it, and puts it in the
configuration directory.

# AWE32 RAM {#awe32-ram}

The sample memory on the card for instruments programs load: **512 KB**
as the AWE32 came, up to 28 MB as it could be fitted with.

# FM synthesizer {#opl}

The chip that plays the music of Sound Blaster and AdLib games.
**OPL3** plays both kinds of music; **OPL2** is the older chip of the
AdLib and first Sound Blasters, for the few games that sound wrong on an
OPL3. **2 x OPL2** is the first SB Pro's pair, one chip on the left and
one on the right. **Auto** picks the pair with the SB Pro and an OPL3
with the other cards.

**AdLib Gold** is AdLib's own card: an OPL3 with 12-bit digital sound
and a surround module, which a few games offer (The Jungle Book, Dune).
Its port shows with it, 388h unless the configuration file moves it
(`adlibgoldbase`). Choose *AdLib Gold* in a game's setup only with it
here; most of these games play as well on the Sound Blaster.

# Gravis Ultrasound {#gus}

A second sound card with wavetable music, which many demos and some games
sound best with (Epic Pinball, Jazz Jackrabbit, Star Control 2). Choose
*Gravis Ultrasound* in their setup. **on** does no harm to games that
don't use it.

# Ultrasound port, IRQ and DMA {#gus-ports}

Where the Ultrasound sits in the PC: port **240**, IRQ **5**, DMA **3**
unless you changed them. Give a game's setup the same values. Left and
Right pick a field, Enter lists its values.

# Ultrasound software drive {#gus-drive}

The drive letter of the Ultrasound's instrument sounds (patches): your
own in the folder `ultrasnd` beside Rust-DOS's configuration file, else
those built into Rust-DOS. A Linux distribution's Rust-DOS has none built
in. **X:** is fine unless you need that letter for something else. **none**
leaves it out.

# ULTRADIR {#ultradir}

The DOS folder with the Ultrasound's patches, which games look in. The
default is on the *Software drive* and just works. Only change it if you
put your own patches somewhere, with the *Software drive* set to **none**.

# MIDI synthesizer {#midi}

What plays the music of games set up for *General MIDI*, *Roland* or
*MPU-401*:

- **auto**: the *SoundFont* if you picked one, else the Ultrasound
  instruments, or your system's SoundFont where there are none.
- **SoundFont**: a SoundFont file (`.sf2` or `.sf3`) of your choice: the
  best General MIDI sound.
- **MT-32 (munt)**: an emulated Roland MT-32, for Sierra, LucasArts and
  Origin games of 1988-1992, which sound best on one. Needs the MT-32's
  ROMs: *MT-32 ROMs* on this page shows whether they were found.
- **Sound Canvas**: an emulated Roland SC-55, the General MIDI module
  many games of 1991-1997 (Doom, Descent, Duke Nukem 3D) were composed
  on. Needs the *Sound Canvas ROMs*.
- **Ultrasound patches**: the Ultrasound instruments, even
  with a SoundFont picked.
- **host MIDI port**: a synthesizer or MIDI device of your computer.
- **none**: no MIDI music.

In the game's setup, pick *General MIDI* (or *Roland MT-32* with the
MT-32, *Roland Sound Canvas* where a game offers it with the Sound
Canvas) at port **330**.

# SoundFont {#soundfont}

A General MIDI SoundFont file (`.sf2`, or compressed `.sf3`), used for
MIDI music. Free ones such as *GeneralUser GS* or *FluidR3_GM* sound
great with DOS games. A large `.sf3` stops Rust-DOS for some seconds, when
you pick it and at each start. Enter picks the file, Del goes back to none.

# MT-32 ROMs {#mt32-roms}

The folder with the Roland MT-32's (or CM-32L's) ROM files, which the
MT-32 needs and which don't come with Rust-DOS: a control ROM and a PCM
ROM of the same model. Any file names work, but zip archives and
subfolders aren't searched, and a ROM split into two files has to be
joined first. Enter picks the folder; **default** looks in
`mt32-roms` in Rust-DOS's own folder, then in DOSBox Staging's:

- Windows: `%APPDATA%\rust-dos\mt32-roms`
- Linux: `~/.config/rust-dos/mt32-roms`
- Linux, the Flatpak: `mt32-roms` in
  `~/.var/app/io.github.dividebysandwich.rust-dos/config/rust-dos`
- macOS: `~/Library/Application Support/rust-dos/mt32-roms`
- portable mode: `mt32-roms` in the portable data folder
- with a `rust-dos.conf` beside the program: `mt32-roms` beside it too
- in RetroArch: `mt32-roms` in its system folder, before the others

With the MT-32 chosen, what was found is in brackets:

- **MT-32** or **CM-32L**: that module plays.
- **none found**: no file there is an MT-32 ROM.
- **incomplete**: one of the two ROMs is missing, or they aren't of the
  *MT-32 model* picked.
- **no munt library**: the library that plays the MT-32 isn't there or
  can't be used. The Rust-DOS program for Windows comes with it
  (`mt32emu-2.dll`): for RetroArch, copy it beside `retroarch.exe`.
  Elsewhere, install munt.

# MT-32 model {#mt32-model}

Which ROMs to play with. **auto** takes the CM-32L's if there, else the
MT-32's. A few early games only sound right on the **MT-32**.

# Sound Canvas ROMs {#sc55-roms}

The folder with the Roland Sound Canvas's ROM files, which the Sound
Canvas needs and which don't come with Rust-DOS. Any file names work, in
subfolders or zip archives too. Enter picks the folder; **default** looks
in Rust-DOS's configuration directory and in DOSBox Staging's
`soundcanvas-roms`.

The firmware is Roland's. Where the page has *Download the Sound Canvas
ROMs...*, that asks first, then fetches the model's ROMs from the copy the
Internet Archive keeps, checks each file against the known dumps, and puts
them in the configuration directory. Only download them if you have the
right to use them.

# Sound Canvas model {#sc55-model}

Which Sound Canvas plays. **auto** takes the **SC-55** v1.21 if its ROMs
are there, which most games were written for, else the **SC-55mkII**,
else any other there is. The list has the models whose ROMs were found.

# MIDI port {#midi-port}

The MIDI port of your computer that *host MIDI port* sends music to: a
real synthesizer, or a program such as FluidSynth or munt.

# Parallel port DAC {#lpt-dac}

A simple sound device on the printer port, which some games of the late
1980s and early 1990s play speech and sound effects through:

- **Disney Sound Source**: pick it where a game offers it.
- **Covox Speech Thing**: for games that offer a *Covox* or *LPT DAC*.

Most games sound better on the Sound Blaster; leave it at **none**
unless a game has nothing better.

# Tandy/PCjr sound {#tandy-sound}

The three-voice sound chip of the Tandy 1000 and PCjr. **auto** has it
with those video cards. **on** adds it to any machine, for games that
offer *Tandy* sound with VGA graphics.

# Timer 2 gate at startup {#pit2-gate-at-start}

**on** starts the PC speaker's timer (PIT channel 2) counting with the
speaker silent, for games that read it without setting it up. Bao Xiao
San Guo Zhi needs it for its random numbers: with it **off**, every roll
comes out the same. Real PCs start with it **off**.

# Hard disk noise {#hard-disk-noise}

Plays the sounds of a hard disk: **seek-only** the heads moving on each
access, **on** also its spinning and humming. For the feel of an old PC;
best with a *Hard disk speed* below **maximum**.

# Floppy disk noise {#floppy-disk-noise}

Plays the sounds of a floppy drive: **seek-only** the heads moving,
**on** also its motor. Best with a *Floppy disk speed* below **maximum**.

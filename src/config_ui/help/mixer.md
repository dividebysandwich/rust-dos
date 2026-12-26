# Master volume {#master-volume}

The volume of all sound together. **100%** plays the sound as the cards
make it; up to **200%** makes quiet games louder.

While the game waits behind this window, this page plays the last
seconds of each sound source over again, at the volumes set here, so you
hear a change at once. **Space** (a gamepad's Start, or the RetroPad's
Y) runs the game instead, and again pauses it.

> **Ctrl+F8** turns all sound off and on while a game runs.
> **Ctrl+Shift+F7** and **Ctrl+Shift+F8** turn this volume down and up
> in steps of 5% while it runs, and this page shows the new level.

# Volume {#volume}

The volume of one sound source, **100%** being as loud as the card makes
it, from **0%** (silent) to **200%**. The meter at the right shows how
loud it plays now, so you can see which source a sound comes from:

- **PC speaker**: beeps, and the music of the earliest games.
- **Sound Blaster**: sound effects and speech.
- **FM synthesizer**: AdLib and Sound Blaster music.
- **Gravis Ultrasound**, **MIDI**: music.
- **AWE32 wavetable**: the AWE32's music, apart from its Sound Blaster
  sound.
- **CD audio**: music played from a game's CD.
- **Covox/Disney**, **Tandy/PCjr**: those sound devices' speech, sound
  and music.
- **Disk noise**: the hard and floppy disk sounds.

For instance, if a game's music drowns the speech, turn down **FM synthesizer** or
**MIDI**.

# PC speaker filter {#speaker-filter}

Softens the PC speaker's harsh beeps to sound like the small speaker in a
real PC. Leave it **on**, unless you like the raw square wave.

# Sound Blaster filter {#sb-filter}

**auto** filters the Sound Blaster's sound as the real card of the chosen
model did, making old low-quality samples less hissy. **off** plays them
unfiltered: crisper, but harsher.

# Sound Blaster coupling {#sb-coupling}

The capacitor on the real card's output, the Sound Blaster's, the
AdLib's or the AdLib Gold's. A program can leave the card's DAC or its
FM synthesizer at a level other than silence; with this **on**, that
level fades out within a fraction of a second, as on the real card.
**off** keeps it in the mix as a constant offset, heard as a thump when
it changes.

# Reverb {#reverb}

Adds the echo of a room, from **tiny** to **huge**, to the music of the FM
synthesizer, the Ultrasound and MIDI. **medium** or **large** gives flat
FM music some depth. Sound effects stay dry.

# Chorus {#chorus}

Makes the music of the FM synthesizer, the Ultrasound and MIDI sound
fuller and wider, from **light** to **strong**.

# Dry/wet mix {#effect-mix}

How much of the effect you hear: **0%** the music alone, **50%** the music
and the effect both in full, **100%** the effect alone.

# Sound buffer {#audio-buffer}

How much sound waits for the host's sound device, each bit of it heard
that much later. The **sound buffer** is the device's own (**512 frames**,
about 12 ms, by default). The **prebuffer** is kept on top of it for a
video frame that comes late (**20 ms** by default). Smaller values make
sound effects follow what happens on screen sooner. If the sound
crackles, the host can't keep up: make them larger again.

Games add their own delay: Descent's Ultrasound driver, for example,
mixes its sound effects 50 to 80 ms ahead of what plays, as on a real
card.

# A play without a window to notify, and a mono primary buffer

Messiah (Shiny, 2000; MessiahD3D.exe of Update 0.2) does two things with
sound that this probe asks Windows 98 SE about, for the game fixes
`messiah-music-loop` and `messiah-stereo`:

- It opens the `cdaudio` device before it creates its window and keeps
  the window handle it had then, 0. Every MCI_PLAY it makes with
  MCI_NOTIFY has that 0 in `dwCallback`, and its window procedure waits
  for MM_MCINOTIFY to start a looping track again.
- It sets DirectSound's primary buffer to 22050 Hz, 16 bits and one
  channel, at DSSCL_PRIORITY.

`nullntfy.c` plays track 1 of a disc to track 2 in TMSF with the game's
flags (MCI_NOTIFY, MCI_FROM, MCI_TO): once with its own window, once with
0 and once with its window again. It logs every MM_MCINOTIFY in the
thread's queue, with the window it is for, and those that reach the window
procedure. Then it opens DirectSound, logs what the card can mix, and reads
the primary buffer's format before and after it sets one channel and two.
`build.sh` builds it with MinGW-w64's i686 compiler.

## The runs

Windows 98 SE with DirectX 7 in 86Box 6.0, on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) but for the sound card: a
Sound Blaster 16 without Plug and Play, on IRQ 7. On the installed image,
Windows has a Sound Blaster entry with IRQ 7, and with the standard
machine's card DirectSoundCreate fails with DSERR_ALLOCATED (#4091). The
disc is a CUE sheet of two silent audio tracks of 6 s:

    FILE "silent.bin" BINARY
      TRACK 01 AUDIO
        INDEX 01 00:00:00
      TRACK 02 AUDIO
        INDEX 01 00:06:00

with 12 s of zeros (2,116,800 bytes) as `silent.bin`.

```
rust-dos-lock shared --name guest-probe-nullntfy -- \
    python tools/guest_probe.py --kind windows --image w98se-dx7.img \
    --put fixtures/probe-null-notify-mono-primary/NULLNTFY.EXE='C:\PRB\PRB.EXE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --cd silent.cue --set Sound.sndcard=sb16 \
    --set 'Sound Blaster 16.irq=7' --set 'Sound Blaster 16.base=0220' \
    --out fixtures/probe-null-notify-mono-primary/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-null-notify-mono-primary/results-rust-dos.txt
```

rust-dos was main a707e54e8.

## Results

- **With window 0 no message comes.** The play with the window brought one
  MM_MCINOTIFY with MCI_NOTIFY_SUCCESSFUL at the track's end, before and
  after. The play with 0 returned 0 too and played to its end, and no
  MM_MCINOTIFY came, neither to the window nor to the thread's queue. So
  the game's window procedure never hears of a track's end.
- **The primary buffer takes one channel.** SetFormat gives DS_OK and
  GetFormat then gives 1 channel. The card mixes no buffers itself (0
  hardware mixing buffers), so everything the game plays goes through
  that one channel. Two channels work the same way.
- **rust-dos answers the same**, but for GetCaps' flags: this Sound
  Blaster has 4Fh, and rust-dos's device F1Fh.

The order of "the play ended" and the message differs between the runs:
the probe asks for the mode every 0.2 s.

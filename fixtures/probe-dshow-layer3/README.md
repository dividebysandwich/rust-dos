# MPEG Layer-3 Decoder with two application pins

Kar2ouche connects its own source and renderer to the decoder without
using a graph. `layer3.c` does the same. It creates the class through
COM, queries its interfaces and pins, offers compressed audio and logs
the type and allocator given to the renderer. It sends the repository's
short generated test tone in 1,000-byte samples that split MP3 frames.
The log counts the PCM samples received, whether any bytes were nonzero,
and the sizes, flags and times of the first three samples.

Build from an x86 Visual Studio developer prompt at the repository root.
Set `OUT` to an existing build folder and use the shared run lock.

```
rust-dos-lock shared --name layer3-build -- cl /nologo /O1 /Oi- /GS- /arch:IA32 /Fo%OUT%\layer3.obj fixtures\probe-dshow-layer3\layer3.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib ole32.lib strmiids.lib uuid.lib /OUT:%OUT%\layer3.exe
python fixtures/probe-kernel32-win98/subsys.py %OUT%\layer3.exe
```

With the standard Windows 98 SE machine of
[guest-probes.md](../../docs/guest-probes.md) and 86Box 6.0, use the
following command in Git Bash. Set `IMAGE` to the installed system image
and `OUT` to the build folder. Give `--rust-dos` the emulator executable
to run on the built-in Windows as well.

```sh
rust-dos-lock shared --name layer3 -- python tools/guest_probe.py \
    --kind windows --image "$IMAGE" \
    --put "$OUT/layer3.exe=C:\PRB\LAYER3.EXE" \
    --put 'tests/common/cdimage/audio/tone.mp3=C:\PRB\TONE.MP3' \
    --run 'C:\PRB\LAYER3.EXE' --log 'C:\PRB\LAYER3.TXT' --done done \
    --out fixtures/probe-dshow-layer3/results-win98se-86box.txt
```

The stock decoder accepts WAVE format tag 0x55 even with the PCM
subtype. With stereo input at 44,100 Hz it negotiates 16 buffers of
4,608 bytes for signed 16-bit stereo PCM. With mono input it advertises
2,304 bytes at 44,100 Hz and 1,152 bytes at 22,050 Hz. Its first three
stereo samples each span 261,224 units of 100 ns. The six input chunks
bring the output count to 2, 4, 7, 9, 11 and 14. The probe checks the
delivery of nonzero samples without comparing decoder rounding.

When the renderer declines to supply an allocator or refuses its own at
notification, Windows offers another. If the renderer refuses both,
Windows disconnects it. A request for 20 buffers of 8,192 bytes with
alignment 4 and prefix 8 yields 16 buffers of 4,608 bytes with alignment
4 and prefix 8. Even a header with a nonstandard rate or three channels
gets a corresponding PCM type. The probe tests those declarations only,
without trying to play them.

Windows delivers two samples for a fresh chunk between BeginFlush and
EndFlush. Starting over after EndFlush, then sending the entire tone
twice more, brings the count to 42 samples before end of stream.

When In disconnects first, Out keeps the renderer and the original
44,100 Hz connection type. It enumerates no types until In reconnects.
After a 22,050 Hz source connects, Out enumerates 22,050 Hz but still
reports 44,100 Hz for its connection. Windows allows pause, run and
stop in this state. The probe sends no samples with mismatched types.

The Rust split-frame regression also uses `low-rate.mp3`, ten repeats
of the repository's 440 Hz and 660 Hz test tone. This MPEG-2 stereo
stream has just three bytes of main data in each 24-byte frame. Some
frames refer back 155 bytes. Reproduce the input from the repository
root with FFmpeg and the LAME encoder.

```sh
rust-dos-lock shared --name low-rate -- ffmpeg -stream_loop 9 \
    -i tests/common/cdimage/audio/tone.wav -map_metadata -1 \
    -ar 24000 -ac 2 -codec libmp3lame -ab 8k -write_xing 0 \
    -id3v2_version 0 -f mp3 low-rate.mp3
```

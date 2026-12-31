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
    --put 'tests/common/cdimage/audio/low-rate.mp3=C:\PRB\LOW.MP3' \
    --put 'tests/common/cdimage/audio/mono.mp3=C:\PRB\MONO.MP3' \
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
After a 24,000 Hz source connects, Out enumerates 24,000 Hz but still
reports 44,100 Hz for its connection. Windows allows pause, run and
stop in this state. A 44,100 Hz compressed stream still plays through
this connection, with timestamps 240,000 units apart.

The output accepts explicit PCM by major type and subtype, filling in a
partial type from the input. The first 14-frame tone has nonzero audio.
The 22,050 Hz mono tone yields 14 buffers of 1,152 bytes. The 24,000 Hz
stereo tone yields 127 buffers of 2,304 bytes. When the input declares
44,100 Hz stereo but carries 22,050 Hz mono, three buffers have 4,608
bytes each and one has 2,304. A buffer too small for one decoded frame
gets no samples.

The probe checks the two pin identities, enumerator and pin lifetimes,
graph and clock connections, streaming with and without times, partial
frames across stop and flush, and a renderer that refuses delivery.
Stop decommits the input allocator. The last four allocator cases
exercise insufficient space, too few buffers, a failed Decommit and a
failed Commit. The first two use another allocator. A failed Decommit
still leaves the filter stopped. Pause returns a failed Commit.

The five split cases send 100 and 317 bytes from the first frame. None
gives output until the next header arrives. BeginFlush, EndFlush and
both together preserve that frame, just like the uninterrupted case.
Stop discards it.

Windows uses the input declaration to time each frame, even when the
compressed rate changes on a live connection. At 44,100 Hz, one frame
of TONE spans 261,224 units and two frames of LOW in the same buffer
span 522,448. At 24,000 Hz the same inputs give 240,000 and 480,000.
The probe repeats this at 32,000 and 48,000 Hz. An explicit 32,000 Hz
output on a 44,100 Hz input still gives 261,224 and 522,448.

When an allocator returns a different buffer size or count, even a
larger one, Windows uses another allocator. Higher alignment and prefix
work. When the renderer explicitly connects with a 9,216-byte sample
size, Windows groups the 14 stereo frames into seven samples. At
65,536 bytes it sends one sample of 64,512 bytes. For a requested size
of 2,304, even an explicit 16-bit format yields no sample for these
4,608-byte frames. At 4,608 bytes, even an 8-bit declaration gets all
14 samples. The probe checks the counts and lengths in these cases,
without comparing every PCM value.

The Rust split-frame regression also uses `low-rate.mp3`, ten repeats
of the repository's 440 Hz and 660 Hz test tone. This MPEG-2 stereo
stream has just three bytes of main data in each 24-byte frame. Some
frames refer back 155 bytes. Reproduce the input from the repository
root with FFmpeg and the LAME encoder. The second command makes the
mono input from one copy of the same tone.

```sh
rust-dos-lock shared --name low-rate -- ffmpeg -stream_loop 9 \
    -i tests/common/cdimage/audio/tone.wav -map_metadata -1 \
    -ar 24000 -ac 2 -codec libmp3lame -ab 8k -write_xing 0 \
    -id3v2_version 0 -f mp3 low-rate.mp3
rust-dos-lock shared --name mono -- ffmpeg \
    -i tests/common/cdimage/audio/tone.wav -map_metadata -1 \
    -ar 22050 -ac 1 -codec libmp3lame -ab 32k -write_xing 0 \
    -id3v2_version 0 -f mp3 mono.mp3
```

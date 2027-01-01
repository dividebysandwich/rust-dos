# What IGraphBuilder::Render does with a program's own pin

A program can add its own source filter to a DirectShow graph and ask
the graph to play what comes from its output pin: IGraphBuilder::Render.
Soldiers of Anarchy plays its MP3 music and speech this way, from its
archives. `render.c` has such a source, in the form that the SDK's async
reader has (its pin offers MEDIATYPE_Stream and IAsyncReader), and logs
each call that the graph makes to it, what Render returns, and the
filters and connections that the graph has then.

| File | System |
|---|---|
| `results-win98se-86box.txt` | Windows 98 SE (4.10.2222A, US) with DirectX 7 in 86Box 6.0, a Sound Blaster 16, 2027-01-01 |
| `results-win98se-86box-sound-taken.txt` | the same, up to its first fault, while another program had the sound device |

## Running it

    i686-w64-mingw32-gcc -O1 -mwindows -march=i486 -o render.exe \
        render.c -lole32 -loleaut32 -lstrmiids -luuid -lwinmm
    python mkavi.py .

`guest_probe.py` runs it with `--kind windows`. It reads its files from
`C:\PRB`: `tests/common/cdimage/audio/tone.mp3` and `tone.wav` as
TONE.MP3 and TONE.WAV, and the films that `mkavi.py` writes. The log is
`C:\PRB\RENDER.TXT`.

The machine's sound has to open, or Render refuses every sound with
80040256 (VFW_E_NO_AUDIO_HARDWARE), and QUARTZ.DLL faults for the AVI
with sound, as the second log shows. It is from a build of `render.c`
that didn't wait for DirectSound and ended at a fault. The program
waits for Windows' start sound to end, and its log starts with what
waveOutOpen and DirectSoundCreate answer. The image used here has sound
with
`--set Sound.sndcard=sb16 --set 'Sound Blaster 16.irq=7'`.

## What Windows 98 SE does

- Render goes by the pin's media types. MEDIATYPE_Stream goes to a
  splitter: MPEG1Audio to the MPEG-I Stream Splitter, WAVE to the Wave
  Parser, Avi to the AVI Splitter. The splitter reads through
  IAsyncReader, and the graph adds the decoder and the renderer behind
  it.
- The program's filters come first. A Layer-3 decoder that the program
  added is offered the source's pin, refuses it with 8004022A
  (VFW_E_TYPE_NOT_ACCEPTED), and is then used behind the splitter.
- What it returns:

| The pin | Render |
|---|---|
| MP3, WAV or AVI that plays | 0 |
| no pin | 80004003 |
| of a filter that isn't in the graph | 8004025F |
| an input pin | 80040218 |
| an output pin without types | 80040231 |
| connected already, whether the graph runs or not | 80040204 |
| disconnected after that | 0, through new filters |
| a WAV or another file as MPEG1Audio | 80040218 |
| an MP3 as WAVE | 8004022F |
| an MP3 without a subtype, or an empty file | 8004022A |
| a stream without IAsyncReader, or of an unknown type | 80040218 |
| an AVI of which nothing plays | 80040255 |
| a pin that pushes PCM or MP3 | 0 |

- After a failure the pin is free again and the graph has only the
  filters that it had before.
- An AVI with one part that plays and one that doesn't makes QUARTZ.DLL
  fault inside Render, with unknown pictures as with unknown sound. The
  log has each in a process of its own. RenderFile takes the same files:
  it answers 40242 (VFW_S_PARTIAL_RENDER) for unknown sound and 40257
  (VFW_S_VIDEO_NOT_RENDERED) for unknown pictures.

  RenderFile answers 0 for A-law, u-law, TrueSpeech and GSM 6.10 sound,
  and 40242 for the film whose sound says it is MPEG audio of layer I.
  That film's sound is noise, so the answer says little about real
  layer I sound.
- A graph that plays sound alone shows no window. One with the caption of
  the video renderer's exists, hidden. An MP3 that MCI's MPEGVideo plays
  shows none either, and `status window handle` answers error 274.
- A stream that ends before its Length plays what it has. An MP3's
  duration is its Length at the bit rate of its frames.
- The WAV's first play from the program's reader ends with EC_ERRORABORT
  (3, 8004022F), and its second, after SetPositions(0),
  with EC_COMPLETE. RenderFile of the same file ends with EC_COMPLETE the
  first time, so the error comes from how the Wave Parser reads through
  this program's reader.
- A graph takes two streams. It plays a pin's MP3 after RenderFile of a
  WAV to the end. Two pins are rendered too, but the WAV's error ends
  that play.
- While the graph runs, RemoveFilter of the source answers 80040224
  (VFW_E_NOT_STOPPED) and changes nothing. The graph's Release stops the
  source, disconnects its pin and lets go of it.
- A free pin rendered while the graph runs gives 0, and the source is in
  the running state. WaitForCompletion then answers 80040227
  (VFW_E_WRONG_STATE), after another Run too. After Stop and Run the
  stream plays to its end.
- RenderFile after Render adds the file to the graph. Once the source is
  removed, the file plays alone.
- Reconnect of the source's pin answers 0 and connects it to the splitter
  again, but leaves the splitter's output free: GetDuration answers
  80004001, the graph is silent, and its play ends with EC_COMPLETE.
  While a graph runs, Reconnect answers 0 too and leaves the source's pin
  free. The log doesn't show whether the sound goes on.

## What rust-dos does differently

- For the partly playable AVI, Render answers as RenderFile does. A film
  whose sound Windows plays and rust-dos doesn't is silent here, with the
  same answer of 0.
- The pin and its reader get fewer calls, and in another order: none for
  IStreamBuilder, ConnectedTo first, no flushes, and none at Reconnect.
  While the graph runs, Reconnect leaves the pin connected.
- The decoder that the program added isn't used behind the splitter.
- An MP3's duration is that of its decoded sound. A WAV's play ends with
  EC_COMPLETE, and no EC_CLOCK_CHANGED (13) comes before it.
- The splitter reads the whole stream while it connects, on the thread
  that calls Render, and the graph's enumerator doesn't list the
  splitter, the decoder or the renderer.
- A graph plays one stream: RenderFile after Render takes its place, and
  Render of a second pin, or after RenderFile, answers 80040218.
- A pin that pushes sound (MEDIATYPE_Audio) gets 80040218: the graph has
  no renderer for it.
- Render never answers 80040256: sound plays without a device.
- RenderFile answers 80040240 for the AVI of which nothing plays, where
  Windows answers 80040255.
- AddFilter of a filter that the graph has already answers 80070057,
  where Windows answers 4022D (VFW_S_DUPLICATE_NAME).
- Right after Run the source is in the running state, where Windows has it
  paused still.

# AMSTREAM's multimedia stream without a film

`AMNOFILM.EXE` shows what `CLSID_AMMultiMediaStream` does when its film
couldn't be opened. Hell-Copter (#5124) and Galaga: Destination Earth
(#4390) go on with such a stream without a look at any result.

It adds a video and an audio stream, opens a file that isn't there, a
folder, a text file, an empty name, a file of sound alone or nothing, and
takes a sample, on a surface of AMSTREAM's or of its own. It then calls the
sample and the stream while the stream is stopped, runs and is stopped
again. Then it:

- looks at the end-of-stream event at each step, for streams with and
  without a video stream, the audio renderer, a sample and a film;
- gives `SetFormat` a size and a pixel format, each alone and both, without
  a sample and with one, and before a film is opened;
- opens names and files of other kinds.

The film is one of its own, 5 pictures of 32 by 24 in 256 colours. The log
is `C:\PRB\AMNOFILM.TXT`.

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with an image that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-amstream-no-film/amnofilm.exe=C:\PRB\AMNOFILM.EXE' \
        --run 'C:\PRB\AMNOFILM.EXE' --log 'C:\PRB\AMNOFILM.TXT' \
        --done done --timeout 1500 --out OUT --work WORK

- `results-win98se-86box.txt`: Windows 98 SE with DirectX 6.1 on a
  Voodoo3, with a desktop of 256 colours.
- `results-rust-dos.txt`: rust-dos, with a 16-bit desktop.

## What Windows does

Without a film:

- `CreateSample` and `AllocateSample` make a sample. A surface that AMSTREAM
  makes is 100 by 100, in the desktop's format and in system memory.
- `SetFormat` changes that size. A pixel format alone keeps the size, and a
  size alone brings back the desktop's format. A width without a height does
  nothing. While there is a sample, a size, a pixel format or both return
  MS_E_SAMPLEALLOC, the sample's own too.
- `Update` returns MS_E_NOTRUNNING on a stopped stream, and at once
  MS_S_ENDOFSTREAM on a running one. `CompletionStatus` returns what the
  last `Update` of a running stream did, and S_OK before it.
- `GetFormat` and `GetTimePerFrame` return MS_E_NOSTREAM, and
  `GetMediaStream` doesn't know the audio stream that
  AMMSF_ADDDEFAULTRENDERER added.
- `GetDuration` returns S_FALSE and 0, and `Seek` returns E_NOTIMPL, on a
  stream that never ran, runs or is stopped.
- The end-of-stream event is set as the stream starts to run, if its video
  stream has a sample. The audio renderer alone needs none. It stays unset
  with no streams, or with a video stream without a sample.

With or without one:

- `GetEndOfStreamEventHandle` returns MS_E_BUSY while the stream runs, past
  the film's end too, and leaves the program's variable alone.
- `OpenFile` returns VFW_E_CANNOT_CONNECT for a text file, an empty file, a
  film cut short and one of an unknown codec, and VFW_E_NOT_FOUND for a file
  or a folder that isn't there and a name with a wildcard. Other errors come
  as they are: E_ACCESSDENIED for a folder and a drive's root,
  ERROR_BAD_PATHNAME for an empty name, ERROR_SHARING_VIOLATION and
  ERROR_BAD_NETPATH.
- `OpenFile` returns VFW_E_CANNOT_CONNECT for a film of another size than
  `SetFormat` gave, or than the 100 by 100 of a sample made before it.

## Where rust-dos differs

- rust-dos doesn't open a file of sound alone (#5131), so its stream is one
  without a film there.
- A film without a sample, or whose sample isn't updated to the end, never
  sets the end-of-stream event on Windows. rust-dos sets it when the film's
  time is over.
- With a film open, `SetFormat` of a width with a height of 0 returns
  88760250 on Windows, and the film is gone. rust-dos keeps it.
- After an update that is still pending, `Update` on a stopped stream
  returns MS_E_BUSY in rust-dos, and MS_E_NOTRUNNING on Windows.
- `GetFormat` gives the desktop's pixel format in rust-dos, and one of 32
  bits on Windows. The desktops differ in their depth.

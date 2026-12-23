# AMSTREAM's multimedia stream without a film

`AMNOFILM.EXE` shows what `CLSID_AMMultiMediaStream` does when its film
couldn't be opened. Hell-Copter (#5124) and Galaga: Destination Earth
(#4390) go on with such a stream without a look at any result.

It adds a video and an audio stream, opens a file that isn't there, a
folder, a text file or nothing, and takes a sample, on a surface of
AMSTREAM's or of its own. It then calls the sample and the stream while the
stream is stopped, runs and is stopped again. It does the same with an
empty name, with a file of sound alone, which AMSTREAM opens, and for
`GetEndOfStreamEventHandle` alone, and gives `SetFormat` a size and a pixel
format, each alone and both. The log is `C:\PRB\AMNOFILM.TXT`.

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

- `CreateSample` makes a sample. A surface it makes itself is 100 by 100,
  in the desktop's format and in system memory. `SetFormat` changes that
  size. A pixel format alone keeps the size, and a size alone brings back
  the desktop's format. While there is a sample, a size alone returns
  MS_E_SAMPLEALLOC, as a pixel format does. `AllocateSample` makes a sample
  too.
- `Update` returns MS_E_NOTRUNNING on a stopped stream, and at once
  MS_S_ENDOFSTREAM on a running one. `CompletionStatus` then returns the
  same.
- `GetFormat` and `GetTimePerFrame` return MS_E_NOSTREAM, and
  `GetMediaStream` doesn't know the audio stream that
  AMMSF_ADDDEFAULTRENDERER added.
- `GetDuration` returns S_FALSE and 0, and `Seek` returns E_NOTIMPL.
- `OpenFile` returns VFW_E_NOT_FOUND for a file that isn't there,
  E_ACCESSDENIED for a folder, VFW_E_CANNOT_CONNECT for a text file and
  ERROR_BAD_PATHNAME (800700A1) for an empty name.
- `GetEndOfStreamEventHandle` returns MS_E_BUSY and no handle while the
  stream runs, with a file of sound open too. The event is set once a stream
  without a film has run.

## Where rust-dos differs

rust-dos doesn't open a file of sound alone (#5131), so its stream is one
without a film there. The desktops differ in their depth.

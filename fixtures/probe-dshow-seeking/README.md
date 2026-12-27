# DirectShow `IMediaSeeking` and `IMediaPosition` on `AMMultiMediaStream` and `FilterGraph` (Windows 98 SE)

`probe.c` exercises `quartz.dll` and `amstream.dll` on Windows 98 SE:

- **A (`AMMultiMediaStream` pre-`OpenFile`)**: `GetCapabilities`, `IsFormatSupported`, `QueryPreferredFormat`, `GetTimeFormat`, `IsUsingTimeFormat`, `GetDuration`, `GetAvailable`, and `IMediaPosition::get_Duration` before opening a file.
- **B (`AMMultiMediaStream` video-only 25 fps, 12 frames)**: `IsFormatSupported` (`MEDIA_TIME`, `FRAME`, `BYTE`, `NONE`, unknown GUID), `SetTimeFormat` (unsupported -> `E_FAIL`, `NONE` -> `S_OK`, `FRAME` -> `S_OK`), `QueryPreferredFormat` (remains `TIME_FORMAT_MEDIA_TIME`), `GetTimeFormat`, `IsUsingTimeFormat`, `GetDuration` (`12`), `GetCurrentPosition`, `GetStopPosition`, `GetAvailable` (`0..12`), `SetPositions` (`AM_SEEKING_ReturnTime` writes back `REFERENCE_TIME` 100-ns units; relative seek; negative absolute seek -> `E_INVALIDARG`; past-end seek clamps to `12`), `ConvertTimeFormat` (including `NULL` format pointers, negative values, and `TIME_FORMAT_NONE` -> `E_INVALIDARG`), and `IMediaPosition` while `IMediaSeeking` is in `TIME_FORMAT_FRAME`.
- **C (`AMMultiMediaStream` video+audio with `AMMSF_ADDDEFAULTRENDERER`)**: confirms `TIME_FORMAT_FRAME` is supported and `SetTimeFormat(FRAME)` returns `S_OK`.
- **D (`AMMultiMediaStream` 30 fps, 12 frames)**: confirms 100-ns rounding (`FRAME 1 -> 333334`, `MEDIA 333333 -> 0`, `MEDIA 333334 -> 1`, `SetPositions(abs 1, ReturnTime) -> 333334`).
- **E (`IGraphBuilder::RenderFile`)**: confirms `TIME_FORMAT_FRAME` support, `GetDuration` (`12`), and `SetPositions(abs 6, ReturnTime) -> 2400000` on rendered AVI graphs.

## Building and running

From an x86 Visual Studio developer command prompt in a scratch directory:

```cmd
call build.cmd
```

`results-win98se-86box.txt` was recorded on Windows 98 SE in 86Box 6.0 (standard AX6BC, Pentium II, S3 ViRGE configuration from `docs/guest-probes.md`):

```sh
rust-dos-lock shared --name guest-probe-dshow-seeking -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put DSSEEK.EXE='C:\DSSEEK\DSSEEK.EXE' --run 'C:\DSSEEK\DSSEEK.EXE' \
    --log 'C:\DSSEEK\RESULTS.TXT' --done done \
    --out fixtures/probe-dshow-seeking/results-win98se-86box.txt
```

# AMSTREAM.DLL guest COM IDirectDraw wrapper probe

Checks how Windows 98 SE's `AMSTREAM.DLL` (`CLSID_AMMultiMediaStream`) handles
a program's own COM wrapper around `IDirectDraw` (as used by Motocross Madness
2's `BLADE.DLL`, issue #4380).

## Cases in `amprb.c`

- **A1 (`AddMediaStream` error cases):** Passing a guest COM object whose
  `QueryInterface` returns `E_FAIL` or `E_NOINTERFACE` for `IID_IDirectDraw`
  on fresh `IAMMultiMediaStream` instances.
- **A2 (`AddMediaStream` + duplicate):** Passing a guest `IDirectDraw` wrapper
  `W1` to `AddMediaStream(..., &MSPID_PrimaryVideo, 0, NULL)`, then a second
  video stream `W2` (expecting `MS_E_PURPOSEID`).
- **A3 (`GetDirectDraw` & `SetDirectDraw`):** `GetDirectDraw(NULL)`
  (`E_POINTER`), `GetDirectDraw(&out)` (`AddRef`), `SetDirectDraw(W2)`,
  `SetDirectDraw(NULL)`, `GetDirectDraw` after `NULL`, and `SetDirectDraw(W1)`.
- **A4 (`CreateSample(NULL)` & `SetDirectDraw` with live samples):**
  `CreateSample(NULL, NULL, 0, &sample)` before and after `SetFormat`,
  checking the `DDSURFACEDESC` passed to `W1->CreateSurface`, and calling
  `SetDirectDraw(W1)` (same object) vs `SetDirectDraw(W2)` (different object)
  while a sample is alive.
- **A5 (`Release` lifetime):** Releasing `IDirectDrawMediaStream`,
  `IMediaStream`, and `IAMMultiMediaStream` in order and checking when
  `W1->Release` runs.

## Reference run

- `results-win98se-86box.txt`: Windows 98 SE (`GetVersion C0000A04`) in
  86Box 6.0 via `tools/guest_probe.py`.
- `results-rust-dos-pr4381.txt`: rust-dos built-in Windows 98 SE
  (`win32_version=98se`) on the PR #4381 branch.

Key observations on Windows 98 SE:

1. `AddMediaStream` queries `pStreamObject` for `IID_IAMMediaStream`,
   `IID_IMediaStream`, and `IID_IDirectDraw`. If none succeed (whether
   `E_FAIL` or `E_NOINTERFACE`), it still creates the video stream with no
   DirectDraw and returns `S_OK`.
2. `SetDirectDraw` calls `AddRef` directly on the given `IDirectDraw*` (not
   `QueryInterface(IID_IDirectDraw)`).
3. While samples exist (`v.samples > 0`), `SetDirectDraw` with the same
   DirectDraw object returns `S_OK` without calling `AddRef`, while a
   different DirectDraw object returns `MS_E_SAMPLEALLOC` (`0x80040401`).
   (Calling `SetDirectDraw(NULL)` while samples exist crashes Win98SE
   `AMSTREAM.DLL` via a NULL dereference in `QueryInterface(IID_IUnknown)`,
   so the probe omits it and rust-dos returns `MS_E_SAMPLEALLOC`.)
4. `CreateSample(NULL, ...)` passes `dwSize=108`,
   `dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY` (`0x00000840`),
   and `dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT` (`0x00000007`) before
   `SetFormat`, adding `DDSD_PIXELFORMAT` (`0x00001007`) after `SetFormat`.
5. On `Release`, `W1->Release` runs when the last reference to the video
   stream drops (`IAMMultiMediaStream::Release`).
6. Pre-existing differences outside this PR's scope: Win98SE `OpenFile`
   returned `VFW_E_CANNOT_CONNECT` (`0x80040217`) on the 8-bit 86Box desktop
   (using a 100x100 default surface size before `SetFormat`), and Win98SE
   `GetDirectDraw` after `SetDirectDraw(NULL)` returned `NULL` whereas
   rust-dos lazily creates a built-in DirectDraw in `ddraw_of`.

# The order of MSACM32's checks on Windows 98 SE

Wine's conformance test `msacm32/msacm.c` (tests/conformance) failed in
two places under the built-in MSACM32, and passed all 432 of its checks
on Windows 98 SE in 86Box:

- `msacm.c:110`: `acmDriverDetails((HACMDRIVERID)1, NULL, 0)` gave
  MMSYSERR_INVALHANDLE where the test wants MMSYSERR_INVALPARAM;
- `msacm.c:315`: `acmFormatEnum` of a driver the program opened, with
  room for that driver's largest format (`ACM_METRIC_MAX_SIZE_FORMAT`
  of the driver), gave MMSYSERR_INVALPARAM where the test wants
  MMSYSERR_NOERROR.

This probe asks Windows 98 SE's MSACM32 (`acmGetVersion` 4.03) about
both. `acmord.c` calls `acmDriverDetailsA` and `acmDriverDetailsW` with a
bad handle (1 or NULL) and the first driver `acmDriverEnum` lists, with
no structure, one whose `cbStruct` is 0, 3 or 4 and a whole one, and
flags 0 or 1. It then calls
`acmFormatEnumA` for any format (WAVE_FORMAT_UNKNOWN, flags 0) with no
driver and with each driver opened, with as much room for the format as
`acmMetrics` gives as the largest, a byte less and a byte more, and logs
the result and the number of formats listed.

`build.sh` builds `ACMORD.EXE` with MinGW's compiler, without a C
runtime, as Windows 98's MSVCRT.DLL lacks what MinGW's startup code
imports.

## The run

Windows 98 SE (Windows 4.10, build 2222) on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0, with nothing
changed by `--set`. The log is `results-win98se-86box.txt`, with CRLF
turned into LF:

```
rust-dos-lock shared --name guest-probe-acmord -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put ACMORD.EXE='C:\ACMORD\ACMORD.EXE' --run 'C:\ACMORD\ACMORD.EXE' \
    --log 'C:\ACMORD\ACMORD.TXT' --done done \
    --out fixtures/probe-acm-check-order/results-win98se-86box.txt
```

On rust-dos, the conformance test `msacm32/msacm.c` passes all 174 of
its checks (`tests/conformance/expected.txt`): 43 for each of the three
drivers built in, where Windows 98 SE had nine.

## Results

**acmDriverDetailsA checks the structure, then the handle, then the
flags; acmDriverDetailsW checks the handle, then the structure, then
the flags.** No structure, or a `cbStruct` under 4 (0 or 3 here),
gives MMSYSERR_INVALPARAM (11) from the A function with a bad handle or
bad flags as well; the W function gives MMSYSERR_INVALHANDLE (5) for a
bad handle first. A `cbStruct` of 4 is enough for both. A structure
with a bad handle (1 or NULL) gives MMSYSERR_INVALHANDLE from both,
with bad flags as well, and the good handle with a structure and bad
flags gives MMSYSERR_INVALFLAG (10). The A function behaves as if it
checked the program's ANSI structure and then called the W function.

**acmFormatEnumA wants room for the largest format of the driver it
lists.** With a driver opened, room for that driver's largest format,
or more, lists its formats; a byte less gives MMSYSERR_INVALPARAM and
lists none. With no driver, the largest is that of all drivers, 50
bytes, and less than that gives MMSYSERR_INVALPARAM, even room that
holds PCM's 16 bytes.

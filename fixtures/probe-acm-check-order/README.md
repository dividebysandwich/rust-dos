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
flags 0 or 1, then with a structure at an unreadable address and one
whose `cbStruct` runs past the end of a committed page. It then calls
`acmFormatEnumA` for any format (WAVE_FORMAT_UNKNOWN, flags 0) with no
driver and with each driver opened, with as much room for the format as
`acmMetrics` gives as the largest, a byte less and a byte more, and logs
the result and the number of formats listed; also acmFormatEnumW, and,
with no driver and with each 50-byte driver opened, the PCM formats
with ACM_FORMATENUMF_WFORMATTAG, CONVERT and SUGGEST at rooms of 16,
17, 49 and 50 bytes.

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

**acmDriverDetailsA checks the structure, then the handle, then the flags;
acmDriverDetailsW checks the handle, then the structure, then the flags.**
The structure fails with MMSYSERR_INVALPARAM (11) when it is missing, at an
address that can't be read (1), has a `cbStruct` under 4 (0 or 3 here), or
has a `cbStruct` that runs past the end of the memory it is in. The A
function gives that with a bad handle or bad flags as well; the W function
gives MMSYSERR_INVALHANDLE (5) for a bad handle first (1; NULL was tried
only with a whole structure, where it gives 5 too). A `cbStruct` of 4 is
enough for both. The good handle with a good structure and bad flags gives
MMSYSERR_INVALFLAG (10) from both.

**acmFormatEnumA and W want room for the largest format of the driver they
list, for what was tried.** With a driver opened, room for that driver's
largest format, or more, lists its formats; a byte less gives
MMSYSERR_INVALPARAM and lists none. With no driver, the largest is the one
acmMetrics gives with no object, 50 bytes on this machine, and less than
that gives MMSYSERR_INVALPARAM. That holds for any format (flags 0) and for
the PCM formats asked for with ACM_FORMATENUMF_WFORMATTAG,
ACM_FORMATENUMF_CONVERT or ACM_FORMATENUMF_SUGGEST: with MS-ADPCM opened,
or no driver, 49 bytes give MMSYSERR_INVALPARAM even for PCM's 16-byte
formats, and 50 list them. Those flags weren't tried with the smaller
drivers here; [probe-acm-enum-convert](../probe-acm-enum-convert/README.md)
tries CONVERT and SUGGEST with them, and logs which formats they list.

`results-rust-dos.txt` is the same program on rust-dos's built-in Windows
98 SE, from a build of the pull request's branch, through the same script
with `--no-86box --rust-dos`. Its acmDriverDetails lines are the same as
Windows 98 SE's. The built-in MSACM32 has three drivers, where this Windows
98 SE has nine, so its lists differ, as they do with CONVERT and SUGGEST,
where the built-in codecs don't encode (#578); its room checks give the
same results.
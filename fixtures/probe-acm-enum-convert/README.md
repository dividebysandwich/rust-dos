# What acmFormatEnum lists with CONVERT and SUGGEST on Windows 98 SE

`acmFormatEnum` with ACM_FORMATENUMF_CONVERT lists the formats a source
format converts to, and with ACM_FORMATENUMF_SUGGEST the formats the
drivers suggest for it. The built-in MSACM32 gave ACMERR_NOTPOSSIBLE
for both (#3999), where Windows 98 SE lists formats
([probe-acm-check-order](../probe-acm-check-order/README.md) counted
them). This probe logs which.

`acmconv.c` calls `acmFormatEnumA` with no driver, and then with each of
the three drivers that rust-dos builds in opened (MS-PCM, Microsoft IMA
ADPCM, MS-ADPCM), from eleven source formats: PCM of 8 bits mono at
11,025 Hz, 16 bits mono at 22,050 Hz, 16 bits stereo at 44,100 Hz, 8
bits stereo at 8,000 Hz and 16 bits mono at 32,000 Hz, and MS ADPCM and
IMA ADPCM mono at 22,050 and 11,025 Hz, stereo at 22,050 Hz and mono at
32,000 Hz, with the block sizes their codecs give them. For each it
gives CONVERT and SUGGEST alone, CONVERT with NCHANNELS,
NSAMPLESPERSEC, WBITSPERSAMPLE or WFORMATTAG, SUGGEST with NCHANNELS,
NSAMPLESPERSEC, WBITSPERSAMPLE or WFORMATTAG, CONVERT with SUGGEST, and
CONVERT with SUGGEST and NCHANNELS. pwfx has room for the largest
format (50 bytes with no driver, the driver's largest with one) and
dwFormatTag is the source's tag. The callback logs each format with its
driver, the structure's dwFormatIndex, dwFormatTag, fdwSupport and
cbwfx, and the format's fields; after each call the program logs the
result and what the structure (cbwfx included) and pwfx then hold.

It also tries WFORMATTAG with a dwFormatTag other than the source's,
dwFormatTag 0 or another tag than the source's without WFORMATTAG, a
byte less room than the opened driver's largest, 50 bytes with the
20-byte IMA ADPCM codec, and the flags that ask for wave devices (INPUT,
OUTPUT, HARDWARE with OUTPUT). After "second part" it lists WFORMATTAG
alone for PCM, with each format's driver; CONVERT and SUGGEST with no
driver from sources that aren't quite right (PCM with nAvgBytesPerSec
0 or one more than its rate's bytes, with a block align of 2 for 8-bit
mono, of 12 bits, at 3, 500 and 1,000,000 Hz, MS ADPCM and IMA ADPCM
with nAvgBytesPerSec 0, and MS ADPCM with a block align of 300);
`acmFormatEnumW`
with CONVERT and SUGGEST, each callback logged, from 8-bit PCM, 32,000
Hz PCM and MS ADPCM; a structure used again after CONVERT left a
suggestion's cbwfx in it; and the WFORMATTAG calls with every driver but
MS-PCM disabled through `acmDriverPriority`.

`build.sh` builds `ACMCONV.EXE` with MinGW's compiler, without a C
runtime, as Windows 98's MSVCRT.DLL lacks what MinGW's startup code
imports.

## The run

Windows 98 SE (Windows 4.10, build 2222, MSACM 4.03) on the standard
machine of [guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0,
with nothing changed by `--set`. The log is `results-win98se-86box.txt`,
with CRLF turned into LF:

```
rust-dos-lock shared --name guest-probe-acmconv -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put ACMCONV.EXE='C:\ACMCONV\ACMCONV.EXE' --run 'C:\ACMCONV\ACMCONV.EXE' \
    --log 'C:\ACMCONV\ACMCONV.TXT' --done done \
    --out fixtures/probe-acm-enum-convert/results-win98se-86box.txt
```

`results-rust-dos.txt` is the same program on rust-dos's built-in
Windows 98 SE, through the same script with `--no-86box --rust-dos`,
from a build of the pull request's branch.

## Results

This Windows 98 SE has nine drivers, listed in this order: L&H Codecs,
Microsoft IMA ADPCM, MS-ADPCM, Microsoft GSM 6.10, Microsoft CCITT
G.711, TrueSpeech, Microsoft G.723.1, Indeo audio and MS-PCM. With no
driver, each driver's formats come in that order.

**CONVERT lists, for each driver, its standard formats that the driver
converts the source to, then the driver's suggestion for the source if
it isn't one of them.** MS-PCM lists all 16 of its PCM formats for each
PCM source, and none for an ADPCM one. The ADPCM codecs list their
ADPCM formats of the source's rate and channels for a PCM source of 8
or 16 bits, and for their own ADPCM their PCM formats of its rate and
channels in 8 and 16 bits, in stereo as in mono; a codec lists nothing
for the other codec's ADPCM. For a rate that no standard format has
(32,000 Hz), MS-PCM's 16 are followed by PCM at that rate, each ADPCM
codec lists only an ADPCM format at that rate for PCM, and only PCM of
16 bits at that rate for its own ADPCM. Such a suggestion has
dwFormatIndex 0 and cbwfx its own size (16 for PCM, 20 for IMA ADPCM,
50 for MS ADPCM), where the formats before and after it have the
program's cbwfx.

**SUGGEST lists each driver's suggestions, with dwFormatIndex 0:** one
from each driver that takes the source, but four from L&H Codecs and
two from Microsoft CCITT G.711, one for each of their tags but PCM.
MS-PCM suggests the PCM source itself, and the ADPCM codecs their ADPCM
for PCM, and PCM of 16 bits for their own ADPCM. With CONVERT as well,
the list is SUGGEST's.

**NCHANNELS, NSAMPLESPERSEC and WBITSPERSAMPLE pick from those formats
the ones with the source's channels, rate or bits,** with SUGGEST as
with CONVERT. With WBITSPERSAMPLE an 8-bit PCM source keeps MS-PCM's
8-bit formats and loses the codecs' 4-bit ones, and an ADPCM source
keeps none.

**With WFORMATTAG, CONVERT and SUGGEST list only formats of the
source's tag:** with the PCM converter opened, CONVERT lists its 16 PCM
formats and SUGGEST the source, for a PCM source. With no driver, or
with an ADPCM codec opened, they list nothing and return
MMSYSERR_NOERROR, for each source tried. WFORMATTAG alone lists PCM
from the IMA ADPCM codec, as its 16 PCM formats (#3992), and that codec
converts no PCM to PCM; asking every driver but MS-PCM would list
nothing too. `acmDriverPriority` with ACM_DRIVERPRIORITYF_DISABLE gave
ACMERR_NOTPOSSIBLE for each driver, so the calls after it ran with all
of them enabled, and say nothing more. A dwFormatTag other than the tag
at pwfx gives MMSYSERR_INVALPARAM, as without these flags. Without
WFORMATTAG, dwFormatTag 0 or another tag lists the same as the source's
tag.

**The source has to be one the driver takes.** PCM with
nAvgBytesPerSec 0 or 11,026 for 11,025 bytes a second, with a block
align that isn't its channels times its bytes, or of 12 bits lists
nothing from any driver for CONVERT and SUGGEST. MS ADPCM and IMA ADPCM
with nAvgBytesPerSec 0 list as with the right number. For PCM at
3, 500 and 1,000,000 Hz, MS-PCM lists as for 32,000 Hz, its 16 and the
source, named "0,003 Hz", "0,500 Hz" and "1000,000 Hz" ("8 Bit, Mono"
and so on after them); fewer other drivers take 3 Hz. MS
ADPCM with a block align of 300 and the 1,012 samples a block of 512
has is taken by its codec, which lists its two PCM formats.

**The room is that of other flags:** with the IMA ADPCM codec opened,
19 bytes give MMSYSERR_INVALPARAM, 20 and 50 list its formats; with the
PCM converter opened, 15 bytes give MMSYSERR_INVALPARAM, 16 and 50
list.

**cbwfx:** after the call, the ANSI structure keeps the cbwfx of the
last format the callback got, a suggestion's 16 included, so the same
structure used again fails with MMSYSERR_INVALPARAM, as 16 is less than
the 50 that no driver wants ("reuse" lines). The Unicode structure gets
the program's cbwfx back ("W" lines).

When the call returns, pwfx holds for CONVERT the last standard format
that Windows tried, which isn't a suggestion listed after it, or the
source if it tried none, as with WBITSPERSAMPLE for an ADPCM source.
For SUGGEST it holds the last suggestion, or a mix of the source and
another driver's suggestion: with the IMA ADPCM codec opened and an MS
ADPCM source, nothing is listed and pwfx comes back with IMA ADPCM's
tag and the source's other fields.

The flags for wave devices list formats (INPUT 27, OUTPUT 119,
HARDWARE with OUTPUT 76, through this machine's Sound Blaster 16); the
built-in MSACM32 gives ACMERR_NOTPOSSIBLE for them (#3999).

`acmFormatEnumW` lists what `acmFormatEnumA` does, with the same
structure in the callback. In the first part of the log its SUGGEST
call gave MMSYSERR_INVALPARAM because the program reused the structure
that CONVERT left with a nonzero fdwSupport, which acmFormatEnum refuses
(as `probe-acm-check-order` shows for flags 0); the calls in the second
part each have a structure of their own.

## What rust-dos does

With a driver opened, and with none, the callbacks on rust-dos get the
same formats as Windows 98 SE's built-in three, with the same
structure, for every source and flag tried, with these departures:

- The built-in ADPCM codecs decode but don't encode (#578), so for a
  PCM source they list nothing, where Windows' list their ADPCM formats
  and suggest ADPCM. A program that asks for MS ADPCM from PCM this way
  finds none, and `acmStreamOpen` with no driver can give it only from
  an installed codec.
- The built-in drivers come in the order PCM converter, IMA ADPCM, MS
  ADPCM, where Windows 98 SE lists the converter last (#3992), so with
  no driver the converter's formats come first. With WFORMATTAG,
  CONVERT and SUGGEST list what Windows 98 SE lists.
- MS ADPCM with a block align that doesn't fit its samples a block
  isn't taken (#4027).
- A driver the program installed isn't asked (#2773).

What also differs is what pwfx holds after some calls (#4022). The
built-in MSACM32 writes into it each format of its list, those that
NCHANNELS, NSAMPLESPERSEC or WBITSPERSAMPLE then drop included, and
leaves there the last it wrote, or the source if its list is empty.
Windows also writes into it formats that rust-dos doesn't (a codec's
whole PCM list, the PCM converter's tag over an ADPCM source); after a
suggestion that CONVERT adds it holds the last standard format, where
rust-dos leaves the suggestion; and with WBITSPERSAMPLE it leaves an
ADPCM source as it was, where rust-dos leaves the last PCM format it
tried. The callback gets PCM formats with what pwfx held past their 16
bytes, which on Windows can come from formats it wrote there first
(cbSize 2 or 32), but for a suggestion that CONVERT adds: a codec's has
cbSize 0 on Windows and MS-PCM's cbSize 29, neither of which pwfx held
before or holds after the call, where rust-dos leaves what pwfx held.
The log doesn't show whether Windows gives the callback a buffer of its
own for these. And after `acmFormatEnumW` from an ADPCM source, the structure's
dwFormatIndex, dwFormatTag and fdwSupport differ: CONVERT ends with
index 15 on Windows, which tries all of the codec's 16 PCM formats, and
10 on rust-dos; SUGGEST with tag 2 and support 0 on Windows, the
callback's 1 and 1 on rust-dos, so a program that uses the structure
again without clearing fdwSupport gets MMSYSERR_INVALPARAM on rust-dos
alone.

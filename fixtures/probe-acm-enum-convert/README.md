# What acmFormatEnum lists with CONVERT and SUGGEST on Windows 98 SE

`acmFormatEnum` with ACM_FORMATENUMF_CONVERT lists the formats a source
format converts to, and with ACM_FORMATENUMF_SUGGEST the formats the
drivers suggest for it. The built-in MSACM32 gave ACMERR_NOTPOSSIBLE
for both (#3999), where Windows 98 SE lists formats
([probe-acm-check-order](../probe-acm-check-order/README.md) counted
them). This probe logs which.

`acmconv.c` calls `acmFormatEnumA` with no driver, and then with each of
the three drivers that rust-dos builds in opened (MS-PCM, Microsoft IMA
ADPCM, MS-ADPCM), from seven source formats: PCM of 8 bits mono at
11,025 Hz, 16 bits mono at 22,050 Hz, 16 bits stereo at 44,100 Hz, 8
bits stereo at 8,000 Hz and 16 bits mono at 32,000 Hz, MS ADPCM mono at
22,050 Hz and IMA ADPCM mono at 11,025 Hz, as their codecs list them.
For each it gives CONVERT and SUGGEST alone, CONVERT with NCHANNELS,
NSAMPLESPERSEC, WBITSPERSAMPLE or WFORMATTAG, SUGGEST with NCHANNELS or
WFORMATTAG, and CONVERT with SUGGEST. pwfx has room for the largest
format (50 bytes with no driver, the driver's largest with one) and
dwFormatTag is the source's tag. The callback logs each format with its
driver, the structure's dwFormatIndex, dwFormatTag, fdwSupport and
cbwfx, and the format's fields; after each call the program logs the
result and what the structure and pwfx then hold.

It also tries WFORMATTAG with a dwFormatTag other than the source's,
dwFormatTag 0 without WFORMATTAG, a byte less room than the opened
driver's largest, 50 bytes with the 20-byte IMA ADPCM codec, the flags
that ask for wave devices (INPUT, OUTPUT, HARDWARE with OUTPUT), and
`acmFormatEnumW` with CONVERT and SUGGEST.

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
channels in 8 and 16 bits; a codec lists nothing for the other codec's
ADPCM. For PCM at 32,000 Hz, which no standard format has, MS-PCM's 16
are followed by PCM at 32,000 Hz, and each ADPCM codec lists only an
ADPCM format at 32,000 Hz. Such a suggestion has dwFormatIndex 0 and
cbwfx its own size (16 for PCM, 20 for IMA ADPCM, 50 for MS ADPCM),
where the formats before it have the program's cbwfx.

**SUGGEST lists each driver's suggestions, with dwFormatIndex 0:** one
from each driver that takes the source, but four from L&H Codecs and
two from Microsoft CCITT G.711, one for each of their tags but PCM.
MS-PCM suggests the PCM source itself, and the ADPCM codecs their ADPCM
for PCM, and PCM of 16 bits for their own ADPCM. With CONVERT as well,
the list is SUGGEST's.

**NCHANNELS, NSAMPLESPERSEC and WBITSPERSAMPLE pick from those formats
the ones with the source's channels, rate or bits.** With
WBITSPERSAMPLE an 8-bit PCM source keeps MS-PCM's 8-bit formats and
loses the codecs' 4-bit ones, and an ADPCM source keeps none.
SUGGEST with NCHANNELS gives SUGGEST's list here, as every suggestion has
the source's channels.

**With WFORMATTAG, CONVERT and SUGGEST ask one driver for formats of
the source's tag:** with the PCM converter opened, CONVERT lists its 16
PCM formats and SUGGEST the source, for a PCM source. With no driver,
or with an ADPCM codec opened, they list nothing and return
MMSYSERR_NOERROR, for each source tried. That fits the driver that
WFORMATTAG alone lists PCM from with no driver, the first with the
most PCM formats, which is the IMA ADPCM codec here (#3992): it doesn't
convert PCM to PCM, and no codec converts ADPCM to ADPCM. A dwFormatTag
other than the tag at pwfx gives MMSYSERR_INVALPARAM, as without these
flags. dwFormatTag 0 without WFORMATTAG lists the same as the source's
tag.

**The room is that of other flags:** with the IMA ADPCM codec opened,
19 bytes give MMSYSERR_INVALPARAM, 20 and 50 list its formats; with the
PCM converter opened, 15 bytes give MMSYSERR_INVALPARAM, 16 and 50
list.

When the call returns, pwfx holds for CONVERT the last standard format
that Windows tried, which isn't a suggestion listed after it, or the
source if it tried none, as with WBITSPERSAMPLE for an ADPCM source.
For SUGGEST it holds the last suggestion, or a mix of the source and
another driver's suggestion: with the IMA ADPCM codec opened and an MS
ADPCM source, nothing is listed and pwfx comes back with IMA ADPCM's
tag and the source's other fields. The program doesn't log whether
cbwfx stays at a suggestion's size after the call.

The flags for wave devices list formats (INPUT 27, OUTPUT 119,
HARDWARE with OUTPUT 76, through this machine's Sound Blaster 16); the
built-in MSACM32 gives ACMERR_NOTPOSSIBLE for them (#3999).

`acmFormatEnumW` with CONVERT lists the same 19 formats as the A
function. Its SUGGEST call gave MMSYSERR_INVALPARAM because the program
reused the structure that CONVERT left with a nonzero fdwSupport, which
acmFormatEnum refuses (as `probe-acm-check-order` shows for flags 0);
it says nothing about SUGGEST.

## What rust-dos does

The built-in drivers list what they convert, as above, with two
departures. The built-in ADPCM codecs decode but don't encode (#578),
so for a PCM source they list nothing, where Windows' list their ADPCM
formats and suggest ADPCM. A program that asks for MS ADPCM from PCM
this way finds none, and `acmStreamOpen` would refuse it too. And the
built-in PCM converter comes before the codecs (#3992), so WFORMATTAG
with a PCM source and no driver asks it, and lists its PCM formats,
where Windows 98 SE asks the IMA ADPCM codec and lists none.

With a driver opened, the callbacks on rust-dos get the same formats
as on Windows 98 SE, with the same structure, for every source and flag
tried, but PCM sources through a codec, which list nothing (#578). What
differs is what pwfx holds after some calls. The built-in MSACM32
writes into it each format of its list, those that NCHANNELS,
NSAMPLESPERSEC or WBITSPERSAMPLE then drop included, and leaves there
the last it wrote, or the source if its list is empty. Windows also
writes into it formats that rust-dos doesn't (a codec's whole PCM list,
the PCM converter's tag over an ADPCM source); after a suggestion that
CONVERT adds it holds the last standard format, where rust-dos leaves
the suggestion; and with WBITSPERSAMPLE it leaves an ADPCM source as it
was, where rust-dos leaves the last PCM format it tried. Windows also
gives the callback such a suggestion with garbage in cbSize (29), past
the 16 bytes that cbwfx says are there; rust-dos leaves the program's
bytes there (#4022).

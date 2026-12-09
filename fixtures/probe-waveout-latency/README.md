# When Windows 98 SE marks a waveOut block done

This probe was for #3619. Jane's Longbow Gold ends with a page fault
and a black screen when the player exits from the airbase or ends a
mission. The Miles Sound System's WAIL32.DLL (version 3.50) times
waveOut as it opens its driver: it writes a block of 32 bytes, reads
timeGetTime, waits for the time to move on, and then reads the time
again in a loop until the block has WHDR_DONE. A block that is done
before the loop's first pass leaves the end time unset, so Miles's
buffer sizes come from whatever the stack held. The question was
whether Windows 98 SE marks such a block done that soon.

`wavlat.c` opens the wave mapper with Longbow Gold's format (PCM, mono,
22050 Hz, 8 bits) and a callback function, as Miles does, after
`timeBeginPeriod(1)`. Then it:

- opens the device, writes one block of 32 bytes of silence and closes
  the device again, six times, 300 ms apart, as Miles does;
- on one open device, writes a block of 32 bytes six times, 300 ms
  apart, each with a header of its own: it reads timeGetTime after the
  write, waits for it to move on, logs whether the block had WHDR_DONE
  then ("done at first tick"), and then waits for WHDR_DONE, for a
  second at most, taking a block that isn't done back with
  waveOutReset. It logs the milliseconds that took by timeGetTime, the
  microseconds from the write to WHDR_DONE and to WOM_DONE by the
  performance counter, the callbacks, whether the first WOM_DONE was
  for this block, and waveOutGetPosition in bytes;
- does the same once with blocks of 441, 2205 and 8820 bytes (20, 100
  and 400 ms);
- writes four blocks of 32 bytes, then four of 2205 bytes, one after
  another, and logs when each was done;
- writes 32 bytes 100 ms after a block of 8820 bytes, and 50 ms after
  one of 2205 bytes, and logs when each was done.

`build.cmd` builds `WAVLAT.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime and
for a processor without SSE (`/arch:IA32`).

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md): an ax6bc
board with a Pentium II at 350 MHz, 128 MB and a Sound Blaster 16 PnP,
whose driver Windows installed ("SB16 Wave Out [220]"). Its log is
`results-win98se-86box.txt`.

```
rust-dos-lock shared --name guest-probe-wavlat -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-waveout-latency/wavlat.exe='C:\WAVLAT\WAVLAT.EXE' \
    --run 'C:\WAVLAT\WAVLAT.EXE' --log 'C:\WAVLAT\WAVLAT.TXT' --done done \
    --rust-dos path/to/rust-dos.exe
```

The same program ran on the built-in Windows 98 SE of rust-dos
(`win32=true`, `win32_version=98se`) at main's b2bd8c6ae:
`results-rust-dos.txt`. The microseconds change a little from run to
run.

## Results

- **On 86Box the first block never ended.** On a freshly opened device
  the 32-byte block wasn't done after a second, and came back only
  through waveOutReset (one WOM_DONE, for that block). After that every
  waveOutOpen failed with MMSYSERR_ALLOCATED (4), so the other rounds
  didn't run. 86Box's Sound Blaster, or this machine's setup of it,
  doesn't play here, and the probe can't say when Windows 98 SE marks
  such a block done. An earlier version of the probe that wrote one
  header again before the driver had given it back seemed to show
  blocks done at once; that was an earlier round's block coming back.
- **The built-in Windows marks a block done when it has played.** On
  rust-dos each 32-byte block was done 1.46 ms after its write, after
  timeGetTime had moved on, on a fresh device and on one left open.
  Longer blocks were done after their own length at 22050 Hz, and
  blocks written one after another one length apart.

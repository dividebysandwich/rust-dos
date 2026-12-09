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

- writes a block of 32 bytes of silence to the idle device six times,
  300 ms apart, as Miles does: it reads timeGetTime after the write,
  waits for it to move on, logs whether the block had WHDR_DONE then
  ("done at first tick"), and then waits for WHDR_DONE, for a second at
  most. It logs the milliseconds that took by timeGetTime, the
  microseconds from the write to WHDR_DONE and to WOM_DONE by the
  performance counter, the callbacks and waveOutGetPosition in bytes;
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
(`win32=true`, `win32_version=98se`) at main's ee37f3167:
`results-rust-dos.txt`. The microseconds change a little from run to
run.

## Results

- **Windows 98 SE marks a short block done at once.** In 4 of the 6
  tries with 32 bytes, and with 441 and 2205 bytes, the block had
  WHDR_DONE before timeGetTime first moved on: about 0.1 ms after
  waveOutWrite, and WOM_DONE came about 0.04 ms after the write. The
  Sound Blaster's driver takes the samples into its own buffer and
  gives the block back. So Miles's loop takes the path that leaves its
  end time unset on Windows 98 SE too.
- **The other tries never ended.** In tries 0 and 2 with 32 bytes and
  with 8820 bytes, the block wasn't done after a second and no
  WOM_DONE came; from the 8820 bytes on, no block was done at all, and
  the position stayed at 1376 bytes. This looks like 86Box's Sound
  Blaster or its driver stopping, and the probe can't tell which. It
  doesn't change the first point.
- **The built-in Windows marks a block done when it has played.** On
  rust-dos each block was done after its own length at 22050 Hz: 1.46
  ms for 32 bytes, after timeGetTime had moved on, and blocks written
  one after another were done one length apart. In Longbow Gold
  Miles's block on the built-in Windows was still done by the time the
  clock moved on (a trace of #3619 found it done at the first pass),
  so the game takes the same path on both.

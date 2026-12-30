# Which WINMM.DLL a program with its own winmm.dll gets

Some releases of old games put a `winmm.dll` of their own beside the
program, to play CD audio from files, as GOG's Messiah does. This probe asks
Windows 98 SE whether a program gets that DLL or the system's.

`ownwinmm.c` is a WINMM.DLL of ours with `timeGetTime` and an export of its
own, `marker`. `dllprb.c` is built twice: PLAIN.EXE doesn't import WINMM and
loads `winmm.dll` by its bare name, with no WINMM in the process, after the
system's was loaded by its path, and after MSACM32.DLL, which imports
WINMM. LINKED.EXE imports `timeGetTime` from WINMM.dll. All are in
`C:\PRB`. PLAIN.EXE also looks for WINMM in the registry's lists of known
DLLs. `build.sh` builds them with MinGW-w64's i686 compiler.

```
rust-dos-lock shared --name guest-probe-winmm -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-winmm-beside-program/WINMM.DLL='C:\PRB\WINMM.DLL' \
    --put fixtures/probe-winmm-beside-program/PLAIN.EXE='C:\PRB\PLAIN.EXE' \
    --put fixtures/probe-winmm-beside-program/LINKED.EXE='C:\PRB\LINKED.EXE' \
    --run 'C:\PRB\PLAIN.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-winmm-beside-program/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-winmm-beside-program/results-rust-dos.txt
```

It ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), and on rust-dos main
a707e54e8.

## Results

- **The system's, in every case tried:** linked at load time, and by its
  bare name with and without a WINMM in the process. `KnownDLLs` lists
  `WINMM = WINMM.DLL`. The probe doesn't load the DLL by its own full
  path.
- **rust-dos gives the system's too.** It has no `KnownDLLs` key in its
  registry, which no program has been seen to read.

So such a wrapper does nothing on Windows 98 SE, and a game that relies on
it needs its music as a disc: a CUE sheet can name the wrapper's Ogg
Vorbis files as audio tracks.

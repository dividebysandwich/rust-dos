# What `IMediaControl` answers when a graph starts (Windows 98 SE)

`dsrun.c` makes a filter graph for a film, a film with sound, a sound and
no file at all, and logs what Run, Pause, Stop, StopWhenReady and GetState
answer in different orders. The program writes the films and the sound
itself.

What `results-win98se-86box.txt` shows:

- Run, Pause and StopWhenReady of a stopped graph answer `S_FALSE` (1).
  So does Run right after Pause (`0PR0`), and Pause right after Run
  (`0RP0`), and the same call twice right away (`RR0`, `PP0`, `WW0`).
- GetState then answers `VFW_S_STATE_INTERMEDIATE` (00040237) with the
  state the graph moves to. With a timeout a pause is over, 1 ms included;
  a run isn't, not even with `INFINITE`, in a program that dispatches no
  messages meanwhile. Half a second of messages later, GetState answers
  `S_OK`.
- A paused graph runs, and a running one pauses, with `S_OK`. So does one
  whose film reached its end, and Stop always.
- A graph without filters answers `E_NOINTERFACE` (80004002) to Run, Pause
  and StopWhenReady, and stays stopped.

GetState right after Run varies between `S_OK` and the intermediate state
where the film was shown before (`0P2R2S0R0`).

Each line's name says the steps: `R` Run, `P` Pause, `S` Stop, `W`
StopWhenReady, `0` GetState without a wait, `1` with 1 ms, `2` with two
seconds and `i` with `INFINITE`, `p` half a second of messages, `c` WaitForCompletion, `E` the events.

## Building and running

With OpenWatcom's `binnt64` and `binnt` on `PATH`:

```sh
wcl386 -bt=nt -l=nt_win -fe=dsrun.exe dsrun.c ole32.lib oleaut32.lib
```

The results are from Windows 98 SE with DirectX 7 in 86Box with a
Voodoo3, as `docs/guest-probes.md` describes:

```sh
rust-dos-lock shared --name guest-probe-dshow-run -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put DSRUN.EXE='C:\DSRUN.EXE' --run 'C:\DSRUN.EXE' \
    --log 'C:\DSRUN.LOG' --done done \
    --out fixtures/probe-dshow-run/results-win98se-86box.txt
```

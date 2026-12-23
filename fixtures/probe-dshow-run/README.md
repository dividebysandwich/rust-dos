# What `IMediaControl` answers when a graph starts (Windows 98 SE)

`dsrun.c` makes a filter graph for a film, a film with sound, a sound and
no file at all, and logs what Run, Pause, Stop, StopWhenReady and GetState
answer in different orders. The program writes the films and the sound
itself.

What `results-win98se-86box.txt` shows:

- Run, Pause and StopWhenReady of a stopped graph answer `S_FALSE` (1).
  So does Run right after Pause (`0PR0`), and Pause right after Run
  (`0RP0`), and the same call twice right away (`RR0`, `PP0`, `WW0`).
- The renderers are ready between 1 and 10 ms later (`RmR0`, `RnR0`). Then
  another Run, Pause or StopWhenReady answers `S_OK`, and so does GetState
  of a pause.
- Until then GetState answers `VFW_S_STATE_INTERMEDIATE` (00040237) with
  the state the graph moves to. With a timeout, 1 ms included, it answers
  `S_OK` for a pause.
- After Run and StopWhenReady, GetState answers the intermediate state for
  longer: still after 40 ms (`Ru0`), with a timeout and with `INFINITE`
  too, and no longer after half a second, asleep or with messages. The
  first such call in the program took 35 ms, the others 0 to 2.
- A paused graph runs, and a running one pauses, with `S_OK`. So does one
  whose film reached its end, and Stop always.
- Run at the end of the film answers `S_FALSE`, and the graph completes.
- A film without sound that ran or paused before answers `S_FALSE` to Run
  after a Stop, and GetState then `S_OK` at once (`P2S0R0R0`). A sound gets
  ready again. A film with sound did one in some orders and the other in
  others (`0P2R2S0R0`, `0R2cS0R0`).
- A graph without filters answers `E_NOINTERFACE` (80004002) to Run, Pause
  and StopWhenReady, and stays stopped.

rust-dos takes 5 ms until the renderers are ready and 50 until GetState no
longer calls a run intermediate. A film with sound always gets ready again
after a Stop. It doesn't queue the events 9, A, D and E (the palette, the
film's size, the clock and the pause) that `0RE` logs.

Each line's name says the steps: `R` Run, `P` Pause, `S` Stop, `W`
StopWhenReady, `0` GetState without a wait, `1` with 1 ms, `2` with two
seconds and `i` with `INFINITE`, `p` half a second of messages, `s` half a
second of sleep, `m`, `n` and `u` 1, 10 and 40 ms of it, `e` the position
set to the end, `c` WaitForCompletion, `E` the events.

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

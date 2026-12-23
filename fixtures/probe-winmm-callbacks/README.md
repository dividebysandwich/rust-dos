# When WinMM calls a program's function on Windows 98 SE

A program that opens waveOut, midiOut or a MIDI stream with
`CALLBACK_FUNCTION` gets the device's messages in a function of its own.
This probe shows on which thread, and whether the calls that cause a
message return before or after the function had it. Disney's Math Quest
with Aladdin counts its blocks in the function and writes the next one
right after `waveOutReset`. DX-Ball frees its buffers after
`midiStreamClose`.

`done.c` writes `C:\PRB\DONE.TXT` and ends it with `done`. For each call
it logs the result, then the messages in their order, with the block or
buffer and the flags of its header. `|ret` stands where the call
returned, and what follows came in the 300 ms after it. `own` or `other`
says whether the function ran on the calling thread. It does all of it at
normal priority and then with the caller at
`THREAD_PRIORITY_TIME_CRITICAL`.

Build it with MinGW-w64 (`i686-w64-mingw32-gcc -O1 -mwindows -o done.exe
done.c -lwinmm`) and run it with `tools/guest_probe.py`
(`docs/guest-probes.md`) as `C:\PRB\DONE.EXE`.

`waits.c` writes `C:\PRB\WAITS.TXT` in the same way, for functions that
take 60 ms, sleep, wait for an event that the caller sets after the call,
write a block, or call `waveOutReset` and `waveOutClose` themselves. It
ends itself when nothing goes on for 12 seconds. Build it like `done.c`
and give it 700 s.

`results-win98se-86box.txt` and `results-waits-win98se-86box.txt` are
their logs on an English Windows 98 SE in 86Box 6.0 with a Sound Blaster
16:

- The function runs on another thread than the caller's.
- At normal priority every call returns after the function had all of its
  messages: `WOM_OPEN`, `WOM_DONE` for each block `waveOutReset` gives
  back, `WOM_CLOSE`, `MOM_OPEN`, `MOM_DONE` for each buffer that
  `midiOutReset`, `midiStreamStop` and `midiStreamClose` give back or
  that `midiOutLongMsg` played, and `MOM_CLOSE`. This holds with a
  function that takes 30 ms for each message.
- With a time-critical caller `midiStreamOpen`, `midiStreamStop` and
  `midiOutLongMsg` returned first, and the others last.
- `waveOutReset`, `waveOutClose`, `midiOutReset`, `midiOutClose` and
  `midiStreamClose` wait until the function has returned from every call.
  They do so when the function takes long or sleeps, and when it waits for
  the caller: its wait then ended by its timeout. A function that never
  returns holds them for ever.
- `waveOutOpen`, `midiOutLongMsg` and the other calls only start the
  function. They return before it ends, or before it begins.
- A function that calls `waveOutReset` or `waveOutClose` gets the messages
  of that call, and those that were left, before the inner call returns.
- `waveOutWrite` works in the function. The reset returns, and
  `waveOutClose` then gives `WAVERR_STILLPLAYING`.
- A function of `timeSetEvent` runs on another thread than the device's:
  `waveOutReset` returned while it slept.
- In this 86Box no block ends by itself: the position stopped at 5494
  bytes. So the logs don't show a reset while the function has a block's
  own `WOM_DONE`.

rust-dos does the same, except:

- It has one thread for all of a process's functions. While a timer's
  function waits, a reset or a close returns at once and the messages come
  after that function ends.
- A reset also waits for a call that the function is in already.
- `midiStreamOpen`, `midiStreamStop` and `midiOutLongMsg` start the
  function before they return, unless the caller is time-critical.

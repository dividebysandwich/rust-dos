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
and give it 700 s. With `-DMIDI` it runs its other half: the first four
kinds of function with MIDI devices and streams, and calls for one device
while the function is in a message of another one, or sends a message to
the thread that waits.

`results-win98se-86box.txt`, `results-waits-win98se-86box.txt` and
`results-midi-win98se-86box.txt` are their logs on an English Windows 98
SE in 86Box 6.0 with a Sound Blaster 16:

- The function runs on another thread than the caller's.
- `waveOutReset`, `waveOutClose`, `midiOutReset`, `midiOutClose` and
  `midiStreamClose` wait until the function has returned from every call,
  at both priorities. They do so when the function takes long or sleeps,
  and when it waits for the caller: its wait then ended by its timeout. A
  function that never returns held `waveOutReset` until the probe ended,
  some 6 s later.
- They also wait for a message that the function is in already.
  `waveOutReset` waited so for a `MOM_DONE` too, without a block of its
  own (at normal priority).
- A thread that waits so takes no messages: `SendMessageTimeout` to it
  from the function ended by its timeout.
- The others only start the function. With a quick function and a caller
  at normal priority, they return after it all the same: `waveOutOpen`,
  `midiOutOpen`, `midiOutLongMsg`, `midiStreamOpen` and `midiStreamStop`.
  With a function that takes long or waits, they return before it ends,
  or before it begins. `waveOutOpen` and `midiOutOpen` do so with one that
  waits, but returned after one that sleeps 60 ms, and `midiOutOpen` after
  one that spins 60 ms.
- To a time-critical caller, `waveOutOpen` and `midiOutOpen` return only
  after the function has, even when it waits for the caller. The other
  three return before it begins.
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
- At normal priority, a call that only starts the function returns once
  the function waits or its thread's turn ends, `waveOutOpen` and
  `midiOutOpen` too. On Windows 98 SE `midiStreamOpen` and
  `midiStreamStop` returned before a function that spins began.
- A device opened in a timer's function gets its `WOM_OPEN` or `MOM_OPEN`
  after that function. The probe has no such case.
- When the function ends its own thread, a reset or a close returns. The
  probe doesn't have that either.

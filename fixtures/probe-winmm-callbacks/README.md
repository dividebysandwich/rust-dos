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

`results-win98se-86box.txt` is its log on an English Windows 98 SE in
86Box 6.0 with a Sound Blaster 16:

- The function runs on another thread than the caller's.
- At normal priority every call returns after the function had all of its
  messages: `WOM_OPEN`, `WOM_DONE` for each block `waveOutReset` gives
  back, `WOM_CLOSE`, `MOM_OPEN`, `MOM_DONE` for each buffer that
  `midiOutReset`, `midiStreamStop` and `midiStreamClose` give back or
  that `midiOutLongMsg` played, and `MOM_CLOSE`. This holds with a
  function that takes 30 ms for each message.
- With a time-critical caller `midiStreamOpen`, `midiStreamStop` and
  `midiOutLongMsg` returned first, and the others last.

rust-dos makes the calls before each of them returns at any priority of
the caller. A function that waits, as in `Sleep`, lets the caller go on;
the probe doesn't show what Windows does then.

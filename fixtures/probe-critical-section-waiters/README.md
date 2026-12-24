# The threads that wait for a critical section, on Windows 98 SE

Which of the threads that wait for a critical section gets in when its
owner leaves it, whether that thread runs before LeaveCriticalSection
returns, and whether threads that enter it again and again can keep
another one out. On the built-in Windows they could: two of NHL 2000's
threads kept out the one that reads its title film, and the game stayed
black after its licence screens (#5183).

`critsec.c` logs these things:

- `order`: three threads come to a section that the main thread is in,
  100 ms apart, and each stays in it for 60 ms. The log says how often
  they got in in the order they had come, for three orders with equal
  priorities and two with different ones.
- `at once`: one thread of a given priority waits, and the main thread
  leaves the section and looks whether the other has been in already.
- `suspended first waiter`, `only waiter suspended` and `first waiter
  suspended and resumed`: the section is left while a waiting thread is
  suspended, or after it was.
- `nested`: the main thread is in the section twice, and leaves it once and
  then again while a thread waits.
- `with Sleep(1)` and `without a pause`: three threads enter and leave the
  section in loops for two seconds while the main thread spins. The third
  one doesn't sleep in the first pair. The entries of each are counted:
  `few` is 20 or fewer.

It writes `C:\PRB\PRB.TXT`. `build.sh` builds `CRITSEC.EXE` with MinGW's
compiler, without a C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. Its log is `results-win98se-86box.txt`.

## Results

- The threads get in in the order they came, whatever their priorities
  and the order they were made in: 50 of 50 times.
- A thread of a higher priority than the one that leaves is in before
  LeaveCriticalSection returns, 20 of 20 times each for priorities 1, 2
  and 15 above a main thread of 0. One of the same or a lower priority
  never is.
- A suspended thread doesn't get the section: the next one that waits, or
  a thread that comes to it later, gets in. The suspended one gets in once
  it is resumed and the section is free. One that was suspended and resumed
  before the section was left keeps its place.
- Leaving a section that the thread is in twice lets nobody in. The second
  leave does.
- No thread is kept out in any of the four crowds.

The built-in Windows' log, `results-rust-dos.txt`, is the same but for the
numbers of entries. Those depend on the machine's speed, and on what a
thread does that enters again right after it left: here the waiting thread
always gets the section, while on Windows 98 SE the one that left can take
it back (#5012). The third thread of the last crowd got in 3,406 times
here and 3,126,015 times there.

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
- `two waiters of priorities`: two threads wait that enter and leave
  without a pause. The main thread leaves, and looks how many have been in.
- `leaves and enters again`: a thread that leaves the section while one of
  priority 0 waits enters it again at once.
- `suspended waiter ... resumed, then the main thread enters`: the section
  is left while its only waiting thread is suspended. The main thread
  resumes that one and enters right after.
- `waiter suspended right after the leave`: before it has run.
- `three waiters`: one or two are suspended at the leave and resumed while
  the next one holds the section. Three rounds.
- `threads that come back`: three threads enter again and again. Each
  entry looks for another thread that has come before and still waits.
- `another process`: a program suspends and resumes the main thread of
  another one, which waits for that one's own section.

`turns.c` logs how long a thread keeps a section that it leaves and enters
again (`loop`), who gets in first when it does so once (`again`), and how
long the next owner takes to be in when the leaving thread stops while the
main thread spins (`next owner`).

`longest.c` runs three or four threads for 10 s with different priorities,
holds, work outside the section and pauses. The log has how often each went
round, and its longest time for one round: whether any is kept out.

Each program writes `C:\PRB\PRB.TXT`. `build.sh` builds the three with
MinGW's compiler, without a C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. The logs are `results-win98se-86box.txt`,
`turns-win98se-86box.txt` and `longest-win98se-86box.txt`.

## Results

- Threads that wait get in in the order they came, whatever their
  priorities and the order they were made in: 50 of 50 times.
- A thread of a higher priority than the one that leaves is in before
  LeaveCriticalSection returns, 20 of 20 times each for priorities 1, 2
  and 15 above a main thread of 0. One of the same or a lower priority
  isn't.
- With two such threads waiting, both had been in before
  LeaveCriticalSection returned, 20 of 20 times for each pair of
  priorities. Here the first one ends right after it leaves.
- A higher priority of a thread further back doesn't count: behind a first
  one of priority 0 or -1, threads of 1, 2 and 15 didn't make it run
  before LeaveCriticalSection returned, but for 1 of 100 times.
- A suspended thread doesn't get the section: the next one that waits, or
  a thread that comes to it later, gets in. Once it is resumed, the
  suspended one comes to the section again: it gets in if that is free, and
  is behind the threads that wait otherwise. The main thread, entering
  right after ResumeThread, was in before it 20 of 20 times, and with a
  resumed thread of a higher priority, which runs at once, never. The same
  goes for one that another process resumes.
- Only the leave counts for that. A thread that was suspended and resumed
  before the leave, or that is suspended behind the one that gets in, keeps
  its place.
- A thread of the leaving one's priority that got the section at the
  leave has it before it runs: suspended right after the leave, it kept
  another thread out for 100 ms, 20 of 20 times.
- Leaving a section that the thread is in twice lets nobody in. The second
  leave does.
- No thread is kept out in any of the crowds. Nor is the main thread, of
  priority 0, by threads of a higher priority that hand the section round:
  it ended each crowd, which it has to run for, after 2.0 to 3.8 s instead
  of 2.
- A thread that leaves the section and enters it again can get it back
  before those that wait. One of priority 2 that had been asleep did, 50 of
  50 times, and one of priority -1, 0 or 1 didn't. In the crowds of threads
  that come back, a waiting thread was passed over in 6,569 of 6,741
  entries at equal priorities.
- Threads that leave the section and enter it again keep it for whole turns
  of 20 ms, with tens of thousands of entries, while an equal one waits.
- When a thread left the section once and entered it again, while one of
  priority 0 had waited for 10 or 50 ms: one of priority -1 or 0 got in
  after it (159 of 160 times), one of priority 2 before it (80 of 80). One
  of priority 1 got in before it too, unless it had run for 50 ms.
- The next owner is in 17 us after the leaving thread stops, for nearly
  every round and pair of priorities, while the main thread spins.
- In the ten cases of `longest.c` every thread got in. The longest wait for
  the section was 140 ms, and the longest round 676 ms, for the thread of
  priority 0 under three higher ones that don't pause.

## The built-in Windows

`results-rust-dos.txt`, `turns-rust-dos.txt` and `longest-rust-dos.txt` are
its logs. The threads that wait get in in the order they came there too, one
of a higher priority than the leaving one is in before LeaveCriticalSection
returns, and no thread is kept out. It differs in this (#5012):

- With two threads of a higher priority waiting, the second is in before
  LeaveCriticalSection returns only if it is higher than the first.
- A suspended thread gets the section like any other, and nobody else is
  in until it is resumed.
- A thread that leaves the section and enters it again never gets it back
  before one that waits. So the numbers of entries are smaller, by far
  where three equal threads come back and the main thread spins.
- When the leaving thread stops, a lower one that a timer event had
  interrupted goes on first, so the next owner can be in up to 20 ms later.

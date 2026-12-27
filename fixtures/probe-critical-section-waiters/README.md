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

`leavers.c` repeats `at once` for leaving and waiting threads of five
priorities each. Then two threads pass two sections back and forth for 5 s,
and it logs how much the main thread, which uses none, ran and the longest
it didn't.

`resumer.c` suspends the first of two waiting threads and leaves the
section. Only the second thread resumes the first, once it is in.

`entries.c` counts how often a thread that comes back without a pause gets
in, beside others that sleep 1 ms each time.

Each program writes `C:\PRB\PRB.TXT`. `build.sh` builds the six with
MinGW's compiler, without a C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. The logs are `*-win98se-86box.txt`, and that of
`critsec.c` is `results-win98se-86box.txt`. `entries.c` ran only on the
built-in Windows, with `cycles=100000`, where its counts repeat exactly.
`*-before.txt` are logs of the built-in Windows before #5195 (main
8425db521).

## Results

- Threads that wait get in in the order they came, whatever their
  priorities and the order they were made in: 50 of 50 times. Each of them
  enters once there. Where threads come back, later ones can get in first
  (below).
- A thread of a higher priority than the one that leaves is in before
  LeaveCriticalSection returns: 20 of 20 times for each pair of the
  priorities -1, 0, 1, 2 and 15 (`leavers.c`). One of a lower priority
  isn't, 0 of 20 times.
- One of the same priority wasn't in `critsec.c` (0 of 20 times at 0), and
  was in `leavers.c`: 20 of 20 times at 0, 1 and 2, 14 at -1, 0 at 15. The
  main thread calls SetThreadPriority right before the leave in the second
  one only, holds the section longer and makes the waiting thread
  suspended. Which of these makes the difference isn't known. So the
  leaving threads of other priorities than 0 are shown only with that call.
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
- That goes too where only the thread behind the suspended one resumes it:
  it gets in and resumes the first, whichever of them was made first, 12 of
  12 times (`resumer.c`). Nothing hangs.
- Only the leave counts for that. A thread that was suspended and resumed
  before the leave, or that is suspended behind the one that gets in, keeps
  its place.
- A waiting thread of priority 0 had the section before it ran, when the
  leaving one had the same priority and had just slept for 60 ms:
  suspended right after the leave, it kept another thread out for 100 ms,
  20 of 20 times.
- Leaving a section that the thread is in twice lets nobody in. The second
  leave does.
- No thread is kept out in any of the crowds. Nor is the main thread, of
  priority 0, by threads of a higher priority that hand the section round:
  it ended each crowd, which it has to run for, after 2.0 to 3.8 s instead
  of 2.
- A thread that leaves the section and enters it again can get it back
  before one that waits. With one of priority 0 waiting, a leaving thread
  of priority 2 did each time, one of 1 did unless it had run for 30 or
  50 ms before the leave, and one of -1 or 0 didn't (1 of 310).
- In the crowds of threads that come back, a waiting thread was passed over
  in 6,569 of 6,741 entries at equal priorities.
- Threads that leave the section and enter it again keep it for whole turns
  of 20 ms: tens of thousands of entries with two threads, and often about
  3,400 with three.
- The next owner was in 17 us after the leaving thread stopped, while the
  main thread span, but for some rounds of two cases in which the waiting
  thread and the main one have the same priority. The longest there took
  20 ms.
- Two threads that pass two sections back and forth, one never without a
  section and one of priority 1, leave a third that is always ready, of
  priority 0, about a fifth of the time. The longest it was off the
  processor was 121 to 133 ms (`leavers.c`).
- In the ten cases of `longest.c` every thread got in. The longest wait for
  the section was 140 ms, and the longest round 676 ms, for the thread of
  priority 0 under three higher ones that don't pause.

## The built-in Windows

`*-rust-dos.txt` are its logs. The threads that wait get in in the order
they came there too, one of a higher priority than the leaving one is in
before LeaveCriticalSection returns, a suspended one is passed over, and no
thread is kept out. It differs in this (#5012):

- With two threads of a higher priority waiting, the second is in before
  LeaveCriticalSection returns only if it is higher than the first.
- A waiting thread of the leaving one's priority never runs before the call
  returns.
- A suspended thread that was passed over and is resumed while the section
  is free has it at once. On Windows 98 SE a thread of the same priority
  that enters right after ResumeThread is in before it.
- A thread that leaves the section and enters it again never gets it back
  before one that waits in line. Three equal threads that come back while
  the main thread spins show it (`with Sleep(1)`, priorities 0 0 0): the
  one that doesn't pause got in 3,931,073 times on Windows 98 SE and 3,406
  times here. At the fixed speed of `entries.c` it is 3,038 to 11,857 times
  here, and was 114,697 to 126,457 times before.
- In the fourth case of `longest.c` the threads of priority 1, 2 and 15
  needed up to 60, 60 and 21 ms for a round, against 5 ms on Windows 98 SE.
  They went round 4,105, 7,198 and 8,120 times in 10 s, and 4,215, 7,809
  and 7,808 times before.
- Two threads that pass two sections back and forth leave the main thread
  more time than there: 1.6 to 2.4 s of 5 s against 0.9 to 1.0 s, with 39 to
  40 ms off the processor at the most against 121 to 133 ms. Here the thread
  let in goes on in the leaving one's turn. Whose turn it is there isn't
  known.
- When the leaving thread stops, a thread that a timer event had
  interrupted goes on first, one of the same or a lower priority. The next
  owner was in 2 to 20 ms later in each round in which a Sleep had woken
  the leaving thread.

The last one is the scheduler's doing and shows in other numbers too
(#2785): a lower thread that never waits gets more of the processor than on
Windows 98 SE, and the higher ones less. In the sixth case of `longest.c`
the thread of priority 0 went round 89,851 times against 9,978 there, and
the two of priority 1 about 500 times each against 4,500.

Don't compare other counts of the two systems. The emulated machines differ
in speed, and Sleep(1) took about 5 ms on Windows 98 SE and 1 ms here in the
fourth case of `longest.c`.

Not probed: whether a thread of a lower priority gets the section when two
higher ones poll with Sleep(0), a resumed thread of a lower priority than
the caller's, and a hand-over in the last part of the leaving thread's turn.

# Measuring a game's speed range

A speed range, `cycles=auto MIN-IDEAL`, tells Rust-DOS two speeds of a
game: the least at which it is worth playing, and the one at which it
runs as it should ("Processor and speed" in
[CONFIGURATION.md](../CONFIGURATION.md#processor-and-speed)). The almanac
gives it to every player of the game, so a wrong number reaches all of
them:

- **MIN too low:** a slow computer runs the game badly, or at the wrong
  pace, and Rust-DOS doesn't warn the player.
- **MIN too high:** the speed never goes below MIN, so a computer that
  can't hold it runs the game in slow motion, with a warning, though the
  game would play well at a lower speed.
- **IDEAL too low:** a fast computer holds the game back.
- **IDEAL too high:** the computer works harder and gets hotter for
  nothing, since the speed goes up to IDEAL wherever the host can hold
  it.

## Before measuring

- Measure the game as its players get it: the version, the start command
  or launcher, the card, the `cpu` and the resolution that go into the
  almanac entry. A game that starts in software drawing needs a range for
  that, whatever its 3D mode can do. Measure again when one of them
  changes.
- Find the heaviest places that a player reaches in normal play, such as
  a fight, a crowded level or a race's start, and save a state at each.
  Menus, films and quiet rooms don't count as heavy. Stay in the place
  while you measure it: a run that moves on shows an easier one.
- Measure at fixed speeds (`--cycles N`), and count pictures per second of
  emulated time: with `--deterministic --unpaced`, from `frames_drawn`
  and `emulated_ns` in the `activity` object of `/api/status`. A busy
  host then makes the run longer and leaves the count as it is.
- For a game that reads the processor's time stamp counter (RDTSC, on a
  Pentium or later), pin a range to one speed, `cycles=auto N-N`, in place
  of the fixed speed. At a fixed speed the counter counts the
  instructions, and in a range it runs at the clock rate of the `cpu`
  model, as it does for players. A game that measured the counter before
  the state was saved otherwise runs too slow or too fast, and shows more
  or fewer pictures than players get. The Art of Magic ran five times too
  slow this way at 90000. Search the program and its DLLs for the
  instruction (0F 31), or pin every game with such a `cpu`.
- `--deterministic` ignores a range and keeps a fixed speed, so play a
  pinned range in real time, without `--deterministic --unpaced`. Count
  its pictures against `emulated_ns` as above.
- Sound, films and input need runs in real time. There, `fps` in the
  `frame` object of `/api/stats` counts per second of the host's time, so
  it is good only while `emulated_speed` beside it stays near 1. Write
  `emulated_speed` down with each figure.
- Look at a screenshot from the measured stretch. A run that stopped at a
  title picture or a question gives numbers too.

Find IDEAL first: the check of MIN needs it.

## IDEAL

IDEAL is the speed above which a player notices no gain in the heaviest
place, plus a quarter to a half for places that weren't measured. Raise
the speed in steps until the picture rate stops rising, reaches the
game's own limit or reaches 60 a second. A higher IDEAL needs a written
reason, such as long loads, a film that stutters or a higher resolution
that players choose.

The game's pace has to be right at IDEAL too. Compare IDEAL with about
twice that speed as "The pace" below says. If the game gets further at
the higher speed, find out which of the two is right from something that
shows real time: a clock in the game, a length that the manual gives, or
the game on a real PC or in 86Box. If IDEAL is the slow one, raise it. If
the higher speed is too fast, IDEAL stays below the speed where that
starts, whatever the margin above says.

For a real-mode DOS program, neither number goes over 200000: a range
gives it no more, though a fixed `--cycles` does.

## MIN

MIN is the lowest speed at which all of these hold:

1. **Pictures:** about 15 a second in the worst 2 seconds of the heaviest
   place. A game whose own rate is below about 17 needs 90 % of that
   rate. A game that draws only when something changes has no rate to
   measure: compare how long it takes to answer an input, to scroll or to
   finish a computer player's turn.
2. **Pace:** the game runs as fast as at IDEAL (below).
3. **The rest:** input answers, and sound, music and films play without
   gaps.

Then try about a fifth lower. If everything still holds there, MIN was
too high. It is also too high if the game still draws as many pictures
there as its own limit allows, unless its pace, input or sound needs that
speed. Write down the reason when MIN is higher than the pictures alone
ask for.

## The pace

Some games tie their clock to the pictures they draw. Below some speed,
everything in them happens in slow motion, while the picture rate, the
sound and `emulated_speed` all look fine. So this has a check of its own:

1. Load the same saved scene at both speeds. A live run keeps its
   `--cycles` when it loads a state. With `--deterministic`, the load
   brings the speed that the state was saved at, so set the speed again
   while the machine is paused (`/api/speed`). Check `cycles_per_ms` in
   `/api/status` in both runs, or you may compare a speed with itself.
2. Send the same input at the same emulated times.
3. Compare how long something takes that happens once and goes a known
   way, such as a unit's walk between two places or a scripted scene, or
   how far a clock in the game has got after 30 to 60 seconds. Idle
   movement, or a message that comes and goes in turns, proves nothing.

If the game is behind at MIN, raise MIN until it keeps up. Star Command:
Revolution moves its ships by a fixed distance in each picture. The same
flight takes about 3.2 seconds at 24000, 2 at 50000 and 1.2 from 120000
on, though the pictures and the sound at 24000 were good enough.

## Before it goes out

- Play the game with the range itself, `cycles=auto MIN-IDEAL`, from its
  start into the heavy places, and at MIN alone. `rust-dos report
  --speed-range` states that both speeds were played.
- A slow device that can't hold MIN is no reason to lower it or to hold
  the range back.
- Keep the numbers with the range: the build, the settings, the places,
  the pictures a second at each speed, what the pace check compared, and
  the reasons for a MIN or an IDEAL that is higher than the rules above
  give.
- When a mistake turns up in one range, look for the same mistake in the
  other ranges measured in the same way.

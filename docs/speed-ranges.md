# Measuring a game's speed range

A speed range, `cycles=auto MIN-IDEAL`, tells Rust-DOS two speeds of a
game: the least at which it is worth playing, and the one at which it
runs as it should ("Processor and speed" in
[CONFIGURATION.md](../CONFIGURATION.md#processor-and-speed)). The almanac
gives it to every player of the game, so a wrong number reaches all of
them:

- **MIN too low:** a slow computer runs the game badly, or at the wrong
  pace, and Rust-DOS doesn't warn the player.
- **MIN too high:** players are warned about a game that plays well on
  their computer.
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
  Menus, films and quiet rooms don't count as heavy.
- Measure at fixed speeds (`--cycles N`), on a host that holds them:
  `emulated_speed` stays at 1. Count pictures per second of emulated
  time. Such a count doesn't depend on the host's speed.
- Look at a screenshot from the measured stretch. A run that stopped at a
  title picture or a question gives numbers too.

## MIN

MIN is the lowest speed at which all of these hold:

1. **Pictures:** about 15 a second in the worst 2 seconds of the heaviest
   place. A game whose own rate is below about 17 needs 90 % of that
   rate.
2. **Pace:** the game runs as fast as at IDEAL (below).
3. **The rest:** input answers, and sound, music and films play without
   gaps.

Then try one step lower. If everything still holds there, MIN was too
high. A game that still draws all the pictures of its own limit at MIN
shows the same, unless its pace or one of the other points needs that
speed. Write down the reason when MIN is higher than the pictures alone
ask for.

### Check the pace

Some games tie their clock to the pictures they draw. Below some speed,
everything in them happens in slow motion, while the picture rate, the
sound and `emulated_speed` all look fine. So this has a check of its own:

1. Load the same saved scene at MIN and at IDEAL.
2. Send the same input at the same emulated times, or none.
3. After the same emulated time, 30 to 60 seconds, compare how far the
   game has got: how far a unit has walked, a clock or a counter in the
   game, where a scripted scene stands.

Compare something that happens once and takes a known way, such as a
unit's walk between two places. A message that comes and goes in turns
proves nothing. Standing still or idle movement isn't enough either.

If the game is behind at MIN, raise MIN until it keeps up. Star Command:
Revolution moves its ships by a fixed distance in each picture. The same
flight takes about 3.2 seconds at 24000, 2 at 50000 and 1.2 from 120000
on, though the pictures and the sound at 24000 were good enough.

Check at IDEAL and above it too that the game doesn't run too fast, as
some games without a clock of their own do. IDEAL then has to stay below
that speed.

## IDEAL

IDEAL is the speed above which a player notices no gain in the heaviest
place, plus a quarter to a half for places that weren't measured. Raise
the speed in steps until the picture rate stops rising or reaches the
game's own limit. A higher IDEAL needs a written reason, such as long
loads, a film that stutters or a higher resolution that players choose.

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

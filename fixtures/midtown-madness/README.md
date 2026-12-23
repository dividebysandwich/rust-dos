# Midtown Madness (1999)

## Release and setup

The US CD, not installed: `MIDTOWN.EXE` in the CD's root runs the game from
it, on the built-in Windows 98 SE. `files.json` has the XXH3-128 of the
disc's cue sheet and its 16 tracks.

- `--arg empty=DIR` is a folder with two empty folders, `WINDOWS` and
  `Program Files`. It is C: in the machine, with an overlay.
- `--arg disc=FILE` is the CD's `.cue`, which is D:.

`toadforce.conf` and `voodoo3.conf` have a ToadForce and a Voodoo3, both
drawn in software (checked at every stop), with `pentium_ii` and 64 MB. The
plan runs at 200000 cycles from 1999-06-01 12:00:00.

## Scene: race

    python fixtures/run.py fixtures/midtown-madness/race.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the game from power-on. Enter at 60 s closes the
  notice that the disk is full: the game looks at the current drive, which
  is the CD here. Enter at 80 s lets it look for a 3D card. It then plays
  its two logos. At 120 s the plan clicks Quick Race and at 130 s Go
  Drive, moving the pointer by steps, since the game reads the mouse's
  movement. The race starts at about 143 s, and the left mouse button, the
  game's throttle, is held from 142 s to the last stop at 152 s.
- **What it reaches:** a race with Direct3D at 640x480. The texts in the
  top left corner are surfaces in system memory with no cap that says what
  they are, whose rows the game copies as the width times two bytes
  (`fixtures/probe-ddraw-text-surface`). Before the fix for #5055 "Place"
  and the numbers after "Place" and "Check" were slanted into stripes.
- **Limits:** the input is at fixed times, with no waits.

### Results

The fix for #5055 merged with main at 407b0836c and other open changes (a
local build). The picture is the XXH3-128 of the screenshot's RGB pixels.

| Card | Stop | Instructions | Picture |
|---|---|---|---|
| toadforce | `disk-space` | 1408537139 | `3a072189eab9d047b35a91452e0253df` |
| toadforce | `detect` | 1408647763 | `2949b4d43eb83f6f3385c81ad0a1610a` |
| toadforce | `menu` | 2025309343 | `1fc2f7c974896207276ff2c26b529e87` |
| toadforce | `vehicles` | 2180490865 | `5f1b8b292f62a8a83d3a3d5b04d15d2b` |
| toadforce | `race-start` | 3830474082 | `942029738e2e5fab67c6528cbda2dc2d` |
| toadforce | `driving` | 5914936711 | `bd08e0707c22e5a408d008bc02eaf344` |
| voodoo3 | `disk-space` | 1408521397 | `630ecc52f180148ef7ee85b8c45994ca` |
| voodoo3 | `detect` | 1408632021 | `d2c18918f1a770601b60cf32812d6066` |
| voodoo3 | `menu` | 2025069184 | `1fc2f7c974896207276ff2c26b529e87` |
| voodoo3 | `vehicles` | 2180232827 | `1cd248a2587ff069c2092800d15c00a4` |
| voodoo3 | `race-start` | 3829590002 | `f5aaad1506ccf6cb6034740baa1fb9e8` |
| voodoo3 | `driving` | 5910904196 | `5fedf6fe64ff925f11d19f9226bf84b3` |

At `driving` the corner reads "Place: 1/7" and "Check: 1/10" with both
cards. On main at 407b0836c "Place" and both numbers are striped there and
at `race-start`; the pictures before the race
are identical.

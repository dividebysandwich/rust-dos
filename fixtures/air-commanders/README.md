# Air Commanders: The Modern U.S. Air Force

The 1995 AIRCOMMANDE CD, dated August 29, 1995. Run the disc's
`INSTALL.EXE` from built-in Windows 98 SE and accept the default
`C:\AIRCOM` directory and Program Manager group. The game files are
installed before the separate Video for Windows 1.1e setup opens.
Exit that setup to keep Windows 98 SE's built-in multimedia runtime.

Pass the installed C: directory as `game` and the read-only CD image
as `disc`. The setup replays the installer's normal Program Manager
command, `PLAYER07.EXE \AIRCOM.CFG` from `C:\AIRCOM`. The disc's
opening scene references `AIRFORCE/0WF07001.AVI`.

```sh
python fixtures/run.py fixtures/air-commanders/opening.plan.json --setup voodoo3 --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=ISO
```

The plan starts from power-on with a software-rendered Voodoo3,
Pentium II, 30,000 cycles, and a 640×480 built-in Windows 98 SE
desktop. It sends no input. The first stops sample the opening before
the player exits at the missing Win16 USER ordinal 231 (#4354).

| Build | Commit | Executable XXH3-128 | MCI_PLAY device | Result |
|---|---|---|---:|---:|
| Main | `0385a72c09db99172a4c2f7b7eedd97eb9a6e679` | `55bb8f7b142c0f4925f4b0d7d8064d56` | 0 | 0x101 |
| Candidate | `9a716765250d1f5f295658cb95fae354357507bf` | `08f525349d2eb31186b1d7ee6ff72907` | 1 | 0 |

Both executables are Windows release builds from
`cargo build --locked --release --bin rust-dos`. The Win16 player
reaches MCIWnd and MCI_PLAY on both builds. The sampled frames are
identical. Both runs return to DOS by 75 emulated milliseconds,
before a movie frame is visible. The candidate begins audio playback:

| Requested stop (ms) | Main time (ns) | Candidate time (ns) | Sampled frame XXH3-128 | Main peak | Candidate peak |
|---:|---:|---:|---|---:|---:|
| 50 | 59507883 | 59509450 | `5e68436b9102435bffe04aa160b5a2f6` | 0 | 257 |
| 60 | 60466316 | 60467883 | `7ff4ceef74012c5a69fc7f0191498597` | 0 | 208 |
| 75 | 75000050 | 75000050 | `e6a64bc2472abfd2da1e38c02200ac6c` | 0 | 110 |

## Regression check

The Men in Black hallway replay reaches `MCIWndCreateA` on both
release builds. All 18 pictures, named answers, audio peaks and
emulated stop times match. At 11 stops the candidate has one fewer
guest instruction. Two inputs arrive 867 ns and 2,500 ns earlier,
with identical send times. The recorded trace does not identify the
source of those differences.

The Windows test binary for `9a716765250d1f5f295658cb95fae354357507bf`
also passed `the_graphs_last_release_destroys_its_video_window`, which
exercises DirectShow's shared MCI continuation when it destroys the
graph's video window.

## Win16 MDI transition after the opening

`intro-transition.plan.json` uses the same original installation and
setup and extends the no-input replay until 60 emulated seconds. Run
the command above with the new plan. The player finishes the narrated
cover without input and tries to maximize its next MDI child.

The prerequisite-assisted baseline was a Windows release of
`c8c10aae1594977401dad1d6e712debbd0892cee`, current main
`6c6b7754b1e8219132fa9987e0cdb862dc075765` with the Win16 USER
ordinal 231 implementation from #4359. The baseline uses the MCIWnd
code from #4305 already in main. It reproduced the Compact Multimedia
Player error `Link ID "UNREQUESTED COMMIT (DOWN ASSUMED)" does not
exist.` without a click. The trace shows two `WM_MDIMAXIMIZE` sends to
the MDI client and a `WM_MDICREATE` for the second child. Its second
maximize precedes the call to `USER.MessageBox`. Ordinal 231 returned
zero on startup and `0x08` when the error dialog was active.

| Requested stop (ms) | Emulated time (ns) | Decoded RGBA XXH3-128 | Guest instructions | Audio peak |
|---:|---:|---|---:|---:|
| 8000 | 8000000050 | `15ec489f66ab8a1da8dd4a86ecfe9f39` | 1418021 | 32768 |
| 20000 | 20000000050 | `15ec489f66ab8a1da8dd4a86ecfe9f39` | 1459127 | 32768 |
| 30000 | 30000000050 | `15ec489f66ab8a1da8dd4a86ecfe9f39` | 1494115 | 32768 |
| 45000 | 45000000050 | `429028c2158503d95180e9b0ab8f19fd` | 2089446 | 32768 |
| 60000 | 60000000050 | `429028c2158503d95180e9b0ab8f19fd` | 2141905 | 0 |

The paired Windows release candidate was
`1bb519edc61095ac64e76e9fca466ea7827b00ff`. It uses the same main
and #4359 prerequisite, with the reviewed #4304 MDI changes as the
only runtime delta. Both builds' Win16 traces show two
`WM_MDICREATE` calls, two `WM_MDIMAXIMIZE` calls and six
`WM_MDIGETACTIVE` calls. At the second maximize the baseline
opens the navigation error dialog. The candidate reaches the
graphical main menu by 45 emulated seconds and stays there through
60 seconds without a `USER.MessageBox` call.

All 18 opening and cover frames through 30 seconds are identical.
Two early stops are 389,600 emulated ns later on the candidate and
the audio peak near 60 ms changes from 208 to 204. All other audio
peaks and stop times match. At each of the 45- and 60-second stops,
263,986 of 307,200 pixels change as the menu replaces the
cover and error dialog. The candidate presents three frames by
these stops compared with two on the baseline.

| Requested stop (ms) | Emulated time (ns) | Candidate decoded RGBA XXH3-128 | Candidate guest instructions | Audio peak |
|---:|---:|---|---:|---:|
| 45000 | 45000000050 | `821cb7f03e6f02323ea4a6a4b849dae9` | 2192439 | 32768 |
| 60000 | 60000000050 | `821cb7f03e6f02323ea4a6a4b849dae9` | 2244922 | 0 |

## Fighters navigation

`fighters.plan.json` extends the same opening on the assisted MDI
candidate. Replace the plan in the command above with this one. It
clicks the visible right-hand aircraft at (550, 190) at 62 emulated
seconds after the menu is present. The guest receives the click at
62,110,000,050 ns. The Fighters submenu is visible at 68 seconds and
the application makes no `USER.MessageBox` call. Relative to the
no-input candidate trace, this replay shows one more
`WM_MDICREATE`, one more `WM_MDIMAXIMIZE`, and three more
`WM_MDIGETACTIVE` calls.

| Requested stop (ms) | Emulated time (ns) | Decoded RGBA XXH3-128 | Guest instructions | Audio peak |
|---:|---:|---|---:|---:|
| 62000 | 62000000050 | `821cb7f03e6f02323ea4a6a4b849dae9` | 2252506 | 0 |
| 63500 | 63500000050 | `2abb1fed3234e42be2e307fe0ce74866` | 2835339 | 15749 |
| 68000 | 68000000050 | `ec27221a191b4dbdd8d7ff23b599e7c6` | 2861708 | 15836 |

The baseline cannot reach the hotspot through this route because
the modal error appears at the preceding transition. The matched
no-input comparison above captures that difference without dismissing
the error or changing game data.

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
| Candidate | `67129e5b532e3e6f645f35d453bc6de59645ab16` | `244986b156d2f8704c3c0937e220a83e` | 1 | 0 |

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

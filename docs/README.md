# Rust-DOS documentation

The documentation comes in three kinds. Guides say how to get one thing
done and leave out the rest. Reference pages describe everything there
is about a subject, to look things up in. Developer pages are about how
Rust-DOS is built and tested.

New to Rust-DOS? Start with the [README](../README.md#start-here): it
says where to download it, how to start a first game, and which tutorial
fits what you want to play.

## Guides

| Page | What it helps with |
|---|---|
| [TUTORIALS.md](../TUTORIALS.md) | Whole configurations for common cases: a DOS game from a folder, a zip, a GOG install, a CD or floppies; better music; 3dfx games; Windows games on the built-in Windows, on the ToadForce and on a Windows 98 image |
| [win9x-howto.md](win9x-howto.md) | Making a Windows 95 or 98 disk image, installing its drivers, and running games in it |
| [3dfx.md](3dfx.md) | Which 3dfx card a game needs, and how to set it up |
| [builtin-windows.md](builtin-windows.md) | Using the built-in Windows: turning it on, installing games, and how it differs from Windows 98 |
| [GAME-PACKAGES.md](../GAME-PACKAGES.md) | Adding manuals to a game, and putting a game, its CD, settings and manuals in one zip |
| [handhelds.md](handhelds.md) | Rust-DOS on a handheld: which file to take, which games suit which device, the settings that matter, and playing with buttons or a touchscreen |
| [compatibility.md](compatibility.md) | What particular games need: settings, files, drivers and known limits |
| [copy-protection.md](copy-protection.md) | Which copy protections run, and which image of a protected disc they need |
| [vr.md](vr.md) | Building a room in Blender for the 3D scene and VR headsets |

## Reference

| Page | What it describes |
|---|---|
| [CONFIGURATION.md](../CONFIGURATION.md) | Every setting of `rust-dos.conf`, the settings window, game profiles, drives and disk images, booting a disk image, the emulated graphics and sound cards, networking, and the command-line options |
| [REFERENCE.md](../REFERENCE.md) | The DOS prompt and its commands, the keyboard shortcuts, save states, the log file, the browser and libretro versions, the debug server and the profiler |
| [libretro/README.md](../libretro/README.md) | The libretro core: its options, content and frontend features |
| [vfx1.md](vfx1.md) | The VFX1 headset: the resolution each eye gets in the games that support it |
| [toadforce.md](toadforce.md) | The ToadForce card: why it exists, what it does and doesn't do, and how it is drawn |
| [toadforce-spec.md](toadforce-spec.md) | The ToadForce card's registers and commands, for driver writers |

## For developers

| Page | What it covers |
|---|---|
| [building.md](building.md) | Building Rust-DOS, its browser version and its libretro core; running the tests |
| [cargo-targets.md](cargo-targets.md) | The reasons for AGENTS.md's rules on building several worktrees on one machine (target directories, the touch and `-j`), how to check cargo's output with `tools/build_origin.py`, and the check before a build starts beside others |
| [llm-debugging.md](llm-debugging.md) | Driving the emulator through its debug server, for scripts and AI agents |
| [debugger-priorities-2026-12.md](debugger-priorities-2026-12.md) | Diagnostic rust-dos versus patched DOSBox-X debugger timings and proposed areas to investigate |
| [outside-code.md](outside-code.md) | How coding agents get approval to run other people's code, and how they run it |
| [profiling.md](profiling.md) | Finding where the emulator's time goes |
| [run-lock.md](run-lock.md) | For agents that share a machine: installing the run lock's program, which runs take the lock exclusive, where the lock is, how holds are inherited, how poll loops keep out of timings, and the reasons for the rules about ports and the dummy audio driver |
| [benchmarks.md](benchmarks.md) | The microbenchmarks of the emulator's hot paths |
| [game-suite.md](game-suite.md) | The game regression suite, and blessing its screenshots |
| [download-guide.md](download-guide.md) | "Which file to download", the text that ends every release's notes. Its paragraphs stay on one line each, since GitHub shows a release's line breaks |
| [test-resources.md](test-resources.md) | What to commit so that a check can be repeated, what never to commit, which screenshots may illustrate the documentation, and how save states are cached |
| [regression-programs.md](regression-programs.md) | Which programs and fixture scenes reach each area of the emulator, for a pull request's regression check |
| [comparing-builds.md](comparing-builds.md) | How to compare two builds' pictures and speed, when a lower count of work is enough, and how to choose a regression check's tier and programs |
| [speed-ranges.md](speed-ranges.md) | How to measure a game's speed range (`cycles=auto MIN-IDEAL`) for the almanac: what the two speeds have to meet, and the check that the game keeps its pace |
| [timing-tool.md](timing-tool.md) | `tools/timing.py`, which times main against a branch on Windows: its folders, a scene's files, its steps and the checks of each run |
| [86box-games.md](86box-games.md) | Running a DOS or Windows game in 86Box to compare it with rust-dos: the machine presets of `tools/game_86box.py`, the disk images, and DOS start files with EMS, XMS and upper memory |
| [cpu-tests.md](cpu-tests.md) | The CPU conformance suites against real hardware |
| [dynrec.md](dynrec.md) | The dynamic recompiler |
| [builtin-windows-architecture.md](builtin-windows-architecture.md) | How the built-in Windows is built |
| [compatibility-shims.md](compatibility-shims.md) | The compatibility shims: behaviours of Windows 3.1 and Win32s that a program can get, the sets and game fixes that give them; look here before writing a fix for such a program |
| [pull-requests.md](pull-requests.md) | For coding agents: a pull request's description, the review and what becomes of its findings, the checks before it is marked ready, and what workers and coordinators decide |
| [writing-tests.md](writing-tests.md) | What makes a test catch a regression, where a test goes, how to run the ones that cover a change, and which CI jobs run which tests |
| [merging-main.md](merging-main.md) | Merging main into a branch: the clashes to look for, when to build locally, and the steps for a save-state version both sides raised |
| [AGENTS.md](../AGENTS.md) | How code and documentation are laid out, and how a pull request goes from draft to ready |

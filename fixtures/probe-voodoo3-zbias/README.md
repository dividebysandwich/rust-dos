# What 3dfx's Voodoo3 driver does with Direct3D's ZBIAS

Three Direct3D 7 test programs draw triangles with different ZBIAS
values. They run on 3dfx's own driver in a booted Windows 98 SE, on
rust-dos's emulated Voodoo3. A local log records what the driver wrote to
the card's registers for each triangle. The programs draw their own
triangles. How the pictures look isn't part of the measurement.

There are two sets of six runs: each program with the register log, and
without it.

- **The first runs aren't evidence.** Their build can't be traced to its
  checkout ([Versions](#versions)).
- **The repeat is the evidence.** It was made once, on a build that can
  be traced. The first runs' results were its predictions, and all of
  them came true ([The repeat](#the-repeat)). The programs, the patch,
  the settings and the checks are the same ones, so the repeat isn't
  independent of them. It doesn't trace the first runs' build.

Nobody has made the measurement from this folder alone, and it doesn't
have everything that takes. The repeat also used private files. [Running
one](#running-one) says what is missing.

| Program | Draws | Its result |
| --- | ---: | --- |
| `tests/win32/data/v3z.c` | 144 | levels by Z. Its W is NaN in all 72 draws by W |
| `tests/win32/data/v3w.c` | 50 | levels by W with a valid W, and by Z, with a perspective projection |
| `v3p.c` (here) | 66 | ZBIAS 0 and 2 only: 30 pairs of draws by W, 3 of them with a NaN W, and 3 by Z |

The level is the low 16 bits of -2 * ZBIAS, read as a signed number. In
the repeat, that's so in all 260 draws. "-2 * ZBIAS" below means this
level. `tests/win32/data/v3-zbias-levels.txt` lists the levels. The list
is from the first runs, and the repeat has the same levels in the same
numbers of draws. The unit test `the_depth_bias_is_what_3dfxs_driver_wrote`
(`src/win32/ddraw/d3d/hal/voodoo.rs`) checks rust-dos's own Direct3D HAL
with the level of each measured ZBIAS. It has the numbers in its own
code. No test reads the list.

`v3p.c` was also made to find the formula of the W that the driver
sends. That isn't what these files are for, and nothing here is evidence
for a formula (#2420).

## Versions

- Windows 98 SE (4.10.2222), DirectX 7, and 3dfx's Voodoo3 driver
  4.11.01.1151. The image isn't in the repository. The programs record
  the driver's version. They don't read DirectX's version.
- For both sets, rust-dos at 56b960b05c429019fecc38a7632fe644a05c7ce9
  with `reglog.patch` (made with `git diff`). The builds are only for
  this measurement, and show nothing about speed. Both build scripts
  first checked that the checkout was at that commit and that its diff
  was the patch.
  - **The repeat's build:** `cargo build --release --bin rust-dos -v
    -j 2`, with cargo and rustc 1.99.0, after touching every file of the
    checkout. Cargo's output shows that the 22 packages of the workspace
    that it needs were all compiled from that checkout. XXH3-128 of its
    `rust-dos.exe`: `865e739bd8964bb67631b3fb8af94b2e`.
  - **The first runs' build:** `cargo build --release --bin rust-dos
    -j 2`. XXH3-128 of its `rust-dos.exe`:
    `1e7d78127c140e1f0b690c242694ab8e`. The patch changes only files of
    the `rust-dos` package. Cargo's output has a `Compiling` line for
    that package with that checkout's path, but such a line can be for a
    build script alone. It has none for the packages in `crates/`, which
    were reused from the target directory. The build wasn't run with
    `-v`, so its output doesn't show which checkout each part of the
    program came from. So the build can't be traced, and neither can what
    was measured on it.
- The same three programs for both sets, built with Visual C++ 2019's
  tools. Only comments in the three `.c` files have changed since these
  builds (one in `v3w.c` has moved). XXH3-128:
  - `v3z.exe`: `0fbb36f8804fb18209524f6705d24cb3`
  - `v3w.exe`: `41daee65a28bd6e9cd6d34b19f1c8341`
  - `v3p.exe`: `8f8b4595811ac637bd510b7246b5a7bc`
- The Windows image was a copy of a kept one, and the two files were the
  same right after the copy. The copy was first hashed after the first
  two programs' first runs, so nothing shows that it was still the same
  in those. It had that first hash before and after each of the repeat's
  runs. Each run booted a new copy of it with the program added. That
  copy wasn't hashed, but the program was read back from it and was the
  same file.
- No hash of the disc was recorded in the first runs, so nothing shows
  that the repeat used the same disc. The disc's hash was the same before
  and after each of the repeat's runs.
- In the repeat, `RUST_DOS_VOODOO_THREADS` wasn't set. Its script looked
  for it before each run and would have removed it. Nothing records
  whether it was set in the first runs, whose script passed on whatever
  it found. If it isn't set, the emulated card uses worker threads: one
  fewer than the processors that it can use, and at most four. The open
  issue #2428 is about those threads. It shows in a test scene, and
  nobody has checked whether it affects these programs.

## Files

- `reglog.patch`: with `RUST_DOS_LOCAL_VOODOO_LOG` set to a new file's
  path, it writes a line for each triangle (T), and before it one for the
  setup unit's vertices (S) if that unit drew it. The patch also has two
  older experiments for Giants: Citizen Kabuto, in rust-dos's own HAL.
  `RUST_DOS_LOCAL_ZBIAS_A=1` takes ZBIAS once off the level, and
  `RUST_DOS_LOCAL_ZBIAS` changes the depth test or the blending of some
  ZBIAS draws. Leave both unset. The repeat's script unset both, and its
  hash was checked before each run. The first runs' script unsets both in
  its saved version. Its hash was checked before each of the third
  program's runs. It wasn't recorded for the first two programs, and the
  script was changed between their runs. 3dfx's driver doesn't use that
  HAL in any case.
- `RULES.md`, `RULES-W.md` and `PLAN-P.md`: the rules of the three
  measurements. The first two were written before their first runs.
  Since then, only private names, steps and references have been taken
  out or reworded. One of those taken out was a sentence that called
  k = 1 choice (a), and any other k choice (b). A comment in
  `reglog.patch` still says choice (a). `PLAN-P.md` is a summary of its
  plan's parts about the levels, written after the first runs.
- `records.py`: what the checking scripts share. It reads `V3Z.TXT` and
  `reg.log`. It checks that `V3Z.TXT` has each expected case once, in
  order, that no call failed, and that each case's marker is in the log
  once, with vertices. It doesn't check the order of the log's triangles,
  or whether the log has others whose colour isn't a case's marker.
- `analyse.py`: prints the registers of `v3z.c`'s cases, and checks them
  against `RULES.md`. Draws by W, and ZBIAS 17, 32, 255 and 0xFFFFFFFE,
  don't count for its one k. It prints k, but doesn't check that it's 2,
  because `RULES.md` doesn't say what k has to be.
- `analyse_w.py`: the checks of `RULES-W.md` except control 1, for
  `v3w.c`'s results. It runs `analyse.py` from its own folder. Of each
  logged vertex, the two scripts compare z and wb but not w0. `RULES.md`
  doesn't list w0.
- `controls_p.py`: `PLAN-P.md`'s controls 2 to 4, and its rules for the
  level and the other registers, for `v3p.c`'s results. When it compares
  the two draws of a pair, it compares w0 too; control 2 doesn't. It
  checks each case's block, name and ZBIAS against `cases_p.py`, but not
  its `fvf` and `v` fields. Control 2 uses the second program's records,
  and control 4 three lines of the first program's `V3Z.TXT`. It doesn't
  check that those two records are complete or that all their calls
  worked. `analyse.py` and `analyse_w.py` do, so run them on the same
  folders.
- `control1.py`: control 1, for one program's two runs. It doesn't check
  that they are two different runs, or that they are runs of PROGRAM.
- `levels.py`: the levels of all three programs. It checks that each is
  -2 * ZBIAS, that each marker is in the log once, and fbzMode's bias
  bits. It doesn't check the calls' results or other registers.
- `test_checks.py`: tests these scripts on made-up records. Nine of the
  306 tests check only that the script fails without a Python error, not
  the reason it gives.
- `cases_p.py` and `v3p_table.h`: `v3p.c`'s cases, and the header that
  `python -I cases_p.py <new file>` makes from them.
- `msvcrt.def` and `pe4.py`: for the build.

## Building the programs

They need 32-bit Visual C++ tools, Python 3, and a Windows SDK, for
`windows.h`, `ddraw.h` and `d3d.h`. `msvcrt.def` and `pe4.py` are our own
files. Run the commands in a new folder outside the repository, because
builds aren't committed. `<here>` is the path of this README's folder,
`<name>` is `v3z`, `v3w` or `v3p`, and `<source>` is the path of its `.c`
file:

    lib /nologo /def:<here>\msvcrt.def /machine:x86 /out:msvcrt_windows.lib
    cl /nologo /W4 /O1 /arch:IA32 /GS- /Gs65536 /Zl /Fe<name>.exe <source> /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS,5.01 kernel32.lib user32.lib msvcrt_windows.lib
    python -I <here>\pe4.py <name>.exe

The recorded builds used other paths, and `/Fo` for the folder of the
object file. The other options were the same.

The linker can't set a version below 5.01, and Windows 98 only runs 4.x.
`pe4.py` sets the version to 4.0. **Never start a program on the host.**
Each one changes the display mode. It ends at once unless
`GetVersionExA` gives the platform of Windows 95, 98 and Me. A
compatibility mode on a newer Windows may give that too, which wasn't
tested.

## Running one

This folder doesn't have all that a run needs. These are missing:

- the Windows 98 SE image with the driver, and its hash
- the disc that was mounted as D:, and its hash
- a tool that can write and read files in the image (steps 1 and 4)
- the script that started the emulator and sent its input (step 3)
- a configuration file, an input plan and a `files.json`. The
  [settings](#settings) and the stops are only given as text here
- the recorded register logs, `V3Z.TXT` files, screenshots and stops

1. Use a new copy of the Windows 98 SE image for each run. Put the
   program in the root of its C: drive as `V3Z.EXE`. All three write
   `V3Z.TXT` there.
2. Write a new configuration with the [settings](#settings) below. Start
   the patched rust-dos with `--config` and that file, so that it doesn't
   read your own configuration. Also use `--deterministic --cycles 50000
   --start-time "2026-11-04 12:00:00" --hidden --mute --debug-server
   127.0.0.1:0`, and `--log` with a new file. Set the register log's
   variable only for the run with that log.
   - A disc was mounted as D: in the recorded runs. It's not known
     whether it's needed.
   - The recorded runs had `keyboard_layout=auto`, which takes the host's
     layout. Use a fixed one, such as `us`, for a new run. These steps
     haven't been run with one.
3. Pause at each of these emulated times, in ms. The same stops are needed
   for the same deterministic run. They're the repeat's, and those of the
   first runs' script in its saved version (see `reglog.patch`, above).
   - At 65000, 67000, 69000 and 71000, send this while paused: Esc,
     Ctrl+Esc, R, and `C:\V3Z.EXE` with Enter.
   - At 60000, 66000, 68000, 70000, 73000, 76000, 80000, 90000, 100000
     and 120000, take a screenshot. Then keep the instruction count,
     emulated time and triangle count from `/api/status`.
   - After 120000's, end the emulator.

   The times fit that image and that disc. Others may need other times.
4. Run `rust-dos commit` on the copy. Then copy `V3Z.TXT` out of it. For
   the run with the register log, keep it with that log, as `reg.log`, in
   one folder. `V3Z.TXT` has to say "every call worked: yes", give the
   table's number of draws as its cases, and end with "end".

In each set, each of the three programs ran twice, once with the register
log and once without it. `control1.py` compares the two runs. It needs a
text file for each run, with a line of JSON for each of the ten
screenshot stops, in order. Other lines are skipped. `png` is the
screenshot's hash, with the same algorithm in both files:

    {"ms": 60000, "icount": 1, "emulated_ns": 2, "triangles": 3, "png": "hash"}

## Settings

These are all the settings of the 12 recorded runs, without comments.
They were the same in each run, except for the path of the image.
`--cycles 50000` replaces `cycles=max`. `<image>` and `<disc>` stand for
the paths, and several settings share a line here, separated by `;`. A
configuration file has one on each line. `[autoexec]` was empty.

    [emulator]
    scale=1; fullscreen=false; aspect=none; vrr=false; filter=nearest
    shader=none; crt_curvature=30; crt_glow=20; monochrome=off
    monitor_effects=off; post=off; composite=auto; composite_era=old
    cycles=max; auto_fps=60; cpu=pentium_ii; core=auto; fpu=exact
    machine=svga_voodoo3; voodoo=false; voodoo_memory=12
    voodoo_model=voodoo2; voodoo_renderer=software
    voodoo_texture_sampling=default; voodoo_scale=1
    voodoo_scale_shader=false; voodoo_anisotropy=16; voodoo_gamma=off
    powervr=off; powervr_filter=auto; capture_dir=capture
    record_ui=false; record_shader=false; memsize=256; ems=true
    umb=true; dos_high=true; dpmi=true; dos_version=5.00
    ide_hard_disks=true; floppy_controller=true; mouse_autocapture=true
    mouse_sensitivity=0.5; mouse_capture_messages=true
    pause_in_settings=true; version_check=true; rewind=false
    rewind_memory=256; idle_skip=true; idle_hint=false
    hard_disk_speed=maximum; floppy_disk_speed=maximum; voodoo_msaa=8
    voodoo_fps_cap=off; boot_cdrom=true; keyboard_layout=auto
    mouse_menu_hold=true; voodoo_dither=true; verite_risc=lle
    verite_mhz=25; verite_irq=10; auto_busy_os=true; builtin_windows=false
    windows_version=95; windows_color_depth=auto
    [sound]
    sbtype=sb16; sbbase=220; irq=7; dma=1; hdma=5; awe32ram=512
    opl=opl3; gus=true; gusbase=240; gusirq=5; gusdma=3; gusdrive=X
    midisynth=auto; mt32model=auto; sc55model=auto; lpt_dac=none
    tandy=auto; pit2_gate_at_start=false; hard_disk_noise=on
    floppy_disk_noise=on
    [mixer]
    master=50; speaker=100; sb=100; fm=100; gus=100; midi=100
    cdaudio=100; disknoise=100; lptdac=100; tandy=100; awe32=100
    monitor=100; speaker_filter=on; sb_filter=auto; reverb=off
    reverb_mix=50; chorus=off; chorus_mix=50; blocksize=512
    prebuffer=20; modem=100; windows=100
    [joystick]
    joysticktype=auto; deadzone=10
    [network]
    ipx=auto; ipxirq=auto; ipxframe=ethernet_ii; ne2000=false
    nicbase=300; nicirq=10; macaddr=auto; online=false
    relay=relay.rust-dos.com; player=; lan=off; lanhost=off; room=lobby
    [serial]
    serial1=mouse; serial2=modem; serial3=off; serial4=off
    serial1irq=4; serial2irq=3; serial3irq=4; serial4irq=3; uart=16550
    mousetype=microsoft; modemlisten=off; modemtelnet=off
    [phonebook]
    [printer]
    output=pdf; dpi=360; paper=letter; multipage=true; timeout=3000
    [achievements]
    enabled=false; hardcore=false
    [shell]
    autosuggest=true; colors=true; save_history=true
    history_size=1000; prompt_color=lightgray; command_color=white
    executable_color=lightcyan; unrecognized_color=lightred
    argument_color=default; flag_color=yellow
    suggestion_color=darkgray
    [vr]
    mode=off; controllers=both; spatial_audio=true; quality=auto
    screen_glow=100; scene_scale=100; seat_right=0; seat_up=0
    seat_forward=0; seat_turn=0; screen_fit=auto; graphics=auto
    resolution=auto; ambient_occlusion=auto; msaa=auto; refresh=auto
    foveation=auto; keyboard=off; time=now; time_speed=1; latitude=48
    weather=clear; weather_sound=70; lightning=true
    [vfx1]
    enabled=false; port=260; stereo=auto; swap_eyes=false
    view_size=36; steer=false; stereo_bios=true
    [drives]
    2=<image> -boot; D=<disc> cdrom
    [autoexec]

## Checking the results

With the `V3Z.TXT` and `reg.log` of each run in `<runs>/run<something>/`:

    python -I levels.py <runs>
    python -I analyse.py <first>
    python -I analyse_w.py <second>
    python -I controls_p.py <third> <first> <second>
    python -I control1.py <1, 2 or 3> <stops A> <run A> <stops B> <run B>

`<first>`, `<second>` and `<third>` are those folders, by program.
`control1.py` runs once for each program, on its two runs. Their order
doesn't matter, and it doesn't check which one had the log. Each script
prints `every check passes` and exits with 0, or lists what failed and
exits with 1. The raw logs, `V3Z.TXT` files and stops aren't here, so
these need new runs. This one doesn't. It writes its made-up records to
a new folder outside the repository:

    python -I test_checks.py <new folder>

**Most of these checks were added after the first runs, when their
results were known,** and before the repeat. The earlier scripts could
pass incomplete records, and none checked control 1 or `PLAN-P.md`'s
rules. The list of checks was written before their code. Checks that
judge a result come from the three rules files, except the one in
`levels.py` that each level is -2 * ZBIAS for all three programs. The
rest only check that the input is complete. No formula, level, limit,
exclusion or measured value changed. The scripts were tested on made-up
records first (306 tests, all passed). Then each ran once for each of the
first runs' records it checks, and every check passed. `control1.py` ran
once for each program. That only shows that those records pass. It
doesn't trace their build.

## The repeat

The rules, the predictions and the scripts of the repeat were fixed and
hashed before its build. Except for the checking scripts, they aren't in
this folder. Each of the six runs was made once, and its `V3Z.TXT` is
complete. The order was `v3z.exe`, `v3w.exe` and `v3p.exe`, each first
with the register log and then without it. After the six runs, the
checks ran once, with the same scripts as on the first runs' records.

The script that started the emulator is a copy of the first runs' one in
its saved version. It starts the new build and has time limits for waits
that had none. It also looks for `RUST_DOS_VOODOO_THREADS`
([Versions](#versions)). Its input is the same as in that version. The
stops and settings are those of all the first runs.

All the predictions came true:

1. There are 144, 50 and 66 cases. Each has the same number, marker,
   ZBIAS and level as in the first runs.
2. The checks that the first runs' records passed also pass on the
   repeat's.
3. The `V3Z.TXT` of all six runs and the three register logs are the same
   as the first runs', byte for byte. At each of the 60 screenshot stops,
   the planned time, instruction count, emulated time, picture (by its
   hash), triangle count and video mode are the same too.

This is what the scripts found in the repeat:

- `levels.py` matched all 144, 50 and 66 cases to one triangle each. The
  level is the low 16 bits of -2 * ZBIAS, read as a signed number, in
  each. W is NaN in 72, 0 and 6 of these draws.
- `analyse.py` found k = 2 by Z. The levels by W aren't used, because W is
  NaN there.
- `controls_p.py` found 3 pairs of draws whose W isn't finite. Their
  other registers don't count, but their levels do.
- Block 6's two pairs draw XYZ vertices. Their levels are -2 * ZBIAS.
  The register log's `w` (startW and its gradients) differs between the
  two draws of each pair. They differ in ZBIAS and in their place on the
  screen, so these records don't show what causes that. The private
  plan, which had already excluded startZ, startW and their gradients
  for these, was fixed before the first runs of `v3p.exe`. It isn't in
  this folder. `PLAN-P.md` has the same exclusion, so this check doesn't
  test whether ZBIAS changes W's registers there.
- `control1.py` found the same instruction counts, emulated times,
  triangle counts and pictures at all ten stops in each program's two
  runs, and the same `V3Z.TXT`, byte for byte. Only the third program's
  rule asks for all of these. `RULES.md` and `RULES-W.md` ask only for
  the instruction counts and the pictures.

The script can't see the screen. The repeat's screenshots show two
things about its input:

- Windows' Welcome window is open in the screenshots from 60 to 70 s and
  from 80 to 120 s. Esc is sent at 65 s, and the window is there before
  and after it, so what Esc did can't be told.
- At 70 s, the Run box already has another program's path in it,
  selected. The typing at 71 s is in no screenshot. Each run's `V3Z.TXT`
  has its own program's cases.

Nobody checked whether the disc starts a program by itself, or Windows'
setting for that.

## Limits

- The repeat shows what this driver sends to this emulated card, with
  this Windows and DirectX. Only this version was measured. No real card
  was measured, and neither was a driver for another 3dfx card. It shows
  nothing about Direct3D's other paths or the Voodoo's OpenGL renderer.
  It doesn't show that a game's picture is right.
- The repeat's programs and checks are the first runs' ones. A mistake in
  them would be in both sets.
- With a valid W, ZBIAS 0, 1, 2, 16 and 17 were measured by W. 8, 32, 255
  and 0xFFFFFFFE (which gives +4) have a valid level by Z only. By W, the
  first program has the formula's level for those four, but with a NaN
  W. That program sets no projection, and why its W is NaN isn't known.
- Nothing was measured for 3 to 7, 9 to 15, or anything above 17 except
  32, 255 and 0xFFFFFFFE. Using the formula for those is an assumption.

# Debugging rust-dos with an LLM agent

This guide is for AI agents (and humans scripting the emulator) using the
built-in debug server to run DOS programs, see what they do, and find
emulator bugs. For the full endpoint reference, run `curl localhost:8086/`.
This file covers how to use the endpoints well.

## 1. Start the emulator

```sh
cargo build --release
SDL_VIDEO_DRIVER=dummy \
  ./target/release/rust-dos --no-config -d /path/to/dos/files --debug-server &
until curl -sf localhost:8086/api/status >/dev/null; do sleep 0.2; done
```

- **Never use SDL's dummy audio driver (`SDL_AUDIO_DRIVER=dummy`) for a
  measurement of any kind.** It doesn't keep real time and its rate
  changes from run to run, so underrun counts and everything else read
  from the sound queue say nothing about the emulator, high or low (see
  `/api/underruns` below). The emulator warns on stderr and in the log
  when it is active. Use one of these:

  | The run | What to use |
  |---|---|
  | A timing measurement, or underrun counts | A real device, muted: `SDL_AUDIO_DRIVER=wasapi` (on Windows; `pipewire`, `pulseaudio` or `alsa` on Linux, `coreaudio` on macOS) and `--mute` |
  | The same on a machine with no sound device | The null output: `--audio-output null` |
  | Anything else with no window | Nothing to set: `SDL_VIDEO_DRIVER=dummy` or `--hidden` takes the null output |

  Before quoting a result, check that `audio_driver` in `/api/underruns`
  or `/api/stats` says what you meant to run on.
- **The run lock:** every run takes the machine-wide run lock shared, so
  a timing measurement started with `--run-lock-exclusive` (or wrapped
  in `rust-dos-lock exclusive -- CMD`) runs alone; see "The run lock" in
  CONFIGURATION.md. A run that waits for it has no debug server yet and
  says `run-lock: waiting for ...` on stderr, so a script that polls
  `/api/status` should watch stderr too. `rust-dos-lock status` lists
  the runs holding it with their debug servers.
- **Build mode:** use a quick build, or release for anything about speed.
  "Choosing a build profile" below has the rules.
- **No window:** `SDL_VIDEO_DRIVER=dummy` needs no window, and without a
  window `audio_output=auto` plays on the null output unless
  `SDL_AUDIO_DRIVER` names a driver. Nothing reaches the speakers, the
  output's queue empties at exactly 44,100 frames a second, and audio is
  still mixed and streamed. A run on a machine with no sound device
  plays on the null output too, with a window or without.
- **OpenGL without a window:** the dummy video driver has no OpenGL, so
  `renderer=auto` (the default) and `renderer=opengl` fall back to the
  software rasterizer. To run the OpenGL renderer on the host's GPU,
  leave `SDL_VIDEO_DRIVER` unset and pass `--hidden`: the window is made
  with its OpenGL context but never shown, and the 3dfx cards and the
  ToadForce draw with OpenGL by default, with `--deterministic` too. Set
  `renderer=software` for a run that has to draw them on the CPU.
- **A smaller OpenGL:** `RUST_DOS_GL_MAX_TEXTURE_SIZE=1024` makes the
  3dfx renderer lay out a Banshee's or Voodoo3's memory as if OpenGL
  allowed textures of no more than 1024 texels a side, and
  `RUST_DOS_GL_NO_BLIT=1` leaves out its program for 2D operations, as
  if it didn't compile: the card does them in software, the renderer
  still composes the picture, and stderr says
  `2D operations stay on the CPU`. With `voodoo_msaa`,
  `RUST_DOS_GL_NO_PER_SAMPLE=1` leaves out the program that blends each
  sample on its own, as on a driver without `GL_ARB_sample_shading`:
  blended triangles blend with each pixel's samples averaged, and
  stderr says `blending pixels, not samples`. On OpenGL ES,
  `RUST_DOS_GL_NO_READS=1` leaves out the reads of what OpenGL drew, as
  if the driver got them wrong: the CPU draws everything too, and the log
  says `The CPU draws everything too`. `RUST_DOS_GL_NO_FETCH=1` leaves out
  the program that the driver gives the pixel under it, as on a driver
  without `GL_EXT_shader_framebuffer_fetch` and
  `GL_ARM_shader_framebuffer_fetch`: dithered triangles that blend read a
  copy of the pixels, or the buffer itself where the driver has a texture
  barrier. `RUST_DOS_GL_VARIANTS=0` leaves out the shaders with a mode's
  registers compiled in, so that one draws everything, and
  `RUST_DOS_GL_VARIANTS=now` compiles each at its first draw.
- **C: drive:** `-d` sets it. `AUTOEXEC.BAT` in that directory runs at
  startup.
- **`--no-config`:** without it, rust-dos reads `rust-dos.conf` from the
  working directory or the per-user config directory. That file can mount
  drives and run commands at startup, and on first start rust-dos writes a
  template into the user's config directory. Pass `--no-config` for
  reproducible runs, or `--config FILE` to test a specific configuration.
- **Port conflict:** if port 8086 is in use, the emulator exits at startup
  with a `cannot bind` error. Kill the old instance (`kill $(pgrep -x rust-dos)`)
  or pass `--debug-server 127.0.0.1:<port>`.
- **Free port:** `--debug-server 127.0.0.1:0` lets the system pick a free
  port. The emulator prints the address it got on stdout, as
  `[DEBUG] Debug server listening on http://127.0.0.1:<port>/`. Use this to
  run several instances side by side, or when 8086 may be taken:

  ```sh
  OUT=$(mktemp)
  SDL_VIDEO_DRIVER=dummy \
    ./target/release/rust-dos --no-config -d /path/to/dos/files \
    --debug-server 127.0.0.1:0 > "$OUT" &
  until H=$(grep -om1 '127\.0\.0\.1:[0-9][0-9]*' "$OUT") &&
        curl -sf $H/api/status >/dev/null; do
    kill -0 $! 2>/dev/null || { echo 'rust-dos exited'; break; }
    sleep 0.2
  done
  ```

  The address line prints before the emulator starts answering requests,
  so the loop also waits for `/api/status`. A new, empty file from
  `mktemp` for every run keeps the loop from reading a port left there by
  an earlier run, or one written by another run of the same script, and
  from failing to find the file before the shell creates it.
- **Address:** open the server by IP address or as `localhost`:
  `http://127.0.0.1:<port>/`, or `http://192.168.1.20:<port>/` from
  another computer when it listens on that address. A computer's name
  gets 403, in a browser and in scripts, and so do `0.0.0.0` and a
  request without a `Host` header. If only a name leads there, find its
  address first, or send `-H 'Host: localhost'` with curl.
- **Web pages:** the server answers its own page and programs such as
  curl. It refuses changes and sockets that a browser asks for another
  web page (403, with the reason in `error`), and no other page can show
  its pages in a frame. On `127.0.0.1` and `localhost`, a link on another
  page is refused too: type or paste the address. At other addresses,
  browsers don't tell where a link or a picture comes from, and those
  open. A script that sends an `Origin` header has to send the server's
  own, `http://127.0.0.1:<port>`.
- **Output:** the emulator log doesn't go to stdout. It goes to
  `rust-dos.log` in the per-user config directory, replaced on every start.
  Read it through `/api/log` instead, which can filter it. When running
  several instances, give each its own file with `--log FILE`, or they
  replace each other's log. A crash ends the log with a `[CRASH]` line:
  a panic's message and place, or on Windows an exception's code and
  module. A run with `--hidden` or the debug server shows no dialog for
  it, so nothing waits for a click.

### Choosing a build profile

**Use quick to find and fix a bug,** in DOS programs and Windows games
alike. Build with `cargo build --profile quick --bin rust-dos` and run
`$CARGO_TARGET_DIR/quick/rust-dos`. It is release compiled incrementally:
no debug assertions, and integer overflow wraps as in release. Rebuilds
after three small fixes took a tenth to a quarter of release's processor
time. An edit of code that is used everywhere, such as the bus or the
CPU, can cost up to a full build, about two thirds of release's. The
program is slower than release's: a 3D game drawn in software took twice
the processor time. So a check of the finished fix often needs release.

The first row that fits decides:

| What the build is for | Profile |
| --- | --- |
| A debugger with full symbols, or a check for overflows and `debug_assert!`s | dev |
| Timings, `tools/icount.py`'s counts, and bugs that depend on the host's speed: low frame rates, stutter, crackling sound, underruns, input lag | release |
| A build of main that other tasks share ("Builds of main" in `docs/comparing-builds.md`) | release |
| Finding a bug, working on a fix, probes | quick |
| The game check (step 3 in AGENTS.md) and comparisons of behaviour or pictures, with `--deterministic`, or live at fixed `--cycles` where quick keeps up | quick or release |
| The same in any other live run, `cycles=auto` included | release |

- **Check that it keeps up** in a live run: with a fixed `--cycles`, read
  `activity.emulated_ns` from `/api/status` twice, at least five wall
  seconds apart, in the scene that the bug is in. A menu or a loading
  screen says nothing about a mission. Under 0.95 of the wall time, the
  build falls behind, and the program gets other timing than it should,
  which can hide a sound or timer bug. Switch to release then. If release
  falls behind too, lower `--cycles` or wait until the machine is less
  busy, and don't judge sound or timers by that run.
- **At `cycles=auto` a slow build doesn't show.** `auto` slows the guest
  down to match the host, so the ratio stays at 1 and the game runs on a
  slower PC than it would with release. That can hide a bug or make a
  broken fix look good, so a check of the finished fix at `auto` uses
  release.
- **`--deterministic` keeps a slow run in step, but changes what runs:**
  `cycles` is fixed, input arrives only while the machine is paused, and
  while OpenGL draws a 3D card the window's frames come at fixed emulated
  times ("Deterministic comparisons" in `docs/comparing-builds.md`). Use
  it only when the bug shows under it, and never for a bug in
  `cycles=auto` pacing or in the timing of live input.
- **Never take a speed from quick.** A performance bug is measured on
  release builds, before and after.
- **A comparison can have quick on one side and release on the other**,
  such as main's shared release build, with `--deterministic`, or at the
  same fixed `--cycles` where both keep up. If the two differ where the
  change doesn't explain it, build both sides with the same profile
  before you look further.
- **The first quick build of a worktree is a full one,** and in a target
  directory without a `quick/` folder it compiles the dependencies too.
  So is the first one after another worktree used the directory: the
  compiler keeps its incremental data for one source folder at a time.
  Neither costs much more than a release build.
- **The profiles write to different folders,** and the examples in this
  file use the `release` path. Run the program from the folder you built
  last. On Windows it needs `SDL3.dll` on `PATH` or beside it, so copy
  the DLL into `quick/` too.
- **Only the main crate has it.** `libretro/` and `web/` are workspaces of
  their own, without this profile.
- **Dev is slower still.** In a study at commit 48f7931f9 it took 2.7 to
  4.1 times as long as release in two built-in Windows programs at fixed
  cycles, and 7 to 12 times the processor time wherever the emulator's
  own Rust code does the work. Dev panics where release wraps, and runs
  the code behind `cfg!(debug_assertions)`. A panic that only dev shows
  is a real bug: file an issue for it. `cargo test` writes a test build
  to `debug/rust-dos` too, so run dev right after you build it.

**Where these rules come from.** Fixes from main were built again with
`-j 4` beside other work, so the processor time says more than the time
on the clock. They are estimates for this choice, from one build each:
never quote them as timings.

| Build | Time on the clock | Processor time |
| --- | ---: | ---: |
| release, all of the workspace's crates | 366 s | 994 s |
| quick, the first build in the target directory, dependencies included | 339 s | 1,048 s |
| quick, a full build of the workspace's crates, as after another worktree's | 242 s | 626 s |
| quick, after #4371's change (one file) | 54 s | 97 s |
| quick, after #4375's change (one file, 29 lines) | 83 s | 240 s |
| quick, after #4394's change (three files) | 85 s | 250 s |
| quick, after a commit that changes no code | 24 to 29 s | 26 to 30 s |

Release compiles the rust-dos crate whole after any edit, which is nearly
all of its row's time. In mission 1 of G-Police (`fixtures/g-police`,
built-in Windows 98 SE, software Voodoo3, `--deterministic`), quick with
and without `lto = "off"` gave the same pictures, guest instruction counts
and sound peaks at all 18 stops. Without it, the emulator took about as
much processor time as release. With it, it took twice as much, and the
150 emulated seconds took about 110 s longer on the clock.

All examples below use `H=localhost:8086` and `J='-H content-type:application/json'`.

## 2. The basic loop: act, then look

```sh
curl -s $J -XPOST -d '{"text":"t\n"}' $H/api/input/type    # run T.COM
curl -s "$H/api/screen/text?format=text"                    # read the screen
```

- **Input calls block until the input is delivered.** When they return, the
  program has received it, so you can look at the screen right away. The
  program may still need a moment to react; if the screen hasn't changed
  yet, wait briefly and check again. Pass `?wait=false` to return
  immediately.
- **Use text mode where you can.** `/api/screen/text` is a few hundred
  tokens; a screenshot costs far more. It returns HTTP 409 in graphics modes,
  and only then should you use `/api/screenshot` (a PNG, including the text
  and mouse cursors). Its size is the picture's: 640x400 in text modes, and
  the mode's own size in graphics modes, doubled where it is small (mode 13h
  is 640x400, mode 12h and 320x240 "mode X" 640x480). `/api/status` →
  `video.frame` has it.
- **Capture the display shader** with `/api/screenshot?shader=true`. This
  explicitly renders and reads back one frame through the active upscaler
  and shader, independent of `record_shader`; the default endpoint stays
  unfiltered. The response uses the filtered output size: the size the
  window shows the picture at, without the black bars. With
  `upscaler=none` and `shader=none` it is the picture scaled as the window
  scales it (`filter`), which shows how evenly its pixels come out at a
  scale that isn't a whole number. It returns HTTP 409 with the SDL
  renderer, which has no OpenGL output to read back. For example,
  `curl -fsS "$H/api/screenshot?shader=true" -o xbrz.png` saves the
  filtered PNG; add `&format=raw` for RGB24 bytes and size headers.
- **Find the highlighted item in a text-mode menu.** The text alone doesn't
  show which item is selected. The JSON reply of `/api/screen/text` (without
  `format=text`) has `attrs`: for each row, runs of cells with the same
  attribute as `{"col":19,"len":21,"attr":"71"}`. `col` and `len` count
  cells, one character of `lines` each; a box-drawing character is three
  bytes in UTF-8, so slice a line by characters. A selected item or field
  is usually a run of its own, such as blue on light grey (`71`) in a row
  of light grey on blue (`17`). `blink` says whether attribute bit 7
  blinks the character (when false it selects a bright background, so `F1`
  is blue on bright white), and `mono` is true for the MDA and Hercules,
  whose attributes are `07` normal, `70` reverse, `01` underline and `08`
  bright.
- **Check state with `/api/status`.** It reports `shell_idle` (true at the
  DOS prompt), `cs_ip`, the video mode and `video.adapter` (the display
  adapter `machine` gives programs), `paused`, `input_queue`, and
  `cycles_per_ms`, the current CPU speed. `memory` has the RAM's size (`mb`)
  and whether it is the default for the CPU, the display adapter and
  `builtin_windows` (`derived`: true while `memsize` isn't set; after a save
  state is loaded, while the state's size is the default for its hardware).
  `cpu` has the processor's `model` and whether it is the default for the
  display adapter (`derived`: true while `cpu` isn't set; after a save state
  is loaded, while the state's model is the default for its adapter).
  `paused` (with `stop` and `stop_seq`) says whether the debugger has stopped
  the machine, at a breakpoint or otherwise. `cpu_state` is the processor's
  own state: `Running`, or `Halted` after HLT until an interrupt. It stays
  `Running` while the machine is paused, so wait for a stop with `paused` or
  the journal's `paused` entry, not with `cpu_state`. `video.name` names the
  picture on the monitor, `video.width`/`height` give its size, and
  `video.scanout` says which device scans it out (`device`: `vga` for the
  adapter's VGA and VESA modes, or the 3dfx card's `banshee`, `voodoo1` or
  `voodoo2`) and the bits of its pixels (`bpp`, in a VESA mode or the card's
  own; null in the VGA's standard modes, which the name tells). While a
  Banshee's or Voodoo3's desktop shows, as under Windows, `name` is like
  `Banshee 640x480x16`, and `video.mode` is still the mode the BIOS last
  set, often text mode 3. `video.vga` shows the CRTC Start Address the
  program set and the one on screen, which helps when a game that flips
  pages flickers or shows half-drawn frames. `video.crt` is the display
  timing the VGA registers describe (refresh rate, total and displayed
  scanlines): port 3DAh reports retrace and display enable from it in
  emulated time, and the Start Address is latched at each retrace. In a VESA
  mode (`video.name` is `Vesa`), `video.vbe` shows the VBE mode number, size
  and bits per pixel, the bank of the window at A0000h, the bytes per scan
  line, the displayed start offset and the DAC width; the log has a `Switch
  to VESA mode` line for each mode set. With `machine=svga_et4000`,
  `video.et4000` has the chip's CR30-3Fh, whether the KEY is set, Segment
  Select (write bank low, read bank high), the Sierra DAC's command register
  and HiColor bits, and the VESA mode set; its Super VGA modes are VGA modes
  (`Graphics320x200` for 256 colours or HiColor, `Vga640x480` for 16) at the
  size `video.width`/`height` give, and the log has a `Switch to Tseng mode`
  line for each. `pic` shows both interrupt controllers' vector bases and
  their request (`irr`), mask (`imr`) and in-service (`isr`) registers,
  master first: a request that stays set under a mask bit is an IRQ the
  program has turned off. With `[vfx1]`, `vfx1` has the VFX1's port, the
  driver's video mode (0 mono, 1 pages, 2 lines), the page select register,
  how often it was written and how often the game read the head tracker
  (`polls`), and whether the shutter glasses' 3D BIOS has its glasses on.
- **Read the VGA DAC with `/api/vga/dac`** (`features` has `vga_dac`).
  The status's `video.vga.dac` has only the first 64 entries; this has
  all 256, as `RRGGBB` of 6 or 8 bits a component (`bits`), which a
  256-colour mode's palette effects need. It also gives the pixel mask,
  `read_index` (what a read of 3C9h takes), `write_index` (what a write
  takes), the `component` the two share, so a half-written entry shows,
  and `state`, what 3C7h reads. Reading it moves no index, unlike reading
  3C9h in the guest. An adapter without a DAC (EGA, CGA, Tandy, PCjr,
  Hercules) answers `"present": false`. A 3dfx Banshee's or Voodoo3's
  desktop and the ToadForce's 8-bit modes use the card's own palette,
  which this doesn't show. On an ET4000, 3C6h also reads the Sierra
  command register (in `video.et4000`), and `mask` is only the pixel
  mask. A Vérité's RAMDAC writes these entries, but keeps its own
  index, component and mask, which the fields here don't show.
- **Check whether the program steers with the mouse with `/api/status`
  → `mouse.steering`.** True when the program steers with the mouse's
  motion (it reads the driver's motion, has DirectInput's mouse, or, in
  the built-in Windows, hid the cursor and holds the capture or keeps
  putting the cursor back with SetCursorPos). A click on the window then
  captures the mouse, and with `mouse_autocapture` so does the pointer
  coming over it.
- **Check which host GPU draws with `/api/status` → `display`.** It is
  the log's `[DISPLAY]` line: with OpenGL, the API and version the window
  got ("OpenGL 4.6 core", "OpenGL ES 3.0"), the driver's version string,
  the graphics chip (GL_RENDERER) and its vendor (GL_VENDOR), which on a
  laptop with two chips says which one the driver gave the program;
  otherwise SDL's renderer and why OpenGL 3 wasn't there. `display_gl`
  has the API (`desktop` or `es`), the profile asked for (`core`,
  `compatibility` or `es`) and the version apart, or null without
  OpenGL (`gl_api` in CONFIGURATION.md).
- **Check sound with `/api/status` → `audio`.** `driver` says what plays the
  sound (`wasapi`, `null`, `dummy`...), `muted` whether the mixer's mute
  (`--mute`, Ctrl+F8) is on, `peak` is the loudest sample mixed since the
  last `/api/status?reset_peak=true`, or since power-on (0 means only
  silence was mixed), `underruns` counts the video frames that found the
  output device's queue empty (see `/api/underruns` below), and
  `sound_blaster` is the card's BLASTER string for where it answers now,
  after a driver or a Plug and Play configuration moved it (null without a
  card, or while a ViBRA16C's audio device is inactive). To listen or
  analyse, record `/ws/audio`: a JSON format header, then s16le stereo PCM
  at 44.1 kHz
  (`curl -s --max-time 3 ws://localhost:8086/ws/audio -o audio.bin`).
  `ultrasound` is the ULTRASND string, and `midi_synth` says what plays the
  MPU-401 (`soundfont`, `gus` or `none`), with its active voices and any
  patches it couldn't load. `cd` shows the CD audio a CD image drive plays
  through MSCDEX: the drive, `playing`, `paused` or `stopped`, the track and
  the position (MM:SS:FF), or null when nothing was played; the log has a
  `[MSCDEX] Play audio` line for each Play request. A read of
  `/api/status?reset_peak=true` returns `peak` and then sets it back to 0 in
  the same step, so no sound falls between the two. Plain reads leave it, so
  a watcher polling the status doesn't move another reader's window. For a
  scene's peak, read with `reset_peak=true` at its start and at its end, and
  let one reader reset it at a time (`fixtures/run.py` does at each stop of
  a plan). `peak_reset` is `on_request` in a build that works this way.
  Builds from before the parameter set the peak back to 0 at every read, and
  their `audio` has no `peak_reset`.
- **Find what ran the sound device dry with `/api/underruns`.** The queue is
  looked at once a video frame, and in a protected-mode program at
  `cycles=auto` also every 10 ms of the host's time in a frame that takes
  longer. `dry_checks` counts the looks that found it empty
  (`audio.underruns` of `/api/status`), and `events` the stretches of them
  in a row. A dry check fills the queue up to its target, with silence if it
  has to, so each check after the first in a stretch means the device played
  all of that and ran out again: three in a row are three gaps with the
  target's length of sound or silence between them, and one event. A check
  while the machine is paused or in the settings window counts as neither
  and ends a stretch. The first check after the start finds the queue empty,
  so `events` starts at 1.

  The other way the sound breaks up is a skip: a frame after a stall brings
  sound that leaves more than 83 ms beyond the target queued, or more than
  150 ms in all, and the oldest of it is dropped. (Two frames' sound beyond
  the target always stays.) What stays plays up to 0.5% faster, which takes
  5 ms a second out of the queue. `drops` counts the checks that dropped
  sound and `dropped_ms` how much (in `/api/status`, `audio.drops` and
  `audio.dropped_frames`). They leave out what fast forward and `--unpaced`
  drop: those bring more sound than plays on purpose, and the device gets
  silence for it. Gaps and skips don't show in `/ws/audio` or recordings,
  which get the sound before the queue. The log has an `[AUDIO]` line about
  new gaps and drops at most once a second, and the sound overlay
  (Ctrl+Shift+A) shows the counts on the picture.

  The first dry check after a frame without one, once the device has played
  sound, keeps the queue 10 ms longer from then on, up to 60 ms over
  `blocksize` and `prebuffer`, and a minute without a dry check takes 10 ms
  of that off again. `queue_growth_ms` is what it keeps on top now (in
  `/api/status`, `audio.queue_growth_frames`), and each record's `target_ms`
  includes it. So stalls of the host come with fewer gaps after the first,
  and a count of dry checks over a run reads a little lower than it did with
  a fixed queue; compare counts of runs of one build only.

  At `cycles=auto`, `held_batches` counts the frames that ran slower than
  the speed `auto` set, because the queue was short and the host couldn't
  run them in time (`src/soundguard.rs`), and `held_ms` the emulated time
  their programs lost to it. `look_wait_ms` is the longest one of the checks
  inside a frame waited after it was due, `look_wait_emulated_ns` when that
  was, and `look_late_ms` how much of such a wait was the helper thread's at
  most.

  `audio_driver` says what the counts ran on. Measure underruns on a real
  sound device, muted (on Windows, `SDL_AUDIO_DRIVER=wasapi` and `--mute`),
  or on the null output (`--audio-output null`) on a machine without one.
  Never on SDL's `dummy` driver: it plays nothing, doesn't keep real time,
  and its dry checks can't be predicted. The resampling that holds the
  queue at its target makes up 0.5% at most, and one series on Windows 11
  saw it take 512 frames about every 11.4 ms, 44,940 frames a second
  where WASAPI took 44,120, so Myth: The Fallen Lords gave 10 to 13 dry
  checks a minute with no frame over 18 ms. Later, on a quiet machine, the
  same game gave 0 to 2.3 a minute over six 3-minute runs, on one scene
  where the null output gave 0 in all six and muted WASAPI 0 to 0.33.
  Why the rate moves that much isn't known. So a low count from `dummy`
  doesn't show the host kept up, and a high one doesn't show it fell
  behind. Its events have a `gap_ms` shorter than `queued_after_ms`. A
  count from `dummy` can't be corrected afterwards: run it again.

  `--mute` is Ctrl+F8 from the start: `pump_audio` hands the device
  silence and it plays on at its own rate, so the queue behaves as with
  the sound on, while `/ws/audio`, recordings and `peak` keep the sound.
  `master=0` in `[mixer]` would silence those too. The null output takes
  blocks at the device's `blocksize`, as SDL's device does, but its clock
  is exact and it has no host driver to run late, so it shows what the
  emulator's own frames add and nothing from a sound driver.

  `log` has the last 32 events, oldest first, each described at the check
  that started it: `event` (its number), `at_ms` (host time since the frame
  loop started), `gap_ms` (the time since the previous check),
  `queued_before_ms` and `queued_after_ms` (the queue when the previous
  check came and when it had added its sound; null at the first check),
  `target_ms` (the queue it aims for), `speed` (emulated seconds a wall
  second over the last quarter second), `gap_speed` (the same over
  `gap_ms`), `cycles_per_ms`, `dry_checks` and `stretch_ms` (the checks of
  this stretch and the time from the first to the last). A gap longer than
  `queued_after_ms` is what runs the device dry.

  `split_ms` divides `gap_ms` by what the main thread did: `cpu` (running
  the machine, with whatever devices do as it runs, such as a 3dfx card's
  triangles drawn on the main thread), `video` (bringing the picture up to
  date and composing it), `present` (handing it to the window), `wait`
  (waiting for the frame's time, which is sleep) and `other` (the host's
  events, the debug server's requests, rewind's states, the sound itself).
  Its parts add up to `gap_ms`. The check comes after the machine's run and
  before the picture, so a split holds the picture of one frame and the
  machine's run of the next. `other` also holds time the debug server
  took, such as a state load, and a load moves emulated time, so the
  `gap_speed` of the gap it fell in says nothing. None of these numbers
  are in save states.
- **Gravis Ultrasound:** the built-in Gravis patch set is on the
  read-only drive X: in `X:\ULTRASND`, where `ULTRADIR` points, so a game
  needs no copy of the Ultrasound software on C:. `/api/gus` shows the IRQ
  and DMA the driver latched, the reset and mix registers, IRQ status and
  line, timers, DMA, the number of active and playing voices, and every
  voice's registers. A card that plays nothing often has `reset` without
  bit 1 (DAC off) or voices whose volume stays 0.
- **Kill a stuck program** with `POST /api/control/reboot_shell`. It does
  what the settings window's close does: the batch file that started the
  program ends (with any `[autoexec]` lines not yet run), held keys come
  up, the launched game and its autoinput stop, and the prompt comes back
  on C: (else the lowest drive mounted) with every drive at its root
  directory. This is better than restarting the emulator.
  `POST /api/control/reboot` resets the machine as Ctrl+Alt+Del does: DOS
  starts over and runs its startup again.

## 3. Input details

| Want | Request body (`POST /api/input/...`) |
|---|---|
| Type a command | `type` `{"text":"dir /w\n"}` |
| Special key | `key` `{"key":"f10"}`, or `"esc"`, `"up"`, `"enter"`, `"pagedown"`, ... |
| Key combination | `key` `{"key":"x","mods":["alt"]}`. Ctrl+letter sends ASCII 1-26. |
| Hold a key | `key` `{"key":"right","hold_ms":500}`, or `"action":"down"` then later `"up"` |
| Click | `mouse` `{"action":"click","x":320,"y":200}` |
| Gamepad | `pad` `{"inputs":["start"]}`, `"action":"down"` then `"up"` to hold |
| Sequence | `batch` `[{"type":"type","text":"cd game\n"},{"type":"wait","ms":500},{"type":"type","text":"game\n"}]` |
| Next disc | in a `batch`: `{"type":"swap"}`, or `{"type":"swap","drive":"D"}` for one drive; `{"type":"next_disc"}` for a player's Ctrl+F4 |

- **A click or a press that moves the pointer** (`x` and `y`, or `dx`
  and `dy`, with `"action":"click"` or `"down"`) leaves it there for
  `settle_ms` (50 by default) before the button goes down, and a click
  holds the button for `hold_ms` (50). A real mouse rests over a button
  for frames before it clicks, and programs that act on a button only
  after they have seen the pointer over it (MtG BattleMage's menus)
  ignore a press that comes in the frame of the move. `"settle_ms":0`
  presses at once.
- **Mouse coordinates** are pixels of the screenshot by default.
  Pass `"coords":"virtual"` to use the INT 33h driver's own coordinates.
  `"dx"` and `"dy"` instead move by that much, as a captured mouse does:
  programs that read the PS/2 mouse themselves, such as Windows, only
  follow motion, so steer their pointer with these.
  `/api/status` → `mouse` shows the driver's position and `buttons`,
  whether it is installed and its cursor is `visible`, the cursor's
  `range` as min x, min y, max x, max y (INT 33h AX=0007h and 0008h, or
  what the last reset or mode set gave), the program's `event_handler`
  with its mask (AX=000Ch), and the PS/2 mouse's state as `ps2`.
- **A held key repeats** as a PC keyboard's does, in emulated time: its
  make code (and keystroke) comes again 500 ms after it went down, then
  10.9 times a second, or at the rate a program set (command F3h, INT 16h
  AX=0305h), until it comes up or another key goes down. A game that
  moves one step for each make code it reads (Starflight) walks for as
  long as `hold_ms` holds the key.
- **Keys arrive at most one scan code per frame** (about 16 ms). A long
  `type` string takes roughly 2 frames per character, or 4 for shifted
  characters.
- **Unknown key names** return an error that lists all valid names.
- **A gamepad** plugs in with the first `pad` event and stays the
  first pad, before the host's controllers and a VR headset's, until
  rust-dos exits, in deterministic mode too. `inputs` are the names a
  game's `[gamepad]` mapping uses (`up`, `a`, `l2`, `start`,
  `lstick_left`...; a stick's direction pushes it all the way), and it
  plays as a host's pad would: through the game's mapping, as keys with
  `pad=keys`, or as the game port's joystick. In deterministic mode,
  `pad=auto` takes the host for one with a keyboard, so the pad is the
  joystick there on every host, and what it holds stays held while the
  machine is paused.
- **Unknown fields** are refused with HTTP 400 naming the field and the
  ones the event has, and nothing in the request is queued:
  `{"key":"o","modifiers":["alt"]}` gets 400 and presses nothing, with
  "(did you mean `mods`?)" in the error. The other JSON bodies (control,
  breakpoints, watchpoints, memory, trace, ports, drives, state, speed)
  refuse unknown fields the same way.
- **Stop pending input:** `DELETE /api/input` clears whatever is still
  queued.
- **Hotkeys:** keys sent here don't go through `[hotkeys]`. Ctrl+F12
  (the settings window) and Ctrl+Shift+S (the sound visualizer) act as
  they do in the `rust-dos` profile whatever the profile is, and every
  other key goes to the machine, Ctrl+F1 too.
- **The settings window** opens with `DOSCONFIG` at the prompt or
  `key {"key":"f12","mods":["ctrl"]}`, and closes with the same key or
  `esc`. While it is open the machine is paused, `/api/status` shows
  `"settings_window": true`, screenshots show the window, and keys and
  mouse clicks go to the window instead of the machine. Recordings and
  Ctrl+F5's screenshots leave it out, unless `record_ui` is on. While
  the gamepad mapping's editor waits for a button's keys, the keys sent
  are those keys (`leftctrl` too), and `enter` or `esc` ends the wait.
  Ctrl+F12 still closes the window then.
- **A host gamepad:** `POST /api/host/pad {"held":["select","start"]}`
  plugs in an SDL virtual gamepad, as if one were plugged into the PC,
  and holds the inputs named (`padmap`'s names: `up`, `a`, `l2`,
  `lstick_left`, `select` and the others of `[gamepad]`), letting go of
  the rest; `{"held":[]}` lets go of all. `DELETE /api/host/pad` unplugs
  it. The reply comes once the front end has set the pad, with the
  inputs held, or with 500 and SDL's error when it can't make one. The
  front end reads it as it reads a real pad, and puts it before any real
  one, so it is the pad a game's `[gamepad]` mapping plays and the game
  port's first (a VR headset's controllers still come before it). Like
  a real pad, it does nothing while the machine is paused, nor in
  `--deterministic` runs, and a `[gamepad]` mapping ignores it while the
  settings window is open. It isn't input to the machine: it doesn't
  queue, wait or go in recordings, and the machine sees it from the
  front end's next frame. While it is plugged in, every pad's input
  reaches the program whether or not its window has the focus (SDL's
  `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS`), as a hidden window never has
  it. Only the program has it, not the libretro core.
- **The host's keyboard:** `POST /api/host/keys {"held":["Left
  Alt","F11"]}` holds these keys, by SDL's scan code names (`A`, `Right`,
  `Left Ctrl`, `Return`, `F11`), and lets go of the others held through
  here (`{"held":[]}` lets go of all). The window takes their key events
  at its next frame as if a player typed them, before the real
  keyboard's: through `[hotkeys]` (Alt+F11's rewind, Alt+F12's fast
  forward), the settings window and the keys the machine holds, which
  `/api/input` keys bypass. The keys let go come up first, then the
  others go down in the order named, each with the modifiers held. The
  reply comes once the front end has taken them, or is 400 for a name
  SDL doesn't know. It doesn't queue or wait, and a recording has the
  keys that reach the machine as the window's. Only the program has it,
  not the libretro core. They also answer a box that the window opens by
  itself, such as the one about a game's wrong `GLIDE2X.OVL`; a run with
  `--hidden` or `--deterministic` has no such box.

### Scripts that wait for the machine

A script keyed to elapsed time breaks when the emulator's timing
changes: the game reaches its title screen a few milliseconds earlier or
later, and the keys land somewhere else. An input batch can wait for an
event in the machine instead, and these waits sit in the batch beside
`type`, `key`, `mouse` and `wait`:

| Event | Waits until |
|---|---|
| `{"type":"wait_address","lin":"0001A2B0","code":"55 8B EC"}` | an instruction at that linear address (CS base plus EIP) is about to run, with these code bytes there (optional) |
| `{"type":"wait_text","text":"Press any key","row":24}` | the text screen shows the text, in that row (from 0) if `row` is given |
| `{"type":"wait_mode"}` | the video mode or the picture's size changes |
| `{"type":"wait_mode","width":800,"height":600}` | the picture is 800 by 600 pixels, the size `/api/frame/hash` gives |
| `{"type":"wait_frame","hash":"3f0c..."}` | the picture's hash is this one (`/api/frame/hash`) |
| `{"type":"wait_poll","device":"keyboard"}` | the program asks for the keyboard (INT 16h's read and status calls, a read of port 60h), or with `"mouse"`, calls INT 33h |

```sh
curl -s $J -XPOST $H/api/input/batch -d '[
  {"type":"wait_text","text":"Press any key","label":"title"},
  {"type":"key","key":"space"},
  {"type":"wait_mode","timeout_ms":20000},
  {"type":"wait_address","lin":"0002F3A4","code":"E8 5C 01"},
  {"type":"type","text":"N"}]'
```

- **Where the events are looked for:** at the points where input is
  delivered. With `--deterministic` those are every 10 emulated
  milliseconds, so a script with waits gives the same run every time,
  whatever the host's speed. An address is caught by the
  per-instruction hook as it is reached, and the wait ends at the next
  point. Without the mode the points are the host's frames. The events
  are never looked for by a client polling over HTTP.
- **Already there:** `wait_text` and `wait_frame` end at once if the
  text or the picture is there when the wait starts, and so does a
  `wait_mode` with a size if the picture has it. A program can change
  its mode before the input in front of the wait has gone in: a key
  takes an input point to go down and another to come up. Give the size
  where it can. `wait_mode` without one, `wait_poll` and `wait_address`
  wait for something that happens after the wait starts.
- **Code at the address:** with `code`, the address counts only when
  those bytes are there as the instruction is about to run: the same
  address in the shell, or in a loader before the game's code is read
  in, doesn't end the wait. `lin:` before the address is allowed, as in
  `fixtures/run.py`'s plans. The hook runs while the wait does, which
  takes the machine off the recompiler until it ends.
- **Timeouts:** each wait has `timeout_ms` in emulated time (default
  60000), counted from the start of the millisecond the wait started in.
  A wait that times out ends its request as failed: the operation's
  error starts with `wait_timeout:` and names the wait, its `label` if it
  has one, and its index in the batch, and the rest of the batch is
  dropped. The `op_failed` entry and the reply of a waiting request have
  the wait as `wait`; a `wait_address` that was reached with other code
  there has `other_code` and `other_code_hits`.

  ```json
  {"error":"wait_timeout: wait_text 'title' (event 0) not met within 60000 ms",
   "wait":{"event":"wait_text","text":"Press any key","row":null,"step":0,"timeout_ms":60000,"label":"title"}}
  ```
- **The journal** has a `wait_met` entry for each wait that ended, with
  the wait's fields and `waited_ms`, at the emulated time and
  instruction count it ended at.
- **Time waits:** `wait` stays. In deterministic mode it counts from the
  start of the millisecond it starts in, like the other waits, so a wait
  of whole input points ends exactly that many points later.
- **Stopping after a wait:** in deterministic mode,
  `resume {"until_wait":"title","after_ms":500,"until_ms":60000}`
  pauses 500 ms (0 by default) after the start of the millisecond in
  which the queued wait labelled `title` was met, with
  `"reason":"wait"`. That is the stop a `resume {"until_ms":N}` at the
  same time makes, so the run is the same as with that stop. If the wait
  times out, it pauses at once, and so it does if the wait is dropped before
  it starts: a wait before it in its request timed out, or the queue was
  cleared. The stop has `wait` with the `label`, `met` (false for a timeout
  or a drop), `ended_ns`, the emulated time at which it was met, failed or
  dropped, and `after_ms`. `until_ms` stops it first if that time comes
  first (`"reason":"time"`). A label that no queued wait or wait under way
  has is refused with 400: a wait that has ended is in the journal
  (`wait_met`, `op_failed`). `fixtures/run.py` stops a plan's stop "after" a
  wait in this way.

To learn the values to wait on, stop the machine where the script should
wait (`resume {"until_ms":N}`, a breakpoint) and read them:
`/api/frame/hash` for `wait_frame`, `/api/screen/text` for `wait_text`,
and `/api/registers` (CS base plus EIP) and
`/api/memory?addr=lin:ADDR` for `wait_address`.

```sh
curl -s $H/api/frame/hash
# {"hash":"3f0c9e1b2a77d0c45e61f0aa","width":640,"height":400,"mode":"Graphics320x200",...}
```

The hash is SHA-256 over the picture the machine shows, at the mode's
own size (640x400 for text modes and mode 13h), of which the first 12
bytes in hex: the width and height as little-endian 32-bit numbers, then
the red, green and blue of each pixel, row by row. It leaves out what
the window draws over the picture (the text and mouse cursors, on-screen
messages), and blinking characters are in their visible phase, so it is
the same on every host and at any window size or shader. While OpenGL
draws a 3D card, it is of the picture in the card's memory, which has
the pixels of the host's GPU: it repeats on that host, and
`/api/screenshot` can differ from it. The game suite's shots use the
same hash. It has `mode`, the picture's size and the emulated time
beside it.

### Scripts from files, and recording the window's input

`--input-script FILE` plays a script from the first input point, as a
batch sent at the startup pause does. The file is what
`/api/input/batch` takes: a JSON array of events, or
`{"events":[...]}`. The log and stderr say when it ended, or why it
failed.

`--record-input FILE` records the keyboard and mouse input given in the
window, and writes it as such a script when rust-dos exits: keys as
`{"type":"key","scancode":30,"action":"down"}` (with `"extended":true`
for the keys that have E0h before their scan code), the mouse as
`{"type":"mouse","x":40,"y":16,"coords":"virtual"}` or
`{"type":"mouse","dx":2.5,"dy":-1.25}` and its buttons, with `wait`
events between them in emulated milliseconds.

```sh
rust-dos --deterministic --cycles 10000 -d /path/to/game --record-input session.json
rust-dos --deterministic --cycles 10000 -d /path/to/game --input-script session.json
```

- **With `--deterministic` the replay is exact.** The window's input
  then waits for the next input point, as a script's does, and the
  recorder writes the waits that make a replay take each event at the
  point where the recorded run took it. Keys go in one scan code per
  point and are held back while the program hasn't read the one before,
  in both runs alike. The replay needs the same configuration,
  `--cycles` and `--start-time`. Input given while the settings window
  is open goes to the window and isn't recorded.
- **Ending a waiting helper on the built-in desktop** is a window
  command. A recording captures the modifiers sent to the machine but
  cannot replay the command, even with `--deterministic`. To repeat the
  action, send the shortcut shown on the desktop with `/api/host/keys`
  once the same helper is waiting, then release the keys.
- **When the window lets go of the machine's keys:** as the settings
  window opens, the machine is paused, the window loses the focus or a
  state loads, the keys and buttons held are let go at once, and the
  window's input still waiting for an input point is dropped. The
  recorder writes the releases, so that the replay doesn't keep Ctrl
  held after Ctrl+F12. In deterministic mode the recorded run let go
  between input points and the replay does at the next one, a key a
  point, so the replay is exact up to there and close after it. A
  recording across a state load or a rewind doesn't replay: the script
  has no load.
- **Without `--deterministic`** the input goes to the machine at once,
  as it does without the recorder, and the waits are the emulated time
  between events. A replay in deterministic mode comes close, but its
  input lands on input points, up to 10 ms from where it was, and the
  host's timing that the recorded run had isn't there to repeat.
- **What isn't recorded:** the VR headset's controllers and keyboard,
  game controllers, and the mouse's wheel.
- **Editing a recording:** replace a run of input and the `wait` before
  it with a wait for what the person waited for (`wait_text`,
  `wait_frame`, `wait_address`), so that the script keeps working when
  the emulator's timing changes. Learn the values at a stop of a replay.

## 4. Recipes

### A program crashes, hangs, or prints garbage

```sh
curl -s $J -XPOST -d '{"enabled":true,"clear":true}' $H/api/trace
# ...reproduce the problem...
curl -s "$H/api/trace?last_n=200&no_bios=true"
curl -s "$H/api/log?limit=50&format=text"
```

- **Start the trace first.** It only records while enabled; it does not
  look back in time.
- **Trace a stretch of instructions:** `POST /api/trace {"count":5000}`
  records the next 5000 instructions and stops, so the ring keeps what
  came right after a breakpoint instead of being overwritten.
  `/api/status` shows the instructions still to record as `remaining`, and
  `{"count":0}` stops the trace at once. An open `/ws/trace` stream keeps
  the ring recording past the count.
- **Read a long trace in pages:** `GET /api/trace?since=0&limit=2000&format=json`
  gives the entries after cursor 0, oldest first, and `next`, the cursor
  for the following page (text replies have it in the `x-trace-next`
  header). `dropped` counts entries after the cursor that were
  overwritten before they were read. `/api/trace` without `since` has a
  `next` too, which pages from there on.
- **Reading the trace.** Each line is: instruction count, milliseconds since
  start, `CS:IP`, bytes, disassembly, and the registers *before* the
  instruction ran. `HLE INT 21h (AX=4C00)` marks a BIOS/DOS service call
  handled by the emulator. `AX` tells you which function was called.
  `HLE service 08h` marks one of the emulator's own ROM services, here the
  BIOS timer handler counting the tick. `HLE far service` lines are the
  Plug and Play BIOS's and APM's entry points, `HLE DPMI` lines the DPMI
  host's. `/api/disasm` names them the same.
- **Filters:**
  - `no_bios=true` hides real-mode and virtual-8086 code running in the
    BIOS segment F000, but keeps the `HLE` lines. Protected-mode code is
    never hidden, as its CS is a selector.
  - `cs=1000` keeps only one code segment.
  - `last_ms=500`, or `from_ms`/`to_ms`, select a time window.
  - `last_n=50000` gets the newest 50000 entries, or `limit` of them if
    `limit` is smaller. Without `last_n` a reply holds up to `limit`
    entries, 10000 unless given. When `limit` leaves out matching entries,
    the reply says `"truncated": true` (the `x-trace-truncated` header in
    text replies); with `since` it means the page stopped before the newest
    entry. A full ring of 1,000,000 entries is up to about 230 MB as text
    and 430 MB as JSON.
- **Which code ran, without the trace:** `POST /api/coverage
  {"enabled":true,"clear":true}` records each instruction that runs, by
  linear address (CS base + EIP), with its length and how often it
  started, until `{"enabled":false}` (`features` has `coverage`). `GET
  /api/coverage` gives them as `entries` (`{lin, len, hits}`), or with
  `format=ranges` as runs of the bytes they cover, which is far less
  than paging the whole trace: a tight loop of 3 million instructions is
  two entries. `seg=1000` keeps the 64 KB at real-mode segment 1000h,
  whatever CS ran them, and adds each one's `cs_ip`; `lin=85000-8FFFF`
  keeps a range of linear addresses: the entries that start in it, or
  with `format=ranges` the bytes in it that ran, those of an instruction
  that starts before it and runs into it too. A reply holds at most
  `limit` (100000, at most 1000000) entries or ranges; with more,
  `truncated` is true and `next` is the address to pass as `from` for
  the rest. `DELETE /api/coverage` stops and clears it. In
  deterministic mode it is turned on or off only while paused (409), as
  the capture is.
  - Like the trace, it runs the machine on the interpreter, so a program
    runs slower while it is on.
  - Entries are by linear address alone, so Windows processes with code
    at the same addresses are merged: a launcher and the game it starts
    are often both at 00400000h. `{"enabled":true,"cr3":"1234000"}`
    records only while CR3 holds that page directory, as `/api/capture`'s
    `cr3` does (`system.cr3` in `GET /api/registers` while the process
    runs). Each `"enabled":true` sets the filter again, so one without
    `cr3` records every process from then on.
  - `hits` counts each start of an instruction, so a restart counts too:
    after a fault (a page fault the system handles), a service that
    waits (a key through INT 16h or 21h runs its trap again, so one call
    can be thousands of hits), and a long REP string instruction on video
    memory stopped at a timer deadline.
  - An address keeps the length of the first instruction that ran there.
    One whose bytes go on in a page that isn't present yet is `len` 1
    until it runs again once the page is in.
  - Each 4 KB page that code ran on takes 36 KB (`pages` counts them), up
    to 4096 pages (about 150 MB). Past those, `full` is true and code on
    new pages isn't recorded: `skipped` counts the instructions run
    there.
- **Log markers to look for:**
  - `[TRIPWIRE]`: execution jumped into the interrupt table, almost always
    through a corrupted far pointer. The emulator then reloads the shell.
  - `[Unhandled IO Write]`: a port write for a device the emulator doesn't
    model.
  - `[BIOS] Unhandled INT xx AH=yy`: a BIOS function the emulator doesn't
    implement.
  - `[DOS] ...`: file operations and program loading. `Couldn't create`,
    `Couldn't open` and the like, from `[W32]` too, have the full path, the
    error and the reason where it is known (`src/file_trouble.rs`).
  - `[HINT] ...`: the hint shown to the player when a program that couldn't
    write a file then gives up.
  - Filter with `?grep=Unhandled` or `?grep=TRIPWIRE`.

### Stop a program at a specific point

To stop at a program's first instruction, start it with `run` instead of
typing it:

```sh
curl -s $J -XPOST -d '{"command":"GAME.EXE /nosound","stop_at_entry":true}' $H/api/control/run
```

It runs the command line at the DOS prompt as if typed, and replies once
the machine is paused at the entry point of the program it started, with
`"reason":"program_start"`, the registers and
`"program":{"name","entry","psp"}`. Nothing of the program has run yet, so
breakpoints set now catch its startup code. Without `stop_at_entry` it
replies as soon as the program started. A command line that starts no
program (a typo, a built-in command such as `DIR`) gets HTTP 422 once the
prompt is back, and `run` while a program runs, a batch file such as
AUTOEXEC.BAT has lines left, or PAUSE, CHOICE, EDIT or RC waits, gets 409.
So does a `stop_at_entry` run whose program was closed before it reached
its entry point.

- **Queued behind a busy prompt:** `"queue":true` takes the command line
  while the prompt is busy and adds it after the batch lines waiting. The
  shell runs it once those lines have run and the prompt is back, and the
  request waits for its program as before (raise `timeout_ms`, or pass
  `"wait":false` and wait on the operation). Programs the batch lines start
  before it don't count: `stop_at_entry` stops at the entry of the
  program this command line starts. The run's `resumed` entry has
  `"queued":true` when the prompt was busy. Any stop before the line runs
  (a breakpoint, `program_start` stops on every program, a pause) ends the
  run's operation; the line still runs. A line dropped with the batch
  files (Ctrl+C at a batch line, the settings window closing the program)
  gets 422. `reboot_shell` drops the line too, and as a control request
  it supersedes the run.

- **Every program:** `POST /api/breakpoints {"program_start":true}` pauses
  at the entry point of each program DOS starts, a child that a game's
  launcher starts with EXEC too. `{"program_exit":true}` pauses after each
  program ends, with `"reason":"program_exit"` and
  `"exit":{"name","code","resident","aborted"}` (`resident` for a TSR);
  the machine is then back in the parent or the shell. A program the
  emulator ended without an exit of its own (a divide overflow,
  `reboot_shell`, a reboot) has `"aborted":true` and `"code":null`.
  `false` turns either off.
- **How the last program ended:** `/api/status` has `program`, the program
  running (empty at the prompt), and `last_exit`.
- **Whether the setup went wrong:** `/api/status` has `warnings`, the
  log's warning lines since the machine was made (`[CONFIG] Warning:
  ...`, `[DISK] Warning: ...`), the first 100. Check it is empty before
  trusting a run: a configuration line that couldn't be used is told
  there. A drive that can't be set up stops the start instead, with the
  error on stderr. `fixtures/run.py` ends a run on a warning unless
  `--allow-warning` names it.

Otherwise, find out where the program was loaded. The log says so:

```sh
curl -s "$H/api/log?grep=Loaded&format=text"
#   [DOS] Loaded COM file at 1000:0100          (COM file)
#   [DOS] Loaded. Entry CS:IP = 1234:0000        (EXE file)
```

A COM file's code starts at offset 0100 of the segment shown (usually 1000).
Set the breakpoint before triggering the code path, then wait for it:

```sh
curl -s $J -XPOST -d '{"addr":"1000:010B"}' $H/api/breakpoints
S=$(curl -s $H/api/status | jq .seq)            # the journal's last entry
curl -s $J -XPOST -d '{"key":"q"}' "$H/api/input/key?wait=false"
curl -s "$H/api/control/wait?after=$S&timeout_ms=10000"   # the first stop after it, with the registers
curl -s "$H/api/disasm?count=10"                 # "=>" marks CS:IP, "*" marks breakpoints
curl -s "$H/api/memory?addr=DS:SI&len=64"
curl -s $J -XPOST -d '{"count":5}' $H/api/control/step
curl -s -XDELETE $H/api/breakpoints              # remove all breakpoints
curl -s -XPOST $H/api/control/resume
```

- **Why `wait=false`:** use it for input that should trigger a breakpoint.
  Otherwise the input call can block until it times out, because the
  emulator stops at the breakpoint before all of the input is delivered.
- **Why `after=`:** `/api/control/wait` without it answers with the stop
  the machine is in, or the next one, so a stop that came before the wait
  arrived is missed while the machine runs on. With `after=S` it answers
  with the first stop after journal entry S, at once if there is one. See
  "The journal" below.
- **A breakpoint for one stop:** `{"addr":"1000:010B","once":true}` goes
  once it stops the machine. The stop has `"breakpoint"` and `"once":true`.
- **What a breakpoint costs:** where the recompiler runs the program, it
  stays on, and leaves the instructions at the breakpoint's offset in their
  4 KB page to the interpreter. A program that doesn't come to one runs at
  nearly its usual speed; a busy loop with an instruction at that offset, in
  any page, runs slower. The same goes for a run to an address and for
  overrides. Stepping, the trace, watchpoints, breaks on exceptions or
  program starts and the like still run everything on the interpreter.
  Where the interpreter runs the program (`core=normal`, or a host without
  the recompiler), a breakpoint slows every instruction down, about twofold
  in a tight loop.
- **Run to an address:** `POST /api/control/resume {"until":"1000:0120"}`
  runs to that address once, without adding a permanent breakpoint.
- **Step over:** `POST /api/control/step_over` runs a `CALL`, `INT`, `LOOP`
  or `REP` string instruction through to the instruction after it, and
  steps any other instruction. It replies when the machine stops there; a
  call that never returns times the request out (504, with the `op` to go
  on waiting on) and leaves the machine running.
- **Stepping and interrupts:** a hardware interrupt that is due is taken
  before the next instruction. A step can then run the emulator's handler
  (an `FE 38` trap, which returns at once) and report the same CS:IP.
- **Watchpoints:** `POST /api/watchpoints {"addr":"DS:0100","len":2}`
  pauses right after an instruction changes those 1, 2 or 4 bytes. The
  `paused` reply and event carry `"reason":"watchpoint"` and
  `"watch":{"addr","len","old","new"}`. `GET` lists them with their values;
  `DELETE ?addr=` removes one, `DELETE` without it removes all. They are
  kept as breakpoints are (see [Addresses](#5-addresses)), and they slow
  the machine down to the interpreter while any is set.
- **If a wait times out,** the breakpoint wasn't hit. Check
  `/api/breakpoints` and `/api/status`, and whether the program was loaded
  at a different segment.

### The journal: what happened, in order

The debug server keeps a numbered record of what the machine and the
debugger did: every stop, resume, program start and end, input delivered,
memory and register write, breakpoint change, mount, save and load, speed
change and the shutdown. A script, a test harness or an agent reads it to
tie a stop to the request that caused it, to catch stops that came before
it asked, and to go on after a dropped connection.

```sh
curl -s "$H/api/journal?after=0&limit=50"
curl -s "$H/api/journal?after=$S&type=paused&wait=30000"   # long poll for the next stop
```

- **Entries** have `seq` (1, 2, 3 ... with no gaps), `type`, `t_ms` (host
  time since start), `icount`, `emu_ns` (emulated time), `cause` (the
  request that did it, null for the machine or the window), `request_id`
  (that request's `X-Request-Id`) and `op` (the control request under way),
  then their own fields. A `paused` entry has what the stop's reply has:
  `reason`, `registers`, `cs_ip`, `breakpoint`, `watch`, `program`, `exit`
  and so on. `/api` lists the types.
- **Requests have numbers.** Every response has `X-Debug-Req`, and JSON
  object bodies `"req"`. Send `X-Request-Id: <your label>` (up to 128
  printable ASCII characters) to find your requests' entries by it. Answers
  from the machine have `state_seq` (the last entry that changed the
  machine), `stop_seq` (the stop it is in, or null), and, when the request
  appended entries, `seq`.
- **Operations.** `resume`, `step`, `step_over`, `run`, `reboot`,
  `reboot_shell` and input requests start an operation named by the
  request's number (`"op"` in the reply). `GET /api/ops/N?wait=30000` tells
  how it ended: `stopped` (with the stop), `done` (input delivered, or a
  `run` whose program started), `failed`, `superseded` (another control
  request took over, `superseded_by`; a superseded `run` no longer stops
  at its program's entry) or `cancelled`. `step`, `step_over`
  and `run` wait for their operation, unless the body has `"wait":false`
  (then 202 with `op`). `GET /api/control/wait?op=N` waits for one too.
  The latest 1024 ended operations are kept, an older one reads as 410;
  one still pending is kept until it ends. With 1024 input requests still
  being typed, the next is refused with 429.
- **Who stopped it:** a stop by `POST /api/control/pause` has `by`, the
  pause's number, so a client whose resume another client ended can tell.
- **Change only what you read.** `If-State-Seq: N` on a request (or
  `"if_state_seq":N` in a `/ws/input` message) carries it out only while
  the machine is still paused in the state of entry N: no entry since then
  changed it, no operation is under way, no input is being typed, the
  settings window is closed and Alt+F11 isn't rewinding. Otherwise the reply is 409 with
  `"precondition":"state"`. Read with `GET /api/memory` (its
  `X-Debug-State-Seq` header, in every format, or `state_seq` in the body
  with `format=json` or `format=base64`), then write with `If-State-Seq`;
  the write's reply has the new `state_seq` for the next one. Every refused precondition
  (deterministic mode's `paused`, strict match's `quiescent`, `state`) has
  the same body: `error`, `precondition`, `paused`, `stop_seq`,
  `state_seq`, `pending_ops`, `input_queued` and `settings_window`.
- **Streams that go on.** `ws://$H/ws/events?after=S` sends the entries
  after S, then new ones as they come, with no gap and no repeat; reconnect
  with the last `seq` seen. Log lines and video mode changes come too
  unless `volatile=false` (`log_after=N` replays the log lines after line
  N). If entries after S were dropped from the ring (it keeps 4096), the
  first message is `{"type":"gone","first":F}`, and `/api/journal` answers
  410 unless `allow_gap=true`. So does `GET /api/control/wait?after=S`,
  whose stop may be among them. An `after` past the last entry is a 400
  with `last` and `instance`: it is a cursor from another instance.
- **Headers once.** `X-Request-Id` or `If-State-Seq` sent twice is a 400.
  `If-State-Seq` on a request the server answers itself (the journal,
  `/api/ops`, `/api/log`, `/api/version`, waits with `after` or `op`, the
  page and the streams) is a 400 too.
- **Log lines** in `/api/log` have `n` (their number; `after_n=N&wait=MS`
  pages and long-polls from there), `at` (the journal's last entry then)
  and `cause`. The log starts with the lines written at start-up before
  the server started (the renderer's `[DISPLAY]` line, the
  configuration's warnings), with `at` 0 and the times they were written.
- **Instance:** `/api/version` has `instance`, which is new at every
  start. A journal from another instance numbers its entries anew.
- **Build:** `/api/version` and the journal's `started` entry have
  `build: {"commit", "commit_short", "dirty"}`: the git commit the program
  was built from, and `dirty: true` when a tracked file differed from it.
  `version` stays the same between releases, so record `build` to tell
  which source a session ran. A build from a source archive (`git
  archive`, GitHub's source downloads) has the commit the archive was
  made from, and `dirty` is null, since nothing shows whether a file was
  changed. All three are null when the program was built from a copied
  tree or without git. `rust-dos --version` prints the same commit.
- **Quit:** `POST /api/control/quit` turns the emulator off. The journal
  ends with `shutdown`, which long polls and streams get before the
  connection closes, and the process exits with code 0.
- **Quit with the script:** `--exit-with-parent` turns the emulator off
  when the process that started it ends, and `--exit-with-parent PID`
  when that process does, so a script that dies before it sends the quit
  leaves no emulator behind. It shuts down as the quit does, but the
  `shutdown` entry has `"reason": "parent"`, a `[EXIT]` line in the log
  names the process, and the exit code is 4. rust-dos takes a handle on
  the process at start (a process handle on Windows, a pidfd on Linux, a
  kqueue event on macOS), so another process that gets the ID later
  doesn't keep it running; other Unix systems, and Linux before 5.3 or
  in a container whose seccomp filter refuses `pidfd_open`, look at the
  process every three seconds instead, so they quit up to three seconds
  after it ends. A process that has ended already ends rust-dos at once,
  with the same code. A PID rust-dos may not watch is an error at start,
  and so is the option with `--relay`.

### Inspect or patch state

- **Registers:** `GET /api/registers`, or
  `PUT /api/registers {"ax":"1234","flags":"0246"}`. Strings are hex; JSON
  numbers are decimal.
- **FPU, MMX and SSE registers:** `GET /api/registers/fpu` has the x87
  `control`, `status` and `tag` words, `top`, and `st`: ST(0) to ST(7),
  each with the physical register it is (`reg`), its `tag` (`valid`,
  `zero`, `special` or `empty`), its 80 `bits` and its `value` as a
  double (null for a NaN, an infinity or a number beyond a double's range,
  the nearest denormal double or 0 for one below a double's normal
  range). With MMX it adds `mm`, MM0 to MM7 as 16 hex digits (the low 64
  bits of physical registers 0 to 7, whatever the stack top); with SSE,
  `xmm` (each register's `bits` and its four singles, `ps`, low lane
  first, null for a NaN or an infinity) and `mxcsr`. MMX and SSE are
  read only. `PUT /api/registers/fpu` changes the x87 FPU, in this
  order: `control`, `status` (the whole word, with the stack top in bits
  11 to 13, as FLDENV loads it), `tag` (11 marks a register empty, any
  other value valid), `top`, `"pop":N`, `"push":[v,...]` (the last
  pushed is ST(0)) and `"st":{"1":v}`. A value `v` is 20 hex digits, the
  register's 80 bits, or a JSON number, taken as a double. The reply is
  what `GET` gives.
- **Memory:**
  - Read with `GET /api/memory?addr=B800:0000&len=160`. `format` picks the
    reply: `hex` (the default) is a text dump in DEBUG's layout, `json` is
    `{"addr","len","hex":"41 1F ..."}` with the bytes in the form `PUT`
    takes, `base64` is `{"addr","len","base64"}`, and `raw` is the bytes as
    `application/octet-stream`. The JSON formats have `state_seq` in the
    body; every format has it in the `X-Debug-State-Seq` header, which is
    what `If-State-Seq` on the next write wants. Their `addr` is the linear
    address (physical only when the request gave a bare address), and a
    bare address in `PUT` is physical, so with paging on write back to the
    `addr` the read was given, not the one in the reply.
  - Write with `PUT /api/memory {"addr":"1000:0200","hex":"90 90"}`. Writes
    also invalidate the decoded-instruction cache, so patching code works.
    The reply has the bytes the write replaced (`old`) and what reads back
    (`new`), which can differ from the data in VGA memory, the first
    byte's physical address (`addr`) and, for an address that isn't
    physical, its linear one (`linear`).
  - A write is made whole or not at all: when a byte of it is on a page
    that isn't mapped, or past the end of memory, the reply is HTTP 400
    and nothing is written. Read-only pages and the ROMs are written.
  - Reads, writes and the disassembly find every byte in the same place,
    so what was written reads back. Under the built-in Windows that
    includes the committed pages of a program that have no physical page:
    those in its page file (see
    [Win32 programs](#win32-programs-the-built-in-windows)), which are
    read and written there, and pages made PAGE_NOACCESS. A page in the
    page file stays there, with its protection, and comes in when the
    program touches it: the debugger's reads and writes bring no page in
    and send none out. A write that reached the page file has
    `"page_file":true`, and `addr` is null when its first byte did.
  - Write only if the memory holds what you expect with `"expect"`:
    `PUT /api/memory {"addr":"DS:0200","hex":"21 43","expect":"CD AB"}`.
    When the bytes there differ, nothing is written and the reply is HTTP
    409 with `found` (the bytes there) and `expected`. The check and the write run between two
    instructions, so the program can't change the bytes in between, paused
    or not. `expect`, `old` and `new` are what `GET /api/memory` reads. In
    the planar VGA modes (A000 outside mode 13h) that read sees one plane
    through the VGA's read mode, while the write goes through its write
    logic as a CPU write does (write mode, Map Mask, Bit Mask), so a match
    says nothing about the other planes.
- **Interrupt vectors:** `GET /api/ivt`. `hle:true` means the vector still
  points at the emulator's built-in handler, so a program has not hooked it.
- **Disassembly as data:** `GET /api/disasm?format=json` has, next to the
  text `lines`, `rows` of `{label, phys, lin, bytes, asm, len, current,
  breakpoint}`. `lin` is the row's linear address, null in a listing
  asked for by a physical address.
- **Disassembly's code size:** an address with a selector decodes as its
  segment's code, 16 or 32-bit. A `lin:` or `phys:` address has no
  segment, so it decodes like the code running now: 32-bit under the
  built-in Windows or a 32-bit DOS extender, where the `[W32]` log lines
  give linear addresses. `&bits=16` or `&bits=32` says the size instead.

### Run a function outside the guest (overrides)

A tool that translates a program's functions into code of its own can
test a translation in the running program: the machine stops at the
function's entry, the tool computes what the function does from the
machine's state, and the emulator applies that and goes on at the return
address. Nothing of the guest's function runs. `/api/overrides` arms
such entries:

```sh
curl -s $J -XPOST -d '{"addr":"1A2B:0006","ret":"far","code":"B8 FD 43","name":"rand"}' $H/api/overrides
```

- **The entry** is kept as a breakpoint is (see [Addresses](#5-addresses)):
  by physical address, or on a page of a Win32 program's own memory by
  linear address in its address space. `code` arms it only while the
  entry holds those bytes, for an address that overlays or the next
  program loaded there reuse. `ret` is how the function returns: `near`
  (RET, the default), `far` (RETF) or `none` (the answer sets CS:EIP
  itself), and `pop` the bytes of arguments it pops (RET n). The return
  address is as wide as the code's operand size. `GET` lists them with
  their `hits`, `completed` and `originals`, the answers still `waiting`
  and the `calls` back under way; `DELETE ?addr=` disarms one, `DELETE`
  all.
- **The stop.** At the entry, before its instruction, the machine pauses
  with `"reason":"override"`, `"override":{"addr","name","ret","pop",
  "depth"}` and `clock`, the clock's instruction count (see "Time"
  below). `depth` is the number of calls back under way. A breakpoint at
  the same entry doesn't stop the machine again: the override's stop is
  that stop. An input script's `wait_address` for the entry catches the
  machine as it gets there, before this stop, and the wait ends at the
  next input point, as any does (see [Scripts that wait for the
  machine](#scripts-that-wait-for-the-machine)): with `--deterministic`,
  after the machine goes on. An entry capture (`/api/capture`) records
  the entry only when the guest's code runs there: a call that runs the
  original is recorded as the machine goes on from the stop, and one the
  client answers isn't recorded.
- **The answer,** `POST /api/overrides/complete`, applies the function's
  effect as one change: `memory` (a list of `{"addr","hex"}` or
  `{"addr","base64"}`, as `PUT /api/memory` takes them), `registers`
  (as `PUT /api/registers`, but a segment register is loaded as MOV
  loads it in the mode the machine is in), `fpu` (as
  `PUT /api/registers/fpu`, so a function that returns in ST(0) pushes
  it), then the return: the return address is popped from SS:ESP as the
  registers left it, then `pop` bytes. `ret` and `pop` in the answer
  override the armed ones for this call; with `"ret":"none"` the
  registers carry `eip` (or `ip`), and `cs` for another segment, loaded
  as a far jump. A far return is checked as RETF checks it, and a far
  jump goes only to a code segment, not through a gate or to a task; in
  protected mode both stay at the current privilege level. If any part
  fails (an unmapped write, a selector that faults, a return address on
  an unmapped page) nothing is changed and the reply is 400. The writes
  don't trigger watchpoints, as the debugger's never do. The machine then
  resumes, as a `complete` operation, and an override or a breakpoint at
  the return address stops it there; `"wait":true` replies with the next
  stop, as `step` does, and `"resume":false` leaves it paused at the
  return address. The journal has `override_completed` with the writes,
  the registers and `returned_to`.
- **The original.** `{"original":true}` runs the guest's code at this
  call: the machine resumes past the entry's override, as from a
  breakpoint. A tool can answer some calls and not others. A plain
  `resume`, `step` or `step_over` from the stop does the same.
- **Calling the guest back.** A translated function calls others that
  still run as guest code. From any stop, `POST /api/overrides/call`
  `{"addr":"1FC3:31E4","far":true,"args":[4660,0,"43FD",3]}` loads
  `registers` (as the answer does; not CS or the instruction pointer),
  pushes `args` (numbers or hex strings, each as wide as the target
  code's operand size, or `bits`) last to first, so the first is next to
  the return address as in a C call, then the return address: CS:EIP
  where the machine stopped (and CS before it for a far call). It runs
  the function and stops when the machine is back at that address with
  the stack above the return address it pushed:
  `"reason":"call_return"`, `"call":{"id","depth"}`, ESP put back to
  what it was before the arguments were pushed (the arguments go, as a C
  caller drops them), and the function's registers otherwise. A near
  call goes to an address in the code segment it is made from (an
  offset, `CS:OFF` or `lin:`), within its limit. With 16-bit pushes an
  argument or a return offset above FFFFh is refused. An override or a
  breakpoint at the target stops the machine there. The request waits as
  `step` does and answers with the first stop: the return, or a stop
  before it.
- **Nesting.** Overrides fire inside a call back, with `depth` one more,
  and a call can be made from their stops, to any depth. The answer to
  an override is taken only where it stopped, with every call back made
  since returned (409 otherwise); a call back returns only to the stop it
  was made from, innermost first. A function that leaves by another way
  (longjmp, an exception) leaves its call waiting for good; a load or a
  reboot forgets the calls and the answers waiting.
- **Time.** While the machine waits for an answer it is paused: emulated
  time doesn't advance, and with `--deterministic` nothing runs. The
  answer runs none of the function's instructions, so emulated time
  would come out behind the original's by the function's own time:
  `"charge":N` lets N clock counts pass at the return, counted as
  stalled rather than run (`/api/status` → `activity.clock` is the
  clock, and the difference of two readings around the original
  function, without interrupts inside it, is its charge). A hardware
  interrupt is never taken in the middle of an answer: one that came due
  during the function's time is taken at the return address, before its
  first instruction, as one that comes due during a stop. The answer
  doesn't change the instruction count (`icount`).
- **Cost.** While a call back is under way the machine runs on the
  interpreter with the per-instruction hook. An armed override costs what a
  breakpoint does (see [Stop a program at a specific
  point](#stop-a-program-at-a-specific-point)). With none, nothing is
  looked at. A paused machine takes requests once a frame, so each request
  of a handler costs about a frame of wall time (about 20 ms on Windows): a
  function called thousands of times a second is slow to run this way.

A handler is a loop over the stops. This one, in Python, answers
Microsoft C's `rand()` (seed in DS:5C38, `seed = seed * 343FDh +
269EC3h`, the result the seed's high word with bit 15 clear) and has the
guest's own long multiply, `__aFlmul`, do the multiply:

```python
import json, urllib.request

H = "http://127.0.0.1:8086"

def api(method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    r = urllib.request.Request(H + path, data, method=method,
                               headers={"content-type": "application/json"})
    with urllib.request.urlopen(r, timeout=600) as resp:
        return json.load(resp)

def seed_at(ds):
    hex_bytes = api("GET", f"/api/memory?addr={ds}:5C38&len=4&format=json")["hex"]
    return int.from_bytes(bytes.fromhex(hex_bytes.replace(" ", "")), "little")

def answer(stop):
    """Answer an override's stop; returns the next stop."""
    if stop["override"]["name"] != "rand":
        return api("POST", "/api/overrides/complete", {"original": True, "wait": True})
    ds = stop["registers"]["ds"]
    seed = seed_at(ds)
    back = api("POST", "/api/overrides/call", {
        "addr": LMUL, "far": True, "args": [seed & 0xFFFF, seed >> 16, 0x43FD, 3]})
    while back["reason"] == "override":   # an override inside the call
        back = answer(back)
    product = int(back["registers"]["dx"], 16) << 16 | int(back["registers"]["ax"], 16)
    seed = (product + 0x269EC3) & 0xFFFFFFFF
    return api("POST", "/api/overrides/complete", {
        "memory": [{"addr": f"{ds}:5C38", "hex": seed.to_bytes(4, "little").hex(" ")}],
        "registers": {"ax": (seed >> 16) & 0x7FFF, "dx": seed >> 16},
        "charge": 14,      # rand's own 14 instructions
        "wait": True})

api("POST", "/api/overrides", {"addr": RAND, "ret": "far", "code": "B8 FD 43 BA 03 00", "name": "rand"})
op = api("POST", "/api/control/resume", {"until_ms": 60000})["op"]
stop = api("GET", f"/api/control/wait?op={op}&timeout_ms=600000")
while stop["reason"] == "override":
    stop = answer(stop)
```

`RAND` and `LMUL` are the functions' addresses in the running program
(for a DOS program, its load segment, the PSP's segment plus 10h, plus
the segment in the file). A `while` that sees another stop (a
breakpoint, `time`) is where the handler hands the machine back to the
rest of the script.

To check a translation, run the program with `--deterministic` and the
same `--cycles` with and without the override to the same `until_ms`,
and compare the memory and registers. The answer above leaves out what a
faithful one also sets: the flags `AND AH,7Fh` leaves, BX and CX as
`__aFlmul` leaves them, and the bytes below SP that rand's pushes and
calls leave (stale, but a later read of uninitialised stack sees them).
With those set, and `charge` the instructions the original runs, the
whole state matches. Without the right `charge` the timer interrupts land
at other points of the program and the runs drift apart.
### Dump the address space, or capture function entries

These are for a tool that replays guest functions in another CPU
emulator from the machine's state at their entry, and compares them with
a translated version. Both write files, so they take a folder on the
host (`dir`, made if it isn't there), and both are in `features`
(`address_space_dump`, `entry_capture`).

**A dump** of the running address space:

```sh
curl -s $J -XPOST -d '{"dir":"D:/work/dump","name":"at-entry"}' $H/api/memory/dump
```

It writes `at-entry.bin`, every page the address space maps, and
`at-entry.json`, its index. With paging on, the pages are those the page
tables of CR3 map (4 KB and 4 MB pages). With paging off, linear memory is
physical memory: every page of RAM, at least the first megabyte, through
the A20 gate. Pages of RAM are copied as they are; the others (video
memory, the ROMs, a card's window) are read as `GET /api/memory` reads
them, without side effects. `"ranges":["400000-4FFFFF","B8000"]` (linear,
hex, end included) keeps only the pages that overlap them. The machine
needn't be paused: the dump is taken between two instructions. The reply
has the files' paths and the `ranges`, `pages` and `bytes` written.

The index is JSON:

- `format` (`"rust-dos address space"`), `version` (1), `blob` (the
  `.bin` file's name), `icount` and `emu_ns` (as `/api/status` has them),
  `paging`, `ranges_kept` (the ranges asked for).
- `registers`: `eax` to `edi`, `eip`, `eflags`; `segments` (`es`, `cs`,
  `ss`, `ds`, `fs`, `gs`), `ldtr` and `tr`, each `{selector, base, limit,
  attr}`, where `attr` is the descriptor's access byte in bits 0-7 and its
  flags (AVL, D/B, G) in bits 12-15 and `limit` is in bytes; `gdtr` and
  `idtr` as `{base, limit}`; `cr0`, `cr2`, `cr3`, `cr4`, `cpl`, `a20`;
  `fpu` with the `control`, `status` and `tag` words and `regs`, the
  physical registers R0-R7 as 20 hex digits (their 80 bits; MM0-MM7 are
  their low 64), and `mxcsr` and `xmm` (32 hex digits each). All are JSON
  numbers but `regs` and `xmm`.
- `ranges`: runs of pages, lowest linear address first, each `{lin, len,
  phys, flags, offset}`: the linear address, the length in bytes, the
  physical address of the first byte, the flags, and where the bytes are
  in the blob. A run's pages follow each other in linear and in physical
  memory and have the same flags. `flags`: 1 present (always), 2
  writable, 4 user, 8 a 4 MB page, 16 not RAM. Writable and user are what
  the directory and the table entry allow together.

**An entry capture** records the machine at each entry to the functions
it is given, without stopping it:

```sh
curl -s $J -XPOST -d '{"dir":"D:/work/cap","cr3":"00A3C000",
  "entries":["401000",{"addr":"40A2F0","max":20},"lin:4113C0"],
  "max_per_entry":1000,"max_total":1000000,"stack_bytes":256}' $H/api/capture
curl -s $H/api/capture        # armed, captures, entries_hit, bytes, stopped
curl -s -XDELETE $H/api/capture
```

- `entries` are linear addresses in hex (`lin:` may precede one), or
  SEG:OFF addresses, which the machine's mode at arming resolves. An
  entry is taken when the instruction at that linear address is about to
  run (CS base plus EIP), and with `cr3` only while CR3 names that page
  directory. `max_per_entry` (default 1000) limits the captures at each
  entry, or an entry's own `max`; `max_total` (default 1,000,000, at
  most 4,294,967,295) all of them. Once every entry reached its limit, or
  the total did, it stops recording and writes its last file at the next
  frame. An instruction at an entry that faults and runs again after the
  handler, as a push onto a stack page the system commits on its first
  touch does, is taken each time it is about to run: the records are
  then the same call, the later one with what the handler changed.
- `stack_bytes` (default 256, at most 65536): the bytes from SS:ESP each
  record copies, or from SS:SP on a 16-bit stack, whose offsets wrap at
  64 KB. `ranges` limits the memory it follows, as a dump's does.
- Arming writes a dump of the address space, `base.json` and `base.bin`,
  and the reply has it as `base`. Each capture then appends a record to
  `captures.bin`. `DELETE` ends it, and writes `capture.json`: the plan,
  `captures`, `stopped` (`disarmed`, `max_per_entry`, `max_total`,
  `state_loaded`, `shutdown`, or `error: ...` when a file couldn't be
  written) and each entry's `hits`. `GET` after the end has the last
  capture's status in `last`.
- While a capture is armed, the machine runs every instruction on the
  interpreter, which is slower than the recompiler. Nothing changes when
  none is armed.
- In deterministic mode it is armed and disarmed only while the machine
  is paused (409 otherwise), so that two runs of the same plan write the
  same bytes. A save state's load ends the recording (`state_loaded`):
  the loaded machine isn't the one the base describes.
- A breakpoint at an entry stops the machine before the capture there is
  made, and the capture is made as the machine goes on, so a record and
  what `GET /api/memory` reads at that stop agree. An override's stop
  at an entry is the same, but a call the client answers runs none of
  the guest's code there and isn't recorded (see
  [overrides](#run-a-function-outside-the-guest-overrides)).

`captures.bin` starts with `RDCAPT01`, the version (1) and the size of a
record's registers (392), as 32-bit numbers. Then come the records,
little-endian, each:

| Bytes | Field |
| --- | --- |
| 4 | the record's size, after this field |
| 4 | the capture's number, from 0 |
| 4 | the entry's linear address |
| 4 | the captures made at that entry before this one |
| 8 | `icount`: instructions run before this one |
| 8 | `emu_ns`: emulated time |
| 392 | the registers |
| 4 + n | the stack's length and bytes, from SS:ESP |
| 4 + 12 m | mapping changes: m times linear address, physical address, flags |
| 4 + runs | memory runs: a count, then linear address, length and bytes |

The registers: EAX, ECX, EDX, EBX, ESP, EBP, ESI, EDI, EIP and EFLAGS (4
bytes each); ES, CS, SS, DS, FS, GS, LDTR and TR (12 bytes each: the
selector and `attr`, 2 bytes each, then base and limit); GDTR and IDTR
(the base, a 2-byte limit and 2 zero bytes); CR0, CR2, CR3, CR4; CPL, the
A20 gate (1 open) and 2 zero bytes; the FPU's control, status and tag
words and 2 zero bytes; R0-R7, 10 bytes each; MXCSR; XMM0-XMM7, 16 bytes
each.

To get the address space at capture N, start from the base and apply
records 0 to N in order. A mapping change with flags 0 unmaps the linear
page; any other maps it anew, and a run of the whole page follows. Then
write each run's bytes at its linear address. Runs cover the 64-byte
blocks of RAM written since the record before, at every linear address
that maps them, and the pages mapped anew, lowest address first. The
mapping is read again only where the directory or a table was written,
and wholly when CR3, paging, CR4.PSE or the A20 gate changed; a change to
an entry's accessed or dirty bit, or to the bits of an entry that isn't
present, maps nothing anew. Pages that aren't RAM are in the base or in a
page mapped anew, and aren't followed after that.

### Switch to another program directory, or mount more drives

`PUT /api/drive/C {"path":"/abs/path"}` remounts C: without restarting.
With `"overlay":"/abs/up"` the folder stays as it is, and what DOS
changes on the drive goes to `/abs/up`, as `MOUNT`'s `-overlay` does;
`GET /api/drive` shows the drive's `overlay`.
Files open on C: are closed and its current directory resets to `C:\`. Do
this at the shell prompt, not while a program is running.

The same call mounts other drives. Add `"type"` (`floppy`, `hdd` or `cdrom`),
`"label"` or `"read_only":true`, for example
`PUT /api/drive/D {"path":"/abs/cd","type":"cdrom","label":"GAMECD"}`.
A path to a disk or CD image (`.img`, `.ima`, `.vfd`, `.flp`, `.dsk`, `.cue`,
`.iso`, `.bin`) mounts the image, as a floppy, hard disk or CD-ROM drive by
what it holds unless `"type"` says; `GET /api/drive` then shows
`"image":true` and the image's path. `"images":["/abs/disk2.img"]` adds
more images to the drive, and `POST /api/drive/swap` puts the next one in
every drive that has several, as Ctrl+F4 does for lists (`images` and
`image_index` in `GET /api/drive` show which). A: and B: are always
floppies, whatever `"type"` says, and refuse CD images.
`DELETE /api/drive/D` unmounts a drive, and `GET /api/drive` lists them.
At the DOS prompt, the `MOUNT` and `IMGMOUNT` commands do the same.

`/api/drive/swap` runs when the request comes, which in deterministic
mode is the pause the client sent it in. To change discs at a point of
a script instead, between its keys and waits, put a `swap` event in the
batch: `{"type":"swap"}` puts the next image in every drive with a
list, and `{"type":"swap","drive":"D"}` in that drive alone. It goes in
at an input point, as the events around it do, so a deterministic run
that swaps repeats, and it adds an `images_swapped` journal entry with
the swap's `messages` and its `drive` (null for every drive), whose
`cause` is the batch's request. A drive with no list changes nothing,
and a `drive` that isn't a drive letter or number refuses the whole
batch with 400.

A `swap` changes only drives that have several images: those of a list,
and those that `next_disc` or the player added. `{"type":"next_disc"}`
does what a player's Ctrl+F4 does ("Changing discs" in CONFIGURATION.md):
it finds the other discs of a set, or opens the window that asks for one,
which then takes keys and clicks as the settings window does. The front
end does it at its next look, so it isn't for deterministic runs.

### Save states

`POST /api/state/save {"path":"/abs/before-boss.state"}` saves the whole
machine to a file, and `POST /api/state/load` with the same body goes back
to it. Save before a step that is slow to reach (a menu path, a level) and
load to try it again. The files are the ones the Ctrl+F1 and Ctrl+F2 slots
keep; the slots and the settings window's States page load them as a plain
load does, without a reply to show `differences` in.

A save answers once the file is written or the save has failed, and a load
once the machine is loaded or the load has failed. That takes as long as
the state's size and the host make it. A booted system's disks add to it:
a save also writes their changes, or a copy of a whole disk (an `-inplace`
mount's, for one), and a load in another run puts them back. A
`check_files` save also reads the files on the writable drives, and such a
load those of the drives that the state has a record of. The save or load
request gives up after 10 minutes, with a 504 that says the emulator may
still finish. Wait for the reply before stopping the emulator, and give
your HTTP client a timeout of more than 10 minutes. Meanwhile the
emulator's loop answers nothing else: a request such as `/api/status` gets
a 504 once its own limit passes, 5 s for most. The journal can still be
read. After a save or load request's 504, a `state_saved` (or
`state_loaded`) journal entry whose `cause` is the reply's `req` tells
when it has finished; a save or load that fails adds no entry. A client
that gives up before the reply has no `req`: send an `X-Request-Id`, which
the entry has as `request_id`.

Mounting a drive, `swap` and `sync` wait as long, with the entries
`drive_mounted`, `images_swapped` and `shared_synced`. A mount that fails
adds no entry. `swap` and `sync` add theirs once they run, also when
something failed, so look in the entry's `messages`. A command that is
refused before it runs adds none.

Commands are carried out in the order they come, so a `/api/status` sent
after one of these 504s answers 200 only once the command is over. Try it
again while it gets a 504 itself. If the journal has no entry for the
command after that 200, the command failed or was refused.

There are two kinds of save and load:

- **Plain** (the default) is for trying things by hand. It works while the
  machine runs, keeps the breakpoints so you can load again to hit one,
  and loads a state of other hardware or media, listing what differs.
- **Strict match** (`"strict_match":true` in the body) is for a script that
  goes back to a checkpoint and has to know the machine there is the one
  it saved. The load is refused unless the state's hardware settings and
  media match the running machine's, and it starts the debugger afresh, so
  nothing set before the load stops or types into the restored machine.
  Both work only while paused. With `--deterministic`, a run from a
  strict-match load repeats the run that saved the state (see
  "Deterministic runs").

Neither kind keeps the files on the host. A state records which folders
and images the drives were mounted from, and a load mounts them again,
but not what is in them: what a program wrote since stays written,
except for a booted system's disks (see "Booted systems" below) and a
folder drive's overlay (see "Overlays" below). A strict-match load
checks the paths, that the images are there, and the size and start of
read-only images. For more, ask for `"check_files": true`: a save then
also records what is on the writable drives (each file's size and
SHA-256, and each writable image's SHA-256), and a load with it names
the files that changed since (see "What counts as the same media"). A
strict-match load refuses the state then; put the files back or load
another state.

#### Plain save and load

A plain save or load is carried out at the end of the frame, whether the
machine runs or is paused (in deterministic mode a load waits for a pause,
see "Deterministic runs"). A load puts in the hardware settings the state
was saved with, then the machine, which mounts the drives as the state had
them and unmounts the others; a state of another `memsize` brings its memory
size as well. A booted system's disk comes back from what the state file
keeps beside it. What the state has of a disk, the changes of a delta file
(a hard disk image's, by default; `a.C.rdelta`) or a copy of all of it
(`a.C.img`, from `-inplace`), goes only into the file that the saving run
wrote to, or into a delta file without changes. With another file behind the
drive, or changes over an image that is gone or changed, the load is refused
(see CONFIGURATION.md's "Booting a disk image"). The speed isn't one of the
hardware settings: the machine goes on at the speed it runs at (`--cycles`,
the configuration's, or the last `/api/speed`), whatever the state was saved
at. A fixed speed and `max` keep their rate, and `auto` starts its search
from the state's. In deterministic mode the machine takes the state's speed
instead (see "Deterministic runs"). Breakpoints, watchpoints and `break_on`
stops stay, and keys held down through `/api/input` or the window go up.

When the state's hardware settings, media or deterministic start time
differ from the running machine's, the state is loaded all the same and
the reply lists what was different in `differences`. Here D: was mounted
after the save (paths shortened):

```sh
curl -s $J -XPOST -d '{"path":"/work/a.state"}' $H/api/state/load
```

```json
{
  "loaded": "/work/a.state",
  "format": 1,
  "emulator": "1.6.0",
  "header": {
    "version": "1.6.0",
    "saved": "2026-10-11 02:22:06",
    "game": null,
    "game_name": null,
    "program": "",
    "machine": "",
    "memsize": 16,
    "emulated_ns": 23917375333,
    "media": [
      {"drive": "C", "kind": "hdd", "read_only": false, "folder": "/work/c"}
    ]
  },
  "differences": [
    "drive D: is mounted here (hdd /work/d); the state hasn't it"
  ]
}
```

After the load D: is unmounted, as the state had it.

#### Strict match

A strict-match save or load guarantees:

- **The machine is stopped between two instructions.** Both are refused
  with 409 unless the machine is paused (`POST /api/control/pause`) and no
  step or `run` command is still to stop it. A save is also refused while
  queued input (`/api/input`, typed text) is still being typed, which goes
  on while paused. The refusal has the reason and `"paused"`:

  ```json
  {"error": "can't do a strict-match load: the machine runs; pause it first (POST /api/control/pause)", "paused": false}
  ```

  The other reasons are `a step is pending`, `a run command waits for its
  program` and, for a save, `queued input is still being typed`.

- **The same hardware and media.** A load is refused with 409, and nothing
  is loaded, when the state's hardware settings or media differ from the
  running machine's, or the state has no record of its media (a state saved
  by a rust-dos from before media were recorded). The hardware settings
  compared are those a state brings: `machine`, `cpu`, `memsize`, `ems`,
  `umb`, `dos_high`, `monochrome`, `extra_vesa_modes` and `vesa_memory`, the
  sound cards, the Voodoo and PowerVR cards, a ToadForce's
  `toadforce_identity`, the NE2000 (`ne2000`, `nicbase`, `nicirq`), the
  built-in Windows (`builtin_windows`), and `cycles` in deterministic mode,
  the one mode a load brings it in. A state saved before states recorded the
  NE2000, `builtin_windows` or the two VESA settings loads with the
  machine's, so it isn't compared on them. The VESA settings aren't compared
  either where `machine` takes neither. The deterministic mode counts as
  well: a state saved with `--deterministic` differs from a machine without
  it, and the other way round, and two `--start-time`s differ. The reply
  lists every difference in the words a plain load uses:

  ```json
  {
    "error": "/work/a.state doesn't match this machine; nothing was loaded",
    "loaded": false,
    "unchanged": true,
    "differences": [
      "drive D: is mounted here (hdd /work/d); the state hasn't it"
    ]
  }
  ```

  Mount or unmount the drives, then load again.

- **A fresh debugger.** A load that goes through clears the breakpoints,
  watchpoints, overrides and `break_on` stops, the target of a step-over
  or of `resume {"until":...}`, and queued input, and drops a `resume`'s
  `until_ms` and `until_wait` in deterministic mode. The operations under
  way (a `run` waiting for its program, queued input) are cancelled, and
  requests still waiting on any of it (`/api/control/wait`, input sent
  with `wait`) get 409 with `{"error":"a save state was loaded"}`. The
  journal has `state_loaded`, then `debugger_reset` with what was cleared
  and the operations cancelled, then a `paused` entry with
  `"reason":"load"` and the loaded machine's registers. Keys held down
  through `/api/input` or the window are forgotten without a key-up, so
  the machine keeps the keys and mouse buttons it was saved with. The
  machine stays paused. The reply's `debugger_reset` says what was
  cleared; set the breakpoints you need again before resuming:

  ```sh
  curl -s $J -XPOST -d '{"path":"/work/a.state","strict_match":true}' $H/api/state/load
  ```

  ```json
  {
    "loaded": "/work/a.state",
    "format": 1,
    "emulator": "1.6.0",
    "header": {"version": "1.6.0", "saved": "2026-10-11 02:22:06", "...": "..."},
    "debugger_reset": {
      "breakpoints": 1,
      "watchpoints": 0,
      "overrides": 0,
      "break_on": [],
      "run_to": false,
      "step": false,
      "pause_waits": 0,
      "run": false,
      "input": 0,
      "held_keys": 0,
      "until_ms": false,
      "until_wait": false
    }
  }
  ```

- **Media read from the files.** A strict-match save or load reads every
  CUE sheet and hashes every read-only image again. Other saves and loads
  use the record made when the drives were last mounted or changed, and
  keep a read-only image's hash while the file's size and modification
  time stay the same, so they miss an image replaced by one of the same
  size and time (`cp -p`, `rsync -t`, an unpacked archive), or a CUE
  track file that appeared after the mount.

With `"check_files": true` on the save and on the load, a strict match
also guarantees:

- **The files on the writable drives as they were.** A `check_files` save
  (strict or plain) reads every file of each writable folder drive and
  every writable image, and records their sizes and SHA-256 hashes in
  the state. A `check_files` load of that state reads them again and
  compares: a save game written, a configuration changed or a file
  deleted since the save is a difference. A strict-match load is
  refused; a plain one goes through and lists them:

  ```json
  {
    "error": "/work/a.state doesn't match this machine; nothing was loaded",
    "loaded": false,
    "unchanged": true,
    "differences": [
      "drive C: file CONFIG.DAT: its contents differ from when it was saved",
      "drive C: file SAVES/GAME1.SAV: new since the save"
    ]
  }
  ```

  The check is off unless asked for. What a program wrote to a file
  rarely matters to the machine's state, which a state holds whole;
  reading and hashing every file of a large game folder on each save and
  load takes time; and other files on the drive (a log, another tool's
  output, a state saved there) show up as changes. Without
  `check_files` no file is read or hashed, a strict match is as
  described above, and a state's header has no file list. The window's
  slots (Ctrl+F keys), rewind and the libretro core's states never
  check.

  A `check_files` load of a state without the record (one saved without
  `check_files`, or by an older rust-dos) goes through, and its reply
  lists the drives it couldn't check in `unchecked`:

  ```json
  "unchecked": [
    "drive C: wasn't checked: the state doesn't record what is on it (saved without check_files, or by an older rust-dos)"
  ]
  ```

  A file that couldn't be read (another program had it locked, say), at
  the save or at the load, is a difference too, as its contents can't be
  compared.

#### What counts as the same media

Each mounted drive is compared by its letter (or number, for a disk
mounted by number) and:

- its type (`floppy`, `hdd`, `cdrom`) and whether it is read-only;
- the host folder it shows and its overlay folder or delta file, by
  path, except an overlay folder the state keeps a copy of (see
  "Overlays");
- the paths of its disk or CD images, the whole swap list in order, each
  CUE sheet followed by the track files it names;
- that each image is there, and for a read-only image (a CD's, a
  `read_only` mount's) its size and the SHA-256 of its first 64 KiB.

A writable image changes as the machine writes it (a dynamic VHD grows),
so its size is recorded but not compared. When the state was saved and
is loaded with `check_files`, these are compared as well:

- on a writable folder drive, every file and folder as the drive shows
  it (under an overlay, the folder below with the overlay's changes), by
  its path from the drive's root, its size and the SHA-256 of its
  contents: a file new, gone, of another size or with other contents is
  named, up to 20 a drive, and the rest are counted;
- the SHA-256 of each writable image, the whole file, and of a writable
  image's delta file.

A booted system's disks are left out, as the state keeps them beside it
and the load puts them back (see "Booted systems"). On a drive whose
overlay the state keeps, the load compares the record with the drive as
it will show it: the folder below with the state's copy of the overlay.
A state saved on a writable drive leaves its own files out (`a.state`,
and `a.C.img`, `a.C.rdelta`, `a.C.overlay` and the like beside it), but
another state file there is a file like any other: keep states outside
the drives' folders, or the next save to them counts as a change.
Labels, the files' times and read-only folders' contents aren't
compared. Z: and X:, which the machine makes itself, aren't listed.

#### Loading a state in another run

A state records a folder drive by its host folder, so a load in another
run whose C: shows another folder (a fresh copy for each run, say) finds
a different folder: a strict-match load refuses it, and a plain load
mounts the state's folder again. `"folders"` on a load names the folder
drives to take from other host folders, by letter, each an absolute path:

```sh
cp -r /runs/1/c /runs/2/c   # C: as it was when the state was saved
curl -s $J -XPOST -d '{"path":"/work/a.state","strict_match":true,"check_files":true,"folders":{"C":"/runs/2/c"}}' $H/api/state/load
```

The load then takes the state as if it had been saved with C: mounted
from `/runs/2/c`: the media are compared with that folder, a
`check_files` load compares the files in it with the state's record, and
the load leaves C: mounted from it, with the files the state had open
opened again there. A strict-match load with `check_files` thereby
loads the state only onto a copy holding what C: held at the save. The
reply and the journal's `state_loaded` entry have `folders`, the folders
taken; the reply's header keeps the folders the state records. A drive
the state hasn't as a folder drive (none, or one of disk images or with
an overlay the state keeps no copy of), a path that isn't an existing
folder, and a drive named twice (`"C"` and `"c"`) are refused with 400
and nothing is loaded, as is a save with `folders`. The folder is
compared by its canonical path, as a mounted drive's is, so a symbolic
link to the copy matches it. On a drive with an overlay, `folders` names
the folder below it, and `overlays` (below) where its overlay goes.

#### Overlays

A save through the debug server copies the overlay folder of each
writable folder drive mounted with `-overlay` (or `"overlay"` on `PUT
/api/drive`) beside the state, as `a.C.overlay` for `a.state`, with the
files' modification times and read-only attributes. The header records
the copy's files, each one's path, size and SHA-256 (`overlay_files`,
counted in the reply's `overlay_files_recorded`). The state then stands
alone: copy `a.state` together with `a.C.overlay`, and the folder that
was the overlay at the save can change or go. A copy of 64 MB or more is
noted in the log. A save is refused, before anything is written, when a
copy beside the state would hold a drive's overlay folder, or the state
is in an overlay folder that it copies. The window's slots (Ctrl+F keys)
keep a copy only of an overlay that a load put in a new folder of its
run (below), which goes when the emulator quits: a game's slot loads
into the game's own overlay folder, with the player's saves.

A load checks the copy against the record, and puts it in the folder
that `"overlays"` names for the drive, by letter, as an absolute path:

```sh
curl -s $J -XPOST -d '{"path":"/work/a.state","strict_match":true,"check_files":true,"folders":{"C":"/runs/2/c"},"overlays":{"C":"/runs/2/up"}}' $H/api/state/load
```

The folder is made if it isn't there, and filled if it is empty. One
that holds the same files as the copy is taken as it is; one that holds
other files is refused, and nothing in it is written. So is a folder
that holds a copy beside the state or is in one, and one that another
drive's overlay goes to. Without `overlays`, the load puts the copy in a
new folder of its own run (`rust-dos-overlays-PID-TIME` in the system's
temporary folder, which goes when the emulator quits). It never writes
in the folder the state records, which stays only a record. Either way
the drive is mounted again with that folder as its overlay, the reply
and the journal's `state_loaded` entry have `overlays` with the folder
each drive's overlay went to, and the overlay's path isn't compared with
the running machine's. A copy that isn't beside the state, or that
changed since the save, is refused with 400 and nothing is loaded; the
error names the folder.

A state without a copy (saved by an older rust-dos, or a slot) mounts the
overlay folder it records, as before. `overlays` on such a load takes
the folder it names as the drive's overlay as it is, which must be an
existing folder.

#### Replies

A save replies `{"saved": path, "format", "emulator", "header"}` and a load
`{"loaded": path, "format", "emulator", "header"}`, with `differences`
after a plain load that found some, `debugger_reset` after a strict-match
load, `unchecked` after a `check_files` load of a state without a
record of the files, `folders` after a load that took some, and
`overlays` after a load that put a drive's overlay in another folder.

- `format`: the version of the file's layout.
- `emulator`: the version of the running rust-dos.
- `header`: what the file says about the state.
  - `version`: the rust-dos that saved it.
  - `saved`: when, in local time (`YYYY-MM-DD HH:MM:SS`).
  - `game`, `game_name`: the game launched from its profile, or null.
  - `program`: the program that ran, as DOS started it; empty at the prompt.
  - `machine`: the hardware settings, as configuration text with only the
    settings that aren't the defaults (empty if all are).
  - `memsize`: the memory in MB, which the loading machine takes on.
  - `emulated_ns`: the emulated time.
  - `media`: a list of the mounted drives, each with `drive`, `kind`,
    `read_only`, and `folder`, `overlay` and `images` where it has them;
    each image has `path`, `size` (null if the file couldn't be read) and,
    if read-only, `head_sha256`. Null in a state saved before media were
    recorded. In a `check_files` save's state, a writable folder drive has
    `files_recorded`, the number of files and folders recorded (the list
    itself stays in the file), a writable image `sha256`, and a writable
    image's delta file `overlay_sha256` (`none` before the first write
    made the file). A folder drive whose overlay the state keeps a copy
    of has `overlay_files_recorded`, the number of the copy's files and
    folders.
  - `deterministic`: the start time of the mode's clock, only in a state
    saved with `--deterministic`.
- `differences`: a sentence for each setting, drive, image or file that
  differs.
- `unchecked`: a sentence for each writable drive whose files a
  `check_files` load couldn't compare, as the state doesn't record them.
- `debugger_reset`: `breakpoints`, `watchpoints`, `overrides`, `input`
  (queued input events) and `held_keys` count what was cleared;
  `break_on` lists the stops that were on (`exceptions`, `mode_switch`,
  `program_start`, `program_exit`); `run_to` (a step-over's or `resume
  until` target), `until_ms`, `until_wait` and `step` are true if one was
  set; `pause_waits` counts `/api/control/wait` requests answered with
  409. `step` and `run` are always false, as a strict-match load is
  refused while either is pending.

Errors:

- **400** `{"error", "loaded":false, "unchanged":true}`: the load failed (no
  such file, which reads `empty`, a file that isn't a state, a drive of
  the state that can't be mounted, a `folders` drive the state hasn't as
  a folder drive or a `folders` path that isn't a folder, an `overlays`
  drive without an overlay, a copy of an overlay that is gone or
  changed, an `overlays` folder that holds other files,
  RetroAchievements hardcore mode) and the machine, its
  settings and its hardware are as they were. A save that can't write its
  file, and a body without `path`, get a 400 with only `error`.
- **409** `{"error", "paused"}`: a strict-match save or load sent while
  the machine wasn't stopped, or a load of any kind in deterministic mode
  while the machine runs.
- **409** `{"error", "loaded":false, "unchanged":true, "differences"}`: a
  strict-match load of a state that doesn't match.

### Deterministic runs

`--deterministic` makes two runs of the same program with the same input
come out the same: the same instructions, memory and pictures at the same
emulated time, however fast the host is. Where OpenGL draws a 3D card, the
pictures depend on the host's GPU and driver ("OpenGL in a deterministic
run" in [comparing-builds.md](comparing-builds.md)), and
`renderer=software` makes them the same everywhere.

```sh
SDL_VIDEO_DRIVER=dummy \
  ./target/release/rust-dos --no-config -d /path/to/game --debug-server \
  --deterministic --cycles 10000 --start-time "1995-04-11 12:34:56" &
OP=$(curl -s $J -XPOST -d '{"until_ms":5000}' $H/api/control/resume | jq .op)
curl -s "$H/api/control/wait?op=$OP&timeout_ms=600000"   # "reason":"time"
curl -s $J -XPOST -d '{"key":"enter"}' "$H/api/input/key?wait=false"
curl -s $J -XPOST -d '{"until_ms":8000}' $H/api/control/resume
```

- **Speed:** a fixed number of cycles. `--cycles` has to be a number;
  `auto` or `max` from the configuration, a game's profile or the
  settings window become 3000 or the speed the machine has, and
  `/api/speed` takes only a number.
- **Real time or as fast as the host can:** the front end still paces
  the run to the wall clock, 60 frames a second, so a deterministic run
  is never faster than real time, and a script that stops the machine
  often waits a frame or more for each stop, since requests are taken
  between frames. `--unpaced` runs each frame one input tick (10 ms) of
  emulated time, or a sixtieth of a second while OpenGL draws a 3D
  card, and doesn't wait for the next, so the run goes as fast as the
  host can. It is the same run: the same instructions, memory and
  pictures at the same emulated times. While the machine is paused, a
  frame waits for the next request, or a frame's time at most, so a
  request is taken at once and a paused run doesn't keep a processor
  busy. The sound is muted, as when fast forwarding.
- **Clock:** the real-time clock, DOS's date and time, file times and the
  BIOS tick count start at `--start-time` (default 1995-04-11 12:34:56)
  and run with emulated time, as does the creation date of a CD a booted
  system gets from a host folder.
- **Addresses:** the NE2000's address (without `mac=`) and the IPX
  driver's node address come from a generator seeded with the start
  time, so two instances on one LAN need different start times.
- **Starts paused:** with the debug server the machine starts paused
  (`"reason":"startup"`), so the input can be sent before anything runs.
  AUTOEXEC.BAT hasn't run yet, so a plain `run` gets 409. `run` with
  `"queue":true` resumes the machine and runs the command line right after
  AUTOEXEC.BAT ends, at the same emulated moment on every run:

  ```sh
  curl -s $J -XPOST -d '{"command":"GAME.EXE","queue":true,"stop_at_entry":true,"timeout_ms":600000}' $H/api/control/run
  ```

  Without `stop_at_entry` the machine runs on after the reply, and the
  next request is taken wherever the host's frame got to, so its journal
  entry (`icount`, `emu_ns`) differs from run to run.
- **Input:** input, and requests that change the machine (`run`, memory
  and register writes, mounts, `/api/speed`, `/api/fps_cap`, loading a
  state, reboots), are taken only while the machine is paused or the
  settings window is open, which takes its input at once (HTTP 409
  otherwise). Input is delivered at fixed points in emulated time, every
  10 ms, from the time the machine resumes: one scan code per point, and
  `wait` and `hold_ms` count emulated milliseconds. While the machine is
  paused the reply comes at once, with `"held":true`, as if
  `?wait=false` had been passed; `/api/ops/N` (N is the reply's `op`) is
  `done` once the input was delivered. Two runs with the same input and
  stops give the same journal, but for `t_ms`.
- **Stopping at a time:** `resume {"until_ms":N}` pauses when emulated time
  reaches N ms since power-on, with `"reason":"time"`. Compare runs there:
  `/api/status` has `icount` and `activity.emulated_ns`, and
  `deterministic` (null when off) has the start time, the clock now and
  `emulated_ms`.
- **Stops are part of the script:** breakpoints, steps and `until_ms`
  stop at the same instruction on every run, so the same stops give the
  same run. `POST /api/control/pause` stops wherever the host's frame got
  to, and the machine can go on slightly differently from there.
- **What it leaves out:** pictures from `/api/screenshot` have no
  on-screen messages, which come and go with the host's time, and host
  game controllers aren't connected. Input from the window's keyboard and
  mouse, network and serial links, the modification times of files a
  program writes to a host folder, and the end of a game launched from
  its profile still follow the host.
- **Save states:** a load is a change to the machine, so it is taken only
  while paused (409 with `{"error", "paused":false}` otherwise); a plain
  save is taken while running too. The header's `deterministic` has the
  start time. The machine's clock is that plus emulated time, so a state
  saved with another start time, or outside the mode, reads another time:
  a load lists it in `differences` (`deterministic: the state has no
  deterministic mode, this machine has a clock started at 1995-04-11
  12:34:56`) and a strict-match load refuses it. After a load the clock
  reads the start time plus the state's emulated time, input points come
  every 10 ms from there as in the run that saved the state, and the speed
  becomes the state's (for a state saved at `auto` or `max`, the speed it
  ran at then). Save with a strict match at an `until_ms` stop and load
  with a strict match, and the run from the state reaches the next stop as
  the run that saved it did.

### Booted systems (Windows 95)

`IMGMOUNT C /abs/win95.img` then `BOOT -l C` starts the system on the
image (see CONFIGURATION.md's "Booting a disk image"). What the system
writes goes to `/abs/win95.img.rdelta`, and the image stays as it is:
delete the delta file to start again from the image, or `COMMIT C:` at
the DOS prompt to write the changes into it. The log's `[DISK]` line at
the mount names the delta file. `-inplace` writes the image itself.

- **Status:** `/api/status` has `cpu_mode` `v86` while a DOS box or the
  BIOS runs under Windows, and while DOS runs under the built-in
  virtual-8086 monitor (with EMS on), `video.s3` with the S3's extended
  CRTC registers and hardware cursor position (with `machine=svga_s3`, and
  a ViRGE's), and with `svga_s3virge`/`svga_s3virgevx` `video.s3.virge`:
  the 2D engine's BitBLTs, rectangles, lines and polygons, the 3D engine's
  `triangles` and `lines_3d`, the last 3D command (`cmd_3d`), the
  subsystem status, and the overlay, if one is shown, `video.vga.crtc`
  with the standard CRTC registers, and `kbc` with the keyboard
  controller's output buffer and queues and the keyboard's `typematic`
  byte (command F3h's: bits 5-6 the delay, bits 0-4 the rate).
- **The mouse:** Windows reads the PS/2 mouse's motion and accelerates
  it, so move in small relative steps (`{"action":"move","dx":10,"dy":-6}`)
  a few tenths of a second apart and read where the pointer went from
  `video.s3.cursor`. Absolute `x`/`y` moves go to the built-in DOS's
  driver, which a booted system doesn't use.
- **Faults:** Windows handles most exceptions itself (#GP for trapped
  port I/O and in 16-bit code, #PF for paging, #NP for segments loaded
  on demand), so `/api/exceptions` is busy. A "fatal exception" screen or
  an "illegal operation" names where Windows gave up, not always the
  first fault: break on the vector (`{"exception":"0D"}`) and look for the
  fault in the application's own code (CS with RPL 3, not in V86 mode),
  then read the descriptors (`/api/ldt`) of the segments it used.
- **Memory:** `lin:` addresses go through the current page tables, which
  are those of the machine (DOS box) running at that moment; a breakpoint
  at a BIOS entry (`phys:F1008` for INT 10h) stops in the caller's
  context. Watchpoints on physical addresses find who writes a page table
  entry or descriptor.
- **Save states** of a booted system bring its disks back with it: in a
  run through a journal of the writes, and in another from what is beside
  the state file: `.C.rdelta`, the changes of a disk with a delta file,
  which needs the same image, or `.C.img`, a whole copy of one mounted
  with `-inplace`.
- **IDE:** the log's `[IDE]` lines at the boot say which hard disk and
  CD-ROM drive are on which channel, and name unknown commands. The
  system's own driver's traffic shows in the port log
  (`{"enabled":true,"ports":"1F0-1F7"}` for the primary channel): READ
  SECTORS (20h) and WRITE SECTORS (30h) at 1F7h, the address at 1F3h-1F6h
  (1F6h's bit 6 set for LBA), the data words at 1F0h.
- **Floppy controller:** a floppy driver's commands show in the port log
  (`"ports":"3F0-3F7"`): the command bytes written to 3F5h and the result
  bytes read from it, with 3F4h's status between them (80h idle, 90h
  taking a command, D0h handing out a result), 3F2h's resets and motors,
  and 3F7h's disk change line (bit 7). E6h is READ DATA, C5h WRITE DATA,
  4Ah READ ID, 0Fh SEEK, 08h SENSE INTERRUPT STATUS. The log's `[FDC]`
  lines name commands it doesn't know.

### Processes of a booted Windows 95 or 98

`GET /api/win9x` lists the Win32 processes of a Windows 95 or 98 booted
from a disk image, read from KERNEL32's own structures in the guest's
memory; nothing runs in the guest to help. Each process has its `id`
(what GetCurrentProcessId returns, as 8 hex digits), `pdb` (the address
of its process database), `name` and `path` (its EXE), `task` (its
Win16 task's module name: `MSGSRV32` and `MMTASK` are processes whose
EXE is KERNEL32), `memory_context`, `parent` (an id), `threads`,
`exit_code` (null while it runs), `current`, and its `modules`: `name`,
`path`, `base`, `size` and `entry` (null for none). `current` at the top
is the id of the process that runs, and `version` says `95` or `98`.
Before KERNEL32 has started, and with no Windows 9x at all, the reply
has `"found":false` and the reason in `error`.

```sh
curl -s $H/api/win9x | jq '.processes[] | {id, name, current}'
curl -s "$H/api/win9x/resolve?addr=lin:0040212B&process=FFFEE7A7"
#   {"process":"FFFEE7A7","addr":"0040212B","module":"NOTEPAD.EXE",
#    "base":"00400000","offset":"0000212B"}
```

`/api/win9x/resolve` names the module of a process (the current one
without `process`) that holds an address, and the offset in it.

- **The current process:** every process shares one page directory, so
  CR3 is the same in all of them; the memory context switch rewrites the
  page directory's entries below 2 GB in place. What tells the processes
  apart is KERNEL32's current process, which this reads. In 32-bit code
  at ring 3 it agrees with the process of the thread's TIB (FS:[30h]).
- **A breakpoint in one process:**
  `POST /api/breakpoints {"addr":"lin:0040212B","process":"FFFEE7A7"}`,
  or `"addr":"lin:0040212B@FFFEE7A7"`. It is kept by linear address and
  stops only while that process is current, so two copies of a program,
  with the same code at the same address, stop only the one asked for,
  and a breakpoint in a DLL every process maps stops only that process's
  calls. A page that goes out and comes back at another physical page
  keeps it. The address can be `lin:`, `SEL:OFF` or `MODULE+OFFSET` in
  that process's modules (`NOTEPAD.EXE+212B`, or without the extension);
  a physical one gets 400. The lists and stops name it
  `lin:0040212B@FFFEE7A7`, and `DELETE ?addr=lin:0040212B@FFFEE7A7` (or
  `?addr=lin:0040212B&process=FFFEE7A7`) removes it. It goes, with a
  `breakpoint_removed` entry with `process_ended`, when the process list
  no longer has its process. Watchpoints are kept by physical address
  only.
- **Memory:** a stop in the process reads its memory through `lin:`
  addresses. Another process's memory below 2 GB isn't mapped while it
  doesn't run, so stop in it first. Windows 9x loads the pages of an
  image when they are first touched, and often never maps the page with
  its headers: the module list takes the size and entry point from the
  copy of the headers KERNEL32 keeps.
- **What it relies on:** the code of KERNEL32's export
  GetCurrentProcessId, which gives where the current process is kept and
  the value ids are made with, and two pointers in KERNEL32's image found
  by what they point to: the process list and the module table. The
  comment at the start of `src/debug/win9x.rs` lists the fields it reads.
  This was checked on Windows 98 SE and Windows 95 OSR2.5. Other builds
  of KERNEL32 whose GetCurrentProcessId is different code get
  `"found":false`.

### The ToadForce card

With `machine=svga_toadforce`, `/api/status` → `video.toadforce` shows
the card: `mode` (the mode of its own on the screen, with its `start` in
card memory, or null while the VGA's picture shows), `frame` and
`scanline`, `status`, `irq_status` and `irq_enable` as the registers
read, `irq` (the request line it has up), `error` and `error_at` (the
first rejection, chapter 5 of `toadforce-spec.md`), the three `bars`,
and `commands`: how many `nop`, `fill`, `blt` and `flip` commands and
commands of `level1` it carried out since power-on, from the ring and
from the built-in Windows' driver alike, and how many commands and
register writes it `rejected`. A game whose DirectDraw blits stay on
the CPU has `fill` and `blt` at 0. Of level 1's commands, `draws` are
the draw commands, `transformed` those of them with vertices for the
card to transform, and `primitives` the triangles, lines and points
they queued. For a draw the card transforms, that is what is left
after its cut at the planes and its culling. For a draw the OpenGL
renderer's vertex shader transforms it is every triangle of the draw,
since the GPU cuts and culls them. So one scene counts more
`primitives` with the OpenGL renderer than with the software one.

`renderer` is what draws the card's triangles: `software`, or `OpenGL`
with the setting `renderer` `auto` or `opengl` in a window that has
OpenGL 3.2 or OpenGL ES 3.0 (`--hidden` has one, and
`SDL_VIDEO_DRIVER=dummy` hasn't). `host` counts what the OpenGL renderer
costs and misses:

- `read_backs`: surfaces copied from the GPU to card memory because
  the program, a driver, the screen or a command on the processor
  needed their bytes. Each stalls the GPU, so a game with several a
  frame is one to look at. `read_backs_for` has them by what asked:
  `program`, `lock`, `driver`, `show`, `blit`, `clear`, `sampled`,
  `declined`, `buffers`, `ring` and `other` ("Between the card and
  the host renderer" in `docs/toadforce.md`). A game in a window
  nobody looks into has none: the window is drawn from the GPU's
  surface. A screenshot, a recording, the debugger's picture and an
  open settings window each read the picture back, so `show` counts
  the frames one of them wanted.
- `read_back_rows`: reads of some rows of a surface, which stays on the
  GPU (a driver's blit of a rectangle out of it): `reads`, the `rows`
  they read, and `bytes`, the bytes of pixels read back in all, whole
  surfaces' (`read_backs`) and rows'.
- `declined_draws`: draws the software renderer drew because OpenGL
  doesn't draw their state as the card does. Each reads its target
  back first. `declined_for` has them by reason, every reason listed
  with its count (`Decline` in `src/toadforce/gpu.rs`):
  - the rasteriser's: `serial state` (a draw that reads what it
    writes);
  - `no host`: draws after the window and its renderer are gone;
  - the OpenGL renderer's (`declines` in `src/toadforce/gl.rs`):
    `host broken` (no framebuffer the card's surfaces fit),
    `program failed` (a shader that didn't compile), and the states
    it doesn't draw as the card does: `target format`, `no texture`,
    `bumped cube map`, `key on a block format`,
    `texture sampled both ways`, `first level with two filters`,
    `linear magnify, point minify, mipped`, `key with linear mip`,
    `texture with two samplings`, `SRCALPHASAT destination` and, on
    OpenGL ES, `cube map with a border`.
- `writes`: the times pixels the processor wrote into a surface the
  GPU had newer pixels of went to the GPU's copy as rectangles, with
  nothing read back. A surface written in parts of pixels or in too
  many rectangles is read back instead, and counts under `program`,
  unless its pixels were fetched for the program's reads: they fill
  the rectangles. `lock` counts the times the program read such a
  surface and the card fetched its pixels from the GPU to answer.
- `counts`: the renderer's own, null with `software`: `batches` and
  `runs` (draw calls), `transformed_runs` (those of them whose
  vertices the GPU's vertex shader took to the screen, where the card
  transforms the others on the processor) and `transforming_programs`
  (the shader programs made for them), `surface_uploads` and
  `texture_uploads` from card memory, with `texture_images` (the
  images, levels and cube faces, decoded for those),
  `texture_converts` (images of textures filled from a surface the
  GPU has, with nothing read back), `clears` and `blits` done on the
  GPU, `presents` (frames the window drew from the GPU's surface; one
  that shows the picture and what is over it as they were isn't
  drawn), `overlay_rows` (the rows of those frames given to compare
  with the machine's picture for what is drawn over it, of which the
  comparison stops at the first and last that differ), the shader
  `programs` compiled, `failed_programs` and `compile_ms` (the host time
  they took, while the program stood still),
  `program_lookups` (program keys made and looked up: one for each
  state the card lowers, unless it is declined for another reason
  than `program failed`, and one more for each run that tests depth
  and has a vertex outside the depth range), `texture_lookups` (one
  for each stage that samples a texture, in each run) and
  `texture_scans` (times it went through all its textures for those
  over a surface the GPU drew into), the `surfaces` and `textures` it
  holds, the `framebuffers` it keeps for its draws, clears and
  read-backs, `framebuffers_made` (each asked once whether it is
  complete), `flushes` (runs of the card's commands whose work went to
  the GPU at the run's end), `target_changes` (a GPU that draws in tiles
  stores and loads the whole picture at each) and `reads` (of the GPU's
  pixels).
- `counts`' `gles`: null on desktop OpenGL. On OpenGL ES, whether the
  driver has depth clamp and clip distances (`clamp_and_clip`), border
  colours (`border`) and anisotropic filtering (`anisotropic`), and what
  their absence and OpenGL ES's cost: `depth_reads` (depth buffers drawn
  into a colour buffer to be read, a part or `whole_depth_reads` all of
  it), `kept_depth_reads` (reads that found a whole one still there and
  drew nothing), `copies_within` (copies in one
  surface, which go through a second texture), `checked_runs` (runs
  whose vertices the processor compared with the ends of the depth
  range) and `edge_runs` (runs with triangles whose shader writes the
  clamped depth, which turns the GPU's early depth test off for them), and
  whether it draws into a colour and a depth buffer of two sizes
  (`mixed_sizes`), with the batches whose depth buffer was copied to one
  of the colour buffer's size and back where it doesn't
  (`stand_in_depths`), whether a depth buffer takes what is uploaded to
  it (`depth_uploads`), and whether parts of one do and copies of a part or
  into a larger one are right (`depth_parts`), with the writes that were
  drawn where they aren't (`drawn_depths`).

To compare the two renderers at equal emulated times, run
`renderer=opengl` and `renderer=software` with `--deterministic`. The
program runs the same in both as long as it doesn't act on the pixels it
reads, and the frames differ only where the renderers do. Check
`renderer` before trusting identical pictures.

Screenshots, `/ws/screen` and recordings show the surface at the
card's `MODE_START` (in `mode.start`), with either renderer. After a
flip without the wait, the built-in Windows' DirectDraw Flip, that is
the frame just flipped to, from that moment on: a shot at a fixed
emulated time shows the last frame the program finished, never the
buffer it goes on to draw its next frame into. A flip that waits
shows at the next vertical blank ("Flips" in
`docs/toadforce-spec.md`).

To find the draws a difference between the renderers comes from,
record what the card is given and draw the recording through both:

```
POST /api/toadforce/capture {"path": "D:/work/frame.tfcap", "flips": 2}
POST /api/toadforce/capture {"path": "D:/work/frame.tfcap", "flips": 0}
POST /api/toadforce/capture {}
```

The first records from the card's next run of commands until it has
flipped twice (`flips` is 1 when left out). With `flips` 0 it records
until a request without a `path` ends it, for a program that never
flips (an OpenGL game, whose front end copies its frames). Send it
while paused at the frame's emulated time. The file has the card's
state, card memory, each run's commands and the bytes the program
wrote between them (`src/toadforce/capture.rs`). The reply is 404
without a ToadForce and 400 when the file can't be made. `recording`
in the card's status is true until the recording is complete. A
loaded state, or a write to the file that fails, ends it early.

The ignored test `replay_a_capture` draws a recording, on a machine
with a desktop OpenGL context:

```
TOADFORCE_CAPTURE=D:/work/frame.tfcap cargo test --release --lib \
  toadforce::gl::tests::replay_a_capture -- --ignored --nocapture
```

It prints, for each target, how many pixels differ by 0, 1, 2, 3 to
8, 9 to 32 and more with each renderer drawing the whole recording.
Then it draws draw by draw, the host starting each draw from the
software renderer's pixels, and lists the states by how many pixels
differ by more than 17 after their draws: drawn by the software
renderer alone, by the host alone or by both, with the state's steps
and textures and its worst draw's vertices. Each draw of points or
lines, or of triangles as their corners or edges, gets a line of its
own with the pixels it changed and the rectangle they are in, which
tells what on the screen the program draws that way.
`TOADFORCE_REPLAY_OVER=N` counts the pixels over N instead.
`TOADFORCE_REPLAY_SET=rs27=0,ts21=1` sets render states (`rs`) and
stage states (`ts`, on every stage) by number on both sides before
each draw, here the blend off and the anisotropy 1: what stops
differing hangs on that state.
`TOADFORCE_REPLAY_PIXEL='350,25;100,300'` follows those pixels through
the whole recording on the software side: each draw that changes one is
printed with the pixel before and after it and the draw's steps, which
gives the layers a pixel is made of and what each adds.

### 3dfx (Glide) games

With `voodoo=true` (CONFIGURATION.md's "3dfx Voodoo Graphics"),
`/api/status` → `video.voodoo` shows the card: `output` (true while its
picture is on the screen instead of the VGA's; `/api/screenshot` then shows
it), `clock` (the video clock Glide turns on first), `base` (BAR0),
`width`/`height` and `hz`, the `front` and `back` buffers, `pending_swaps`
(swaps waiting for the retrace), `fifo_writes` behind them, `triangles`
drawn, the `fbiInit` registers and `init_enable`, `opengl` (true while
OpenGL draws the window's picture again) and `renderer` (what draws the
card's 3D now: `opengl`, or `software` with `renderer=software` or where the
window has neither OpenGL 3 nor OpenGL ES 3.0). `/api/stats` has the same
value as `voodoo_renderer`. While it shows,
`fps` counts its buffer swaps. With OpenGL (and `--hidden` or a window),
`/api/screenshot` and the screen stream are OpenGL's picture, read back at
the card's resolution, in a `--deterministic` run too, where they leave out
the messages; without OpenGL they are the software rasterizer's. A game that
detects no card usually left `fbiInit` at their power-on values (`00000410
00201102 80000040 001E4000 00000001`); one that drew nothing has `triangles`
0.

- **Register writes:** `bus_writes` counts the writes that reached the
  card through the bus one at a time, `write_runs` the runs of writes
  that came in one call, and `run_writes` the writes in those runs. Each
  row of the built-in Glide's grLfbWriteRegion is a run, except a 16-bit
  pixel alone in its dword at either end of the row, which is a bus
  write of its own. So is each triangle it draws, unless
  `whole_triangles` counts it: a Banshee or Voodoo3 with no swap waiting
  takes a triangle whole, with no register writes. A run is split after
  each write that the machine has to act on first, such as one that
  waits for a full FIFO. The bus reads the held swap and the emulated
  time once for a run.
- **Textures:** `textures` is about the recording for the OpenGL
  renderer, and null without one. `hashed` counts the textures looked at
  because they were new in their place or their memory was written,
  `decoded` those of them that the renderer didn't have (`texels` in
  all), `no_room` those given up for want of room, and `most_bytes` is
  the most that they took.
- **Triangle state:** `raster_states` counts the triangles that made
  what they draw with (the modes, colours, clip rectangle, fog table
  and texture units) anew, from the card's creation. The others drew
  with the state of the triangle before them, as no value of it had
  changed since.
- **Read-backs:** with `voodoo_readback=gpu`, `gpu_read_backs` counts the
  times the card's memory was brought up to OpenGL's pictures, and
  `gpu_only_jobs` the triangles and fills left to OpenGL alone. What the
  reads covered: `gpu_read_rows` (rows read, summed over the buffers),
  `gpu_partial_reads` (reads of part of a buffer rather than all its
  rows), and of the rows read, `gpu_read_rows_drawn` (drawn since the
  last read of that buffer) and `gpu_read_rows_undrawn` (not drawn
  since, which a cache of the rows read would have had). A game with many
  undrawn rows would gain from such a cache; one with few wouldn't.
  `gpu_batches` counts the batches of triangles OpenGL got ahead of the
  read, for a game that reads its frames whole.
  `gpu_alpha` turns true once a triangle read alpha planes OpenGL doesn't
  have: alpha written with another colour buffer, by the CPU or by the
  blitter, or a depth test against them. From then on every job is drawn
  in software too, and `released_jobs` grows with `triangles`.
  `gpu_read_ms` is the host time the reads took, the drawing they waited
  for included.
  `gpu_programs` is null where one shader draws every mode, and where
  OpenGL can't give back what it drew (`no_link` below). Elsewhere it
  counts the shaders with a mode's registers compiled in: `there` is how
  many there are, `compiling` how many another thread has yet to finish,
  `compiled` how many it has tried since the renderer was set up, those
  the driver refused included, and `loaded` how many came finished from
  an earlier run (`src/render/saved.rs`). `waited_ms` is the time the
  drawing waited for them in the libretro core, which has no other thread
  for it.
- **A few pixels read in a frame:** `pixel_reads` counts the reads of a
  few pixels that didn't wait for OpenGL (`served`), as software drew just
  those pixels from the frame's triangles (`src/voodoo/replay.rs`), and
  the reads it couldn't serve, by why (`read_back`): `many` reads in one
  frame, no `list` since a frame's first fill, one too `long`, drawing
  into other `buffers`, or done by the `software` rasterizer, something
  `other` than triangles and fills drew into the buffers, a
  `texture` was written since a triangle drew with it, the read is of
  another `place` than pixels in one row of a colour buffer, or the
  `depth` or `colour` from before the frame matters. A screenshot or a
  saved state in the middle of a frame reads the picture back, so the next
  such read gets OpenGL's pixels, a step or two apart. With
  `RUST_DOS_CHECK_PIXEL_READS=1` each such read asks OpenGL as well, and
  `checked` has the `reads`, how many of them `differ`, and by how much at
  most (`most`, in steps of a colour channel). It also has the reads of
  the same pixels `again` in one frame, and for how many of those only one
  of the two says that they changed (`answers_differ`). With
  `RUST_DOS_CHECK_PIXEL_READS=log` the log has each read's values.
  `RUST_DOS_PIXEL_READS=0` reads all of them back.
- **Drawn twice:** `software_jobs` counts the triangles and fills given
  to the software rasterizer though OpenGL draws them too, by why:
  `no_link` (OpenGL can't give back what it drew, and `gpu_link_problem`
  says why, or it isn't set up yet), `exact` (`voodoo_readback=exact`),
  `alpha` (`gpu_alpha`), `picture` (on a Banshee or Voodoo3, a
  screenshot, a recording or the settings window wants the software
  picture), `counters` (the program read the card's pixel counters, as
  `counters_read` says, which only the software rasterizer keeps), `read`
  (the program reads that buffer often, so it stays with software for a
  while) and `place` (the job may draw outside the buffers OpenGL draws,
  or uses the rotating stipple pattern). `pruned_jobs` counts the jobs it
  then left out, as nothing could see them any more. A game that should
  be OpenGL's alone and still keeps the `3dfx` threads busy shows its
  reason here.
- **Held pictures:** on a Banshee or Voodoo3, a program that draws into
  the buffer shown while a swap waits for its retrace holds the picture
  until the swap shows. With the software picture, `held_keeps` counts
  the holds that kept the memory's 16-bit words (a 16-bit desktop, the
  overlay off or in a 16-bit format, the cursor off), `held_conversions`
  the pictures drawn from those words because a host frame or a capture
  asked for one during the hold, and `held_copies` the holds of other
  modes, which draw the picture at once. OpenGL counts none of them.
- **2D on the GPU:** on a Banshee or Voodoo3, `gpu_2d` counts the 2D
  operations done in OpenGL's copy of the memory (`blits`), the pages
  read back for the CPU (`pages_read_back`), and the operations left to
  the CPU because the program reads or writes where they draw
  (`left_to_cpu`). Of the 2D engine's commands whose bytes were newer on
  the GPU, `engine_commands` counts those drawn there, `engine_drawn`
  says how: `fill_buffer`, `fill_depth` and `copy_buffer` into OpenGL's
  pictures of the 3D buffers, `blit_fill`, `blit_from_buffer` and
  `blit_from_memory` into other memory. `engine_formats` counts them by
  the destination's format (`16 bpp tiled`), and `engine_left_to_cpu`
  counts those drawn on the CPU after a read back, by why: `hot` bytes,
  a `rop` that reads the destination or the pattern (or a copy's other
  than CCh), a `colour_key`, a transparent mono `pattern`, a `format`
  (two of them, a tiled one of 24 bits), an `overlap` of source and
  destination, a `negative_source`, `bounds` past the stride or the
  memory, another `command` (lines, polygons, host to screen), a
  `copy_into_buffer` from other memory, a `depth_copy` or
  `copy_from_depth`, a depth fill for a `colour_hot` buffer, and
  `no_layout`, `no_colour_buffer`, `renderer` or `blit_refused` where
  OpenGL couldn't take it.
- **2D on the CPU:** `banshee.plain_copy_pixels` counts the pixels the
  2D engine copied in the card's memory as plain copies (ROP CCh, no
  colour key or transparent mono pattern, source and destination in one
  format of 8, 16 or 32 bits), which it copies a run at a time instead
  of through the raster operation for each pixel.
- **Memory:** `/api/mem` reads the card's window (`phys:D0000000`, 16 MB):
  registers at +0, the frame buffer at +400000h (2048 bytes a row of
  16-bit pixels), texture memory at +800000h (write-only; reads give FFh).
- **Speed:** the triangles are drawn on worker threads; `cycles_per_ms`
  shows what is left for the game's own code.

### PowerVR games

With `powervr=pcx1` or `pcx2` (CONFIGURATION.md's "PowerVR PCX1 and
PCX2"), `/api/status` → `video.powervr` shows the card: `chip`, `bar0`
(registers) and `bar1` (texture memory), `irq`, `renders` started, and
the registers a frame sets (`OBJECT_OFFSET`, `SOFADDR` where the pixels
go, `PACKMODE`, `LSTRIDE`, `INTSTATUS` with bit 1 for a render done).
Its picture is in the VGA's frame buffer, so `/api/screenshot` shows it.
A game that renders nothing has `renders` 0; one whose picture stays
black likely set `SOFADDR` outside the VESA linear frame buffer.

`RUST_DOS_POWERVR_TRACE=<dir>` in the environment writes every access to
the card into `<dir>/trace.txt`, and the registers, texture memory and
the machine's RAM at the first four renders and every thousandth (every
`RUST_DOS_POWERVR_TRACE_EVERY`th) as
`render-N.regs`, `.tex` and `.ram`. `RUST_DOS_POWERVR_SNAPSHOT=<dir>/render-N
cargo test --release --test video powervr_tests::renders_a_snapshot -- --ignored`
renders one into `render-N.png`, and prints the time it took.

### Rendition Vérité games

With `machine=svga_verite`, `/api/status` → `video.verite` shows the
card. With its RISC emulated (`verite_risc=lle`), `chip` has its program
counter `pc`, `debug` (2 is held), `halted`, `stalled` (waiting for the
input FIFO, or for room in the output FIFO), `instructions` run, the
FIFOs' words (`input`, `output`), `intr` (pending/enabled interrupts),
the DMA (`dma`, `dma_list`: the command, the block's address and bytes
left, and its byte swap), `mode`, `loader` (the ROM's microcode loader
takes the FIFO) and `drawctl`. A RISC that sits at a low address with
`stalled` waits for words the game didn't send. With `verite_risc=hle`
there are `running` (the microcode started through INT 10h AX=1583h),
`fifo` (words waiting for a whole command) and `output` (answers the game
hasn't read), `commands` (each opcode/vertex type seen and how often) and
the drawing state (`draw`). A game that gives up at start says "Could not
open Verite" with its library's error code.

`RUST_DOS_VERITE_TRACE=<dir>` writes every access to the card's ports,
BIOS call, DMA block and FIFO word to `<dir>/trace.txt`. With the RISC
emulated, `RUST_DOS_VERITE_RISC_TRACE=n` (or `skip:n`) logs the `n`
instructions it runs (after the first `skip`), with the pixel engine's
state at each draw, and `RUST_DOS_VERITE_CTL_LOG=n` the first `n` loads
and stores of the board's and the pixel engine's registers. The log
says when the ROM's loader starts and where the microcode it loads goes,
the first input FIFO overflow, and instructions the V1000 doesn't have.

### ATI 3D RAGE

With `machine=svga_ati_3drage` or `svga_ati_3drage2`, `/api/status` →
`video.mach64` shows the card: the `chip`, where its `aperture` and
`ports` are, whether the accelerator CRTC shows the screen (`native`)
and what it shows (`screen`, `pixel_clock`), the hardware `cursor`, and
the draw `engine`'s state. `RUST_DOS_MACH64_TRACE=<dir>` writes every
register access, configuration access and BIOS call (INT 10h AH=A0h and
the ROM's entry at C000:0064h) to `<dir>/trace.txt`.

### CPU speed (`cycles=auto`)

`POST /api/speed {"cycles":"auto"}` changes the speed as the settings window
does (`auto`, `auto 5000`, `max` or a number); `/api/status` has
`cycles_per_ms`, the speed now. `auto` (the default) picks the speed from
what the program does, and `/api/status` → `activity` has its counts since
start: `bursts` (writes to video memory the size of a frame, the frames a
program copies there), `copies` (smaller bursts that reach across at least
half the screen, frames copied as what changed; counted as frames for
protected-mode programs only), `window_copies` (the copies that redraw the
same window of a quarter of the screen or more), `windows` (smaller bursts
still that redraw such a window, a movie's pictures; counted as frames for
protected-mode programs, and with `window_copies` for real-mode ones while
they read from their drives), `flips` (display start changes), `presents`
(what the built-in Windows drew on the screen for the program, its blits to
the primary surface and GDI's drawing, in bursts that are a frame, a copy or
a window by the same rules and changed the picture), `repeats` (such bursts
that changed nothing: the same picture shown again, which `auto` counts as
frames only where no present came), `shown_windows` (the presents that were
only a window's), `polls` (key checks that found nothing, idle calls),
`status_reads` (port 3DAh), `missed_retraces` (vertical retraces that began
and ended between two reads of 3DAh less than a quarter of a frame apart:
the program polled for one and an interrupt covered it) and
`overran_retraces` (retraces that began while a program that had polled its
way into the one before was still drawing its frame), both counted only
where instructions ran for half the time between the reads or more, with
`emulated_ns` to make rates of them. Sample it twice and divide: a game's
frame rate at a few fixed speeds shows where it stops growing. `presents`
count only what lands in the picture shown, not the copies to surfaces out
of sight, and where there are any, they are the frames instead of the
program's own bursts and copies, which may be the same frames drawn in video
memory before they were shown. Start the emulator with
`RUST_DOS_AUTO_TRACE=1` to have every measurement and the speed it chose
printed to stderr, with `longest_frame`, the longest host frame during the
measurement (`none` in a frontend that doesn't time its frames), and each
frame of a step up's watch (`[auto] watch from`): how far behind the wall
clock it left the host, the late frames in a row, whether the pacer dropped
a backlog, and the frames on time in a row.

`/api/stats` → `auto.fresh_lags` counts the measurements that fell behind
in the first two after power-on, after a state was loaded or rewound to,
or after the machine entered or left protected mode (a DOS extender or
Windows starting, or the program ending). Those set no limit on the
speed, as what a start does once (opening files, compiling code) says
nothing of what the host has. A real-mode program started from the DOS
prompt doesn't start the count over.

A measurement that fell behind sets a limit on the speed, and the limit
is tried once the host has kept up for a while: after 2 s of emulated
time at it at first, and after 4, 8 and then 15 s for each trial that
failed by falling behind again within 15 s. In a speed range, the wait
goes on to 30 and 60 s. A trial that holds for 15 s halves the wait. When
the game drew frames at a speed it kept up at, a trial after the shortest
wait ends the limit and goes back to that speed. Otherwise the limit rises
halfway to the speed that fell, and ends once it reaches the top of the
search.

Under the CPU model's least speed, on a host that has less than that,
the speed goes up with the limit, to the speed the host kept up at
before first. A trial that holds for 2 s is followed by one that goes
the whole way back. After a trial that failed, the next goes halfway to
the speed that failed, and if that holds, to the failed speed again. A
trial waits while the host loses time, and while more speed would draw
no more frames. The limit comes down to a speed that fell under it, and
a loss of 1% to 5% that goes on sets one. With 100 ms lost in backlogs
less than half a second apart, the limit is set before the measurement
ends (`ms lost in` in the trace).

`/api/stats` → `auto.limits` counts the limits set where none was,
`auto.limit_lifts` the limits that a trial ended, and `auto.limit_fails`
the trials that failed. In the trace, each measurement's line ends with
`limit=` (the limit: its `most`, the windows of 0.5 s `left` before its
trial, and the speed it goes `back` to), `wait=` (the windows the next
limit waits) and `spans=` (the windows the measurement took), and lines
starting `[auto] limit at` and `[auto] a trial failed` mark the trials.

A frame in which the host spent 4 ms or more blocked in its own file
reads and opens (calls of 1 ms or more each: a file it doesn't have in
its cache) leaves that time out of `auto`'s estimate of the host's speed
and out of the frame's lag, so it counts as neither a slow host nor lag.
The next frame catches the time up, as it does any other time behind the
wall clock, or drops it past 50 ms without counting it as lost.
`/api/stats` → `host_blocked` counts such frames since start (`frames`)
and the time left out (`ms`). A program whose count stays at 0 never met
it.

### Where the emulator's time goes (profiling)

`POST /api/profile {"enabled":true,"duration_ms":30000}` samples which
part of the emulator runs and which guest code, 2000 times a second, and
counts port accesses, BIOS and DOS calls, interrupts and the recompiler's
work meanwhile. Send the input to measure, then read it once:

```sh
curl -s -X POST $H/api/profile -H 'content-type: application/json'      -d '{"enabled":true,"duration_ms":30000}'
curl -s -X POST $H/api/input/batch -H 'content-type: application/json' -d @input.json
curl -s "$H/api/profile?wait_ms=40000&format=text"
```

Read the `busy_pct` shares (of the time the emulator works, not waiting
for the next frame), then the hottest guest places with their
disassembly, the ports and the services. `?zone=io` (or `dynrec`, `hle`,
`io.vga`) narrows the places to what spent time there; `?format=folded`
gives flame graph stacks. To compare two builds, load the same save state
in each and send the same input. [profiling.md](profiling.md) has the
whole report.

### Protected-mode programs (DOS extenders)

Programs built with DOS/4GW, DOS/32A, PMODE or Borland's RTM switch the CPU
to protected mode. `/api/status` shows `cpu_mode` (`real`, `protected` or
`v86`), and `/api/registers` adds a `system` object: CPL, CR2, CR3, the
GDTR, IDTR, LDTR and TR, and every segment register's base, limit and
access rights.

- **Extenders switch modes constantly.** DOS/4GW goes back to real mode
  for every DOS or BIOS call and for hardware interrupts it reflects, so a
  paused program in real mode inside the extender is normal. A crash back
  to DOS shows as `shell_idle: true` or a text mode.
- **The DPMI host.** With `dpmi` on (the default), extenders that look for
  a DPMI host (DOS/4GW, PMODE/W, DOS/32A, Tran's PMODE, DJGPP, Borland's
  RTM, HX's DPMILD32, which places Win32 programs without relocations at
  their image base with the DPMI 1.0 function 0504h) run their programs
  as its clients, at CPL 3 with LDT selectors
  (`/api/ldt`), and go to real mode through the host's code in the ROM at
  F000:2000 (level 0 selector 0008h there is its IDT's handlers). An INT
  21h a client doesn't handle itself goes to DOS through the host, which
  copies its buffers through a transfer buffer at the start of the
  client's private data (the "MS-DOS" extensions of INT 2Fh AX=168Ah, as
  Windows has them); DOS's log lines show what DOS got. The video BIOS
  functions with a pointer in ES (palettes, DAC blocks, fonts, AH=13h's
  string, AX=1B00h) go down the same way. The log's
  `[DPMI]` lines say when a client enters and ends, INT 31h functions it
  doesn't have, and why it ended a program (`DPMI host: exception 0Dh
  ...` on the screen too): an exception the program didn't handle. `--no-config`
  has the host on; `dpmi=false` in a configuration file turns it off, to
  compare with an extender's own mode switching.
- **Exceptions:** `GET /api/exceptions` lists the last 64 (vector, error
  code, `CS:EIP`, CR2 for page faults). Page faults (`#PF`, vector 0E) are
  normal under DOS/4GW, whose virtual memory manager loads pages on demand.
  The log also has lines for exceptions (`?grep=%23GP`; `#` must be
  written `%23` in a URL): the first 3 at each place (`CS:EIP`), at the
  first 200 places for each exception. Systems raise many exceptions on
  purpose from a few places, such as Windows 9x's ARPL breakpoints, the
  ports and IOPL-sensitive instructions it emulates in virtual-8086 mode
  and the pages it fills on demand; the limit per place keeps them from
  hiding the rest.
- **Break on an exception:** `POST /api/breakpoints {"exception":"0D"}`
  (or `"any"`) pauses at the first instruction of the handler after the CPU
  raises it; the pause reply includes the exception. `{"mode_switch":true}`
  pauses after each switch between real and protected mode.
- **Single-step traps:** a program that sets TF (some loaders decrypt
  themselves this way) gets an INT 1 after every instruction. These traps
  aren't in `/api/exceptions`, the log or exception breakpoints. To stop in
  the handler, find it in `/api/ivt` (or `/api/idt`) and set a breakpoint.
- **Tables:** `/api/gdt`, `/api/ldt` and `/api/idt` decode descriptors and
  gates; `/api/tss` shows the ring stacks and saved registers;
  `/api/pagewalk?addr=lin:00401000` shows the page directory and table
  entries, with `page_file` true for a page in the built-in Windows's
  page file and the entry's `slot` there (0 for a page of zeros);
  `/api/xms` lists XMS handles (where extenders put their memory).
- **Network:** `/api/net` shows the IPX driver (node, IRQ, open sockets,
  listening ECBs, events, completions waiting for its IRQ, held packets and
  counts of what became of packets) and the LAN (state, room, frames in and
  out). Completions that stay there mean the driver's IRQ doesn't reach its
  handler: look at the PICs in `/api/status` and the vector in `/api/ivt`.
  Two instances on one machine make a LAN: `LAN HOST 29931` in one and
  `LAN JOIN 127.0.0.1:29931` in the other, each with a debug port of its
  own. Stop each by its PID.
- **Disassembly and traces** use the code segment's size (16 or 32-bit), and
  the trace records it per instruction.

### Win32 programs (the built-in Windows)

With `builtin_windows` on, a Win32 console program runs on the built-in
Windows (`docs/builtin-windows-architecture.md`). `GET /api/win32` shows
it:

- `enabled`, `active` (a Win32 program runs) and `pending` (DOS loaded
  one that hasn't started yet).
- `processes`, the one DOS started first (`root`): `id`, `name`, `path`,
  `command_line`, `image_base`, `exit_code` and `running` (its thread, or
  its idle loop when no thread can run, is in the processor).
- Each process's `modules`: `name`, `base`, `size`, `entry` (DllMain, or
  null) and `builtin` (a built-in DLL; otherwise loaded from a file).
- Its `threads`: `id`, `state` (`running`, `ready`, `waiting`, `suspended`
  or `ended`), `cs`, `eip` and `esp`, `tib` and its selector `fs`, `stack`,
  `last_error`, `priority`, `suspend_count`, `exit_code` and `wait`: the
  `objects` waited for (with the process's handle of each), whether it waits
  for `all`, `timeout_ms` left (null for INFINITE), the `critical_section` it
  waits to enter and the `system_lock_holder`, the thread that has the
  DirectDraw surface locked that it waits for. `registers` says where CS:EIP
  and ESP come from: `cpu` for the running thread, `interrupted` while a
  hardware interrupt's real-mode handler runs in its place, `saved` for the
  context kept while another thread runs.
- Its `handles`: `handle`, `object` (its number in the system's table,
  the same in every process), `kind` (`dos`, `event`, `mutex`,
  `semaphore`, `thread`, `process`), `state` (an event's `signaled`, a
  mutex's `owner` and `count`, a thread's `exit_code`...), `name` and
  `refs` (handles of it and the system's holds). `std` lists the handles
  of standard input, output and error.
- `page_file`, in pages: its `size` (262144, which is 1 GB; in a state
  saved before it had that size, twice the machine's memory), the
  committed pages it holds (`used`), the physical pages of programs' own
  memory and modules' images that may go out to it (`pageable`), and
  since start the pages of zeros given a physical page (`zero_ins`, most
  of them on a program's first touch of memory it committed), the pages
  read back (`ins`) and those written out to make room (`outs`). For
  views of mapped files: the pages read from their files (`view_reads`),
  those given back to the pool to make room (`view_evicted`), and the
  searches of the views for pages to give back (`view_sweeps`), counted
  whether they found any or not; each gives back at most a batch, so
  many more searches than pages given back means the views have little
  left to give; and those written to their files when a view went or was
  flushed (`view_written_back`). Null until the built-in Windows has its
  memory.
- `thread_times`: for each thread that has run (`id`, and `00000000`
  for the idle loop, when no thread could run), the emulated
  microseconds (`us`) and the instructions (`instructions`) it has had
  while a Win32 program ran, since the first thread started or the
  first switch after a load. Read it at two emulated times and take the
  differences for each thread's share of the processor over that
  window. `instructions` counts the passes of a busy-wait loop that the
  idle skip skipped as if they had run, so a thread that spins shows
  its whole turn there. The counts change at thread switches, as a
  process ends and when this is read; nothing the machine does reads
  them. When the last program ends and DOS's shell comes back, the
  built-in Windows starts over and the list is empty: read it while
  the program runs.

`GET /api/win32/page_file` lists the pages of the running address space
(`cr3`) that are in the page file, as `ranges` of pages next to each
other: `addr` (the first page's linear address), `pages`, and `zeros`,
true for pages of zeros with no contents kept (committed and never
written, or sent out holding zeros) and false for pages whose contents
are there. `?limit=N` lists at most N ranges (1000 by default), and
`truncated` says there are more. `ranges` is null until the built-in
Windows has its memory. Pause first: the list is of the process that
runs at that moment, and its pages come and go as it runs. The server's
`features` has `page_file` when it has this list and reads, writes,
breakpoints and watchpoints on pages in the page file.

Ids, addresses and exit codes are 8-digit hex strings; handles and
`last_error` are numbers. Pause the machine first for a view that
holds still: the threads take turns of 20 ms.

`trace` is the `windows_call_log` level: which calls of the built-in
functions get a `[W32]` (or `[W16]`) line in the log. `collapsed`, the
default, writes the first 3 calls from each call site in a second of
emulated time and then a line with the count of the rest, such as
`[W32] 004D72B6: WINMM.timeGetTime x49812 more in 1.0 s`; a loop that
goes on gets one line and a count a second. The calls of passes
`idle_skip` skips aren't logged or counted. To see every call while
reproducing a problem, `POST /api/win32 {"trace":"all"}`, and set it
back to `collapsed` after; `off` writes none.

`GET /api/win32/ddraw` lists DirectDraw's surfaces, with the display
`mode` DirectDraw set (null on the desktop's) and the ids of the
DirectDraw objects that set it (`mode_owner`) and have exclusive mode
(`exclusive`). `binds` counts the draws Direct3D's HAL on a ToadForce
brought the card's state up to the device's for (`all`), and those of
them that found the card's state right already and sent nothing
(`kept`): a low share of kept ones in a scene that draws with few
states says something writes a state before every draw.
`screen_draws` counts the draws of screen vertices the HAL sent the
card from the program's memory (`direct`, with their vertices in
`direct_vertices`) and the batches the pipeline handed it (`pipeline`,
`pipeline_vertices`): a scene with many pipeline batches draws
vertices to transform that the card doesn't transform itself, execute
buffers, or screen vertices the direct path declines (lines, points,
wireframe, flat shading, a clip status the program reads, a vertex
outside the guard band). `geometry_draws` counts the draws of vertices
to transform by who transformed them: the card (`card`, with
`card_vertices` and those of lit draws in `card_lit_vertices`) or the
pipeline (`pipeline`, `pipeline_vertices`, `pipeline_lit_vertices`),
and the draws the pipeline kept because of the lights in the viewport
(`pipeline_for_lights`). The vertices that an execute buffer or
`ProcessVertices` transforms aren't in it. `copies` counts the copies
of textures the HAL made (`made`, with their `bytes`) and the palettes
it wrote for palettized textures it samples in place (`palettes`):
copies that go on rising in a scene that loads nothing are textures
made again each frame. `gl_draws` counts OpenGL's draws on a
ToadForce by where they were transformed and lit: `card` (and their
vertices in `card_vertices`), `refused` (batches the HAL turned down
at the flush, which weren't drawn) and the processor's by reason
(`no_card`, `asked` for `RUST_DOS_TOADFORCE_TNL=pipeline`, `numbers`,
`modelview`, `light`, `shininess`, `material`, `flat`, `sides`,
`edges`; `opengl32::tnl::Why` says what each is). Each surface has
its `id`, the `pid` of its process, its `interfaces` (the addresses
the program passes as `this`, which the log's `[W32]` lines show),
`width`, `height`, `pitch`, `format` (flags, FourCC, bits a pixel,
red, green, blue and alpha masks), `caps`, `memory` (`system`,
`video`, `card`, the 3dfx card's, or `none`) and `address`, `locked`,
`lost`, its color `keys` (`src_blt`, `dest_blt` and the overlay ones,
each a low and high value), the ids of its `palette`, `clipper`,
`root` and `attached` surfaces, and the `version` of the interfaces
it was made through (1, 4 or 7).

`GET /api/win32/ddraw/surface/{id}` shows a surface's pixels as a PNG
(`?format=raw` for RGB24 rows). With `?keyed=true` the pixels its source
blit key matches are transparent, which shows what a blit with
DDBLT_KEYSRC leaves out (the PNG only: raw rows have no alpha). A
surface in system memory is read through its own process's page tables,
whichever process runs, and the read changes nothing in the machine. A
surface on the 3dfx card has no picture here; `/api/screenshot` shows
the card's.

### What a program asks of DirectDraw, Direct3D and OpenGL

`--trace-3d FILE` writes what Win32 programs ask of the built-in
DirectDraw, Direct3D 3 to 8 and OpenGL: each event the first time it
comes, numbered in order, to `FILE`, and every event with the number of
times it came to `FILE.counts`. It answers which states, formats and
calls a game uses, and what a change made a game do differently.

```sh
rust-dos --config giants.conf --trace-3d giants.trace
```

Lines from Giants: Citizen Kabuto's menu:

```
    38 DDRAW.EnumZBufferFormats item Z16 -> OK
    39 DDRAW.EnumZBufferFormats item Z16 -> CANCEL
    40 DDRAW.IDirectDraw_CreateSurface [800x600 Z16 VIDEOMEMORY|ZBUFFER] made [800x600 Z16 VIDEOMEMORY|ZBUFFER|LOCALVIDMEM] = OK
    41 DDRAW.Surface_AddAttachedSurface [800x600 R5G6B5 BACKBUFFER|COMPLEX|FLIP|3DDEVICE|VIDEOMEMORY|LOCALVIDMEM] gets [800x600 Z16 VIDEOMEMORY|ZBUFFER|LOCALVIDMEM] = OK
   109 DDRAW.IDirect3DDevice7_SetRenderState(ZENABLE,USEW) = OK
   211 draw v7 fvf=XYZRHW|DIFFUSE|TEX1 z=USEW,0,LESSEQUAL alphatest=0,GREATER blend=1,SRCALPHA,INVSRCALPHA,0 fog=0,LINEAR,NONE,0 specular=0 stencil=0 lighting=0/2 vertexblend=DISABLE,0 clipplanes=0 wrap0=0 pointsprite=0 zbias=0 | s0 tex=1 c=MODULATE(TEXTURE,TFACTOR) a=MODULATE(TEXTURE,TFACTOR) tci=0 ttf=DISABLE
```

`FILE.counts` has a line for each event, its count and a tab before it,
in the same order. It is written every two seconds of the host's time
while events come, and when the emulator stops, so quit with `POST
/api/control/quit` or the window rather than by killing the process.

```
147756	draw v7 fvf=XYZRHW|DIFFUSE|TEX1 z=USEW,0,LESSEQUAL ...
139469	DDRAW.IDirect3DDevice7_SetRenderState(FOGTABLEMODE,LINEAR) = OK
```

The events:

- A call of DDRAW, D3D8, OPENGL32 or GLU32, as `MODULE.Function`, with
  the arguments that say what was asked and the result: `OK`, an
  HRESULT, or `-` for a function that calls the program back before it
  returns. Render and texture stage states, their values, formats,
  primitive types, vertex formats (`XYZ|NORMAL|TEX1`, or `TLVERTEX` for
  IDirect3DDevice2's vertex types) and OpenGL's enums have their names
  without the API's prefix. Other numbers are decimal, or hexadecimal
  from 0x10000. CreateSurface has the description asked for and the
  surface made; AddAttachedSurface, DeleteAttachedSurface,
  SetRenderTarget and Clear name each surface involved by its size,
  format and caps, and blits by format and caps. Calls polled every
  frame (Lock, GetRenderState) have only their result.
- What an enumeration offered the program's callback, and what the
  callback returned: `DDRAW.EnumZBufferFormats item Z16 -> OK`. `CANCEL`
  stopped the list there. These cover DirectDrawEnumerate,
  EnumDisplayModes, EnumSurfaces, EnumAttachedSurfaces, and Direct3D's
  EnumDevices, EnumTextureFormats and EnumZBufferFormats.
- KERNEL32's LoadLibrary, GetModuleHandle and GetProcAddress of 3D DLLs
  and functions, with whether they were found; GDI32's pixel format
  calls with the PIXELFORMATDESCRIPTOR asked for.
- `OPENGL32 not implemented: NAME`, a function OPENGL32 doesn't have.
- `EXECUTE STATERENDER(...)`, `STATELIGHT` and `STATETRANSFORM`: the
  states an execute buffer set (Direct3D 3 to 5).
- `draw` and `process`: the states a draw, or a ProcessVertices, used:
  the device's version (`v8` for OpenGL too, whose draws go to the same
  pipeline as Direct3D 8's), the vertex format, `z=` (ZENABLE,
  ZWRITEENABLE, ZFUNC), `alphatest=` (enable, function), `blend=`
  (enable, source, destination, BLENDOP), `fog=` (enable, table mode,
  vertex mode, range fog), `specular=`, `stencil=`, `lighting=` (LIGHTING
  and the number of lights on), `vertexblend=` (VERTEXBLEND,
  INDEXEDVERTEXBLENDENABLE), `clipplanes=`, `wrap0=`, `pointsprite=` and
  `zbias=`, then each texture stage up to the first disabled one:
  whether it has a texture, the color and alpha operations with their
  arguments, the texture coordinate index and the transform flags. Each
  different set of states is one line in `FILE`; its count is the number
  of draws that used it.

The trace only reads the machine: a run with it reaches the same
emulated state at the same emulated time as one without. It takes host
time for every call, so leave it off for timing measurements. To see
what changed between two builds, run both with the same deterministic
script and compare their counts files.

## 5. Addresses

Addresses are always hex, as in DEBUG.COM:

- `SEG:OFF` with numbers: `B800:0000`, `1000:10B`. In protected mode the
  first part is a selector, looked up in the GDT or LDT, and the offset can
  be 32 bits: `0268:100CA541`.
- `SEG:OFF` with register names: `CS:IP`, `DS:SI`, `ES:DI`, `SS:SP`, or the
  32-bit ones: `CS:EIP`, `DS:ESI`. A segment register name uses that
  register's current base.
- `lin:ADDR`: a linear address, translated through the page tables when
  paging is on.
- `phys:ADDR`, or just `ADDR`: a physical address (`B8000`, `0x12345`).

A decimal-looking number like `100` means 0x100. Breakpoints and
watchpoints are kept by physical address, so one on a paged address
follows the physical page the address mapped to when it was set. The
lists and stops name it by that address (`1F2A0`).

The pages of a Win32 program's own memory (its heaps and what it commits
with VirtualAlloc) are the exception: the built-in Windows sends them
out to its page file and brings them back at another physical address.
A breakpoint or a watchpoint on such a page is kept by its linear
address in the address space it was set in, and is named so
(`lin:00A30100`). It can be set while the page is in the page file, it
stays on the page as the page goes out and comes back, and it stops only
the process it was set in. Its name doesn't say which process that is:
`DELETE ?addr=lin:00A30100` removes the one of the running process, or
while another runs, one of the others set at that linear address. A
watchpoint reads its process's memory whichever process runs, so a
change the system makes there while another runs (a read that finishes
later, for one) stops the machine at once; a page going out or coming
back changes no bytes and stops nothing. When the process ends, its
breakpoints and watchpoints go with it, and the journal has a
`breakpoint_removed` or `watchpoint_removed` entry with `process_ended`
for each: a process started later can get the same page tables and
other code at the same addresses. A save state's load without
`strict_match` keeps them, as it keeps the physical ones, when the
loaded machine has their process, and drops those of an address space
none of its processes has, with the same journal entries after
`state_loaded`. The pages of images, stacks and views of files are kept
by physical address.

A booted Windows 95 or 98 has breakpoints of its own kind, kept by
linear address in one process (`lin:0040212B@FFFEE7A7`); see
[Processes of a booted Windows 95 or
98](#processes-of-a-booted-windows-95-or-98).

## 6. Pitfalls

- **Idle-looking traces.** A program waiting for a key loops between
  `int 16h` and `HLE INT 16h` forever. Traces taken while it waits are full
  of that loop, so filter with `cs=`, or trace only across the interesting
  action.
- **Paused inside a BIOS stub.** When `CS` is F000, execution is inside an
  emulator service stub. `step` once or twice to get back to program code.
- **Emulated time.** Timers run on emulated time, which advances with
  executed instructions at `cycles_per_ms` (see `/api/status`) and stops
  while paused. Pausing, stepping and tracing don't change when a program
  sees its timer interrupts (`HLE service 08h` or its own handler) in
  instruction terms, but a timer interrupt can arrive between any two steps.
- **Sound in a timing run.** The audio output is part of the setup: run
  every side of a comparison on the same one, and quote `audio_driver`
  from `/api/stats` with the result. Use a real device with `--mute`
  (`SDL_AUDIO_DRIVER=wasapi` on Windows), or `--audio-output null` where
  there is no device, and never `SDL_AUDIO_DRIVER=dummy` (see
  [Start the emulator](#1-start-the-emulator)). `SDL_VIDEO_DRIVER=dummy`
  and `--hidden` alone take the null output, so a timing run on a real
  device has to set `SDL_AUDIO_DRIVER` as well.
- **Measuring speed.** A frame rate measured through a run is at most the
  frame rate cap (`fps_cap`, `auto` by default: 60, and the display's rate
  for a present that waits for the retrace; CONFIGURATION.md's "Frame rate
  cap"), which holds the 3dfx card's swaps and the built-in Windows'
  presents: start a run that measures how fast a game draws with `--fps-cap
  off` (or `POST /api/fps_cap {"fps_cap":"off"}`), and check `video.fps_cap`
  in `/api/status` ("auto", a rate, or null for off) before quoting a frame
  rate. `fps_cap` in `/api/stats` (`features` has `fps_cap_stats`) counts
  what the cap did to the frames since the machine started: `shown` (the
  frames through it, without the presents it leaves to the display's
  retrace), `held` (those that waited for their turn), `late` (those that
  came after it), `reanchors` (those late enough for the turns to start
  again from them) and `dropped_ms` (the time held frames waited because of
  that). Take the difference of two readings: `dropped_ms` over the emulated
  time between them is the most a game whose logic steps once a frame ran
  slow for the cap, and `held` at 0 says the cap held nothing. `/api/stats`
  reports `mips` (host speed while executing guest code), `emulated_mips`
  (guest instructions per wall-clock second) and the decode-cache hit rate,
  averaged over about a second. Its `frame` object has the settings window's
  Stats page numbers and the emulated speed over the last quarter second:
  the game runs at full speed when `emulated_speed` (emulated seconds a wall
  second) stays near 1, `frame.fps` is the frames the program draws a second
  (the top-level `fps` counts the window's frames; a frame is a retrace
  after which the picture changed: the program's own drawing, a page flip, a
  blit to DirectDraw's primary surface, or GDI's drawing that changed pixels
  on the screen, so a repaint of the same pixels counts as none; each 3dfx
  buffer swap is one too, and on a Banshee, Voodoo3 or ToadForce each flip of
  DirectDraw's primary surface, also when two come before one retrace), and `cpu_use` is the percent of the wall time the
  emulator's main thread works (running the machine and drawing the
  picture), so 100 minus it is that thread's time to spare, on one host
  core. `audio_driver` is what played the sound during the run. Its
  `frame_times` object covers the host's last 1024 frames while the machine
  runs (about 17 s at 60 frames a second), from one start of the main loop
  to the next, waiting included: `frames` and `seconds` (how many so far,
  and how long they took), `longest_ms`, and the nearest-rank percentiles
  `p50_ms`, `p90_ms` and `p99_ms`. Use a release build and a CPU-bound
  scene, such as the Stunts intro, when comparing emulator changes.
- **Every frame's time with `/api/frames`.** For the frames of a whole
  run, such as how many took over 50 ms, ask `/api/frames?after=N` at
  least once every 1024 frames, each time with the `count` the answer
  before gave as `N`. It gives the frames after the first `N` of them,
  `ms` the wall time of each and `end_ms` the emulated time at its end;
  `first` is the number of the first one given, more than `N` if the
  ring dropped frames before they were asked for. Frames while the
  machine waits (paused, or in the settings window) aren't counted.
- **Coarse timestamps.** Trace times are sampled once per frame (about
  16 ms). Use `icount` for exact ordering.
- **Ring buffer size.** The trace ring holds 1,000,000 instructions by
  default (`--trace-capacity`). That is only a few frames of a busy
  program, so query soon after reproducing a problem.
- **Streams are for tools, not agents.** `/ws/trace` sends about 7 MB/s and
  `/ws/screen` sends PNGs. Don't pipe them into your context. Prefer HTTP
  polling, `/api/journal?wait=` long polls, or `/ws/events` for the
  journal's entries, log lines and video-mode changes.
- **Emulator gaps.** Many DOS features are incomplete; see the README. When a
  program misbehaves, the emulator is the likelier culprit. The trace plus
  the log usually shows which interrupt function or port is missing.

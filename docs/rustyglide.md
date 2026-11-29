# rustyglide renderer

The dependencies are pinned to rustyglide commit
`fba5fd8b2510b974afc18d7fd206acebc063173c`, including independently
programmed signed fog-table slopes and hardware fog rounding.

Build the normal emulator with the optional `rustyglide` feature:

```sh
cargo build --locked --no-default-features --features sdl,gl,rustyglide
```

In the configuration file, select the card and renderer:

```ini
[emulator]
voodoo=true
renderer=rustyglide
```

Start `rust-dos` normally with your game directory and this configuration.
The settings window's **3D drawn by** control also offers rustyglide in
builds with this feature. Changing the renderer takes effect immediately.
Use `renderer=software` or `renderer=opengl` for comparison.

## Display and guest memory

The renderer consumes the Voodoo card's existing drawing commands. DOS
Glide overlays, including Redguard's `GLIDE2X.OVL`, reach it through the
emulated card. The guest program and its input handling are unchanged.

rustyglide renders off screen with wgpu. Each visible frame is read back
at the card's resolution, corrected through its RGB DAC gamma table and
passed to the normal window compositor. Window resizing, fullscreen,
filters, CRT shaders, settings overlays, screenshots, video recordings and
the debug server consume that frame through their usual paths. CRT shaders
still require the `gl` feature and a working OpenGL display context.

This bridge incurs a GPU readback and a presentation upload per frame.
It does not establish a speed improvement. `voodoo_scale`, `voodoo_msaa`
and `voodoo_anisotropy` configure the existing OpenGL renderer; rustyglide
currently renders at native resolution with one sample. Its optional
`RUSTYGLIDE_HARDWARE_PIXELS=1` setting enables RGB565 storage and integer
combining, with an additional cost for blended triangles.

Guest framebuffer reads and save states continue to use Rust-DOS's
software memory and deferred rasterizer. The backend does not advertise
GPU-only 2D operations or GPU readback for guest memory. This preserves
software fallback but can require software rasterization as well as GPU
rendering when the guest reads its buffers.

## Coverage and fallback

The backend currently supports double-buffered Voodoo Graphics/Voodoo2
layouts and a subset of their command/register combinations. The earlier
headless POC exercised Redguard; the normal emulator run is described below.
It rejects Banshee/Voodoo3 scanout, stipple, alpha planes, constant-depth
modes, W-based fog, fog dithering, additive/multiplicative/constant fog
equations, detail texture factors, chroma range tests, distinct simultaneous
local/other constant colors and unsupported copy/blit commands.

On an initialization or translation error, Rust-DOS logs the reason and
continues with its software renderer. The failed backend is retried when
you select it again after another renderer, or reset the machine. A build
without the optional feature also reports software fallback if its
configuration asks for rustyglide. Deterministic runs use software even
when rustyglide is selected.

`/api/status` reports `video.voodoo.renderer` as `rustyglide` while the
mirror is attached, or `software` after fallback. Its historical `opengl`
flag is false for rustyglide. Check this status and the log when validating
output, so a software fallback is not mistaken for a rustyglide result.

The headless example remains available for isolated adapter diagnostics:
see `examples/rustyglide/README.md`. Its report describes the earlier POC's
validation, not validation of the normal emulator integration.

## Focused checks

The integration's six focused checks cover resident textures across
resynchronization, guest clipping, unsupported register modes, mip-level
coordinates, DAC channels and configuration round-tripping. The full
configuration group has 80 passing tests. Run them with:

```sh
cargo test --locked --no-default-features --features sdl,gl,rustyglide \
  --lib rustyglide -- --test-threads=1
cargo test --locked --no-default-features --features sdl,gl,rustyglide \
  --lib config::tests::
```

The dependency's GPU tests cover independent positive, negative and zero
fog slopes, and integer rounding of iterated Z and alpha. Its existing
scene fidelity and command replay tests also pass. The larger draw state
uses command capture format `RGCAP002`; older recordings are rejected.

## Normal Redguard run

Validated after the independent review fixes on Linux, using SDL 3.4.20,
Xvfb and Mesa lavapipe (software Vulkan), with the Voodoo Graphics 4 MiB
card, a dynamic CPU, 64 MiB RAM, fixed 200000 cycles and null audio. This
is an integration and output check, not a hardware GPU performance run.

An owned DOS Redguard installation loaded its Continue save in the temple.
The renderer remained `rustyglide` in status at the menu, world view,
after forward movement and turning, with the settings overlay open, and
after native capture hotkeys. No translation fallback was logged. The
640x480 world, character, HUD and textured temple were visible. The native
SDL window was resized to 800x600; a separate X11 window capture confirmed
the settings overlay over the game. Ctrl+F5 wrote a PNG and Ctrl+F7 wrote
a 41-frame 640x480 AVI. The AVI keyframe was decoded and visually
inspected. Both the rustyglide and software runs exited cleanly.

The fullscreen hotkey was exercised. Xvfb had no window manager and kept
the window at 800x600, so desktop fullscreen remains unverified. OpenGL
presentation/CRT filters, physical GPUs, Windows and macOS were not tested.

The software run used the same executable, game copy, save and configured
CPU cycles. Both showed the temple and responded to movement. The runs
were not synchronized: their animation/camera moments differ, and their
pixels are not a deterministic parity result. The older Maiko 0.2.1 temple
capture also shows the same scene, but is darker and was not made under
controlled identical settings. These checks establish a usable selectable
integration; they do not establish equality with Maiko, a speed-up over
Rust-DOS's existing renderers, or complete Voodoo compatibility. The
synchronous frame readback remains a material cost.

A preliminary run before the fog extension reached the world, logged its
unsupported fog reason once and continued in software. That verified the
failure path; it is not counted as a rustyglide gameplay result. Game
assets, captures, installed SDL files and local test scripts are excluded
from this contribution.

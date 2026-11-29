# Rust-DOS integration proof of concept

The integration lives on `feat/rustyglide-poc` in the sibling Rust-DOS
checkout. It is an opt-in headless example, not a replacement for Rust-DOS's
interactive renderer. The recorded gameplay validation uses Rust-DOS base
`56b960b05c429019fecc38a7632fe644a05c7ce9`. The contribution is based on
`95153c666d18f87d01e00b7ca065ca014500e60a` and pins the published library
source listed below.

DOS Redguard loads `GLIDE2X.OVL`, which writes to the emulated Voodoo card.
The POC consumes the card's existing mirror commands and sends translated
texture, draw, fill, framebuffer-write and swap commands to rustyglide's
wgpu renderer. The DOS CPU, memory, devices and card register emulation
remain in Rust-DOS. Rust-DOS's Windows Glide interception does not cover
this DOS-overlay path.

The original headless contribution enabled Git dependencies on
`rustyglide-core` and `rustyglide-wgpu`, pinned to library commit
`ebfc0658f7d6f1b1f4ab268262e867dccd377151`. The selectable backend now
uses a newer pin documented in `docs/rustyglide.md`. The adapter is
`src/voodoo/rustyglide.rs`; the bounded runner is
`examples/rustyglide-poc.rs`. Those files remain in Rust-DOS under its
GPL-2.0-or-later license. No Rust-DOS implementation was copied into the
permissive rustyglide library.

## Reproduce

The library is fetched at its pinned Git commit. In Rust-DOS:

```sh
cargo build --locked --no-default-features --features rustyglide-poc \
  --example rustyglide-poc --profile test
```

Use an isolated copy of an owned Redguard installation with its DOS
`GLIDE2X.OVL`. The tested overlay has SHA-256
`9dadbeb79ddaa23d6125e0a84a4f2aafaec74bf1c2c18a07f5847931d2d42b43`. The
runner takes a game directory, output directory, wall-clock duration, and
optional `continue` input sequence:

```sh
timeout 90 /path/to/cargo-target/debug/examples/rustyglide-poc \
  /path/to/game-copy /path/to/results 60 continue
```

The input sequence presses Enter after 20 seconds, holds Up at 40 seconds
for one second, and holds Right at 45 seconds for half a second. It saves
menu, continued, moved and final frame images. Timing is a test fixture; it
does not establish an interactive frame rate.

## Scope and comparison

Both runs use the same owned installation and save slot, with sound and
redbook disabled in the isolated configuration. The Maiko baseline uses
commit `ae8117e0da3af07ed751c1ab62101d702861238f` and its locked rustyglide
0.2.1 dependency, launched natively on Linux with `--skip-intro --load-save
1`. The rendering device is Mesa lavapipe. This checks compatibility in a
software Vulkan environment, not hardware GPU performance.

Unsupported adapter states return errors with the last frame and draw count.
The adapter currently rejects stipple, alpha planes, constant-depth modes,
W-based fog, distinct simultaneous local/other constant colors and
non-double-buffered layouts. It does not support Banshee memory or blits.
The mirror decodes texture data before upload, so this POC does not prove
that every card texture format or raw register equation matches hardware.

The library's optional hardware pixel mode is a separate compatibility
setting. It is not a bit-exact Voodoo emulator. Menu output alone is not
sufficient evidence of gameplay parity with Maiko.

The saved images contain raw framebuffers before DAC gamma correction or
window scaling. Maiko's capture reads its RGB565 LFB view; the default POC
reads RGBA8. Small color differences are therefore expected even when the
draw behavior matches. The POC currently does not apply the mirror's CLUT to
its saved images. Its `vga-diagnostic.png` is a VGA diagnostic, not a
capture of Rust-DOS's Voodoo software renderer.

## Library verification

All workspace tests pass with `RUSTYGLIDE_REQUIRE_GPU=1` on lavapipe. This
includes Glide 2/Maiko ABI regressions, Glide 3 conversion/state tests,
independent RGB gamma presentation, split even/odd mipmaps, RGB565 LFB
writes, overlapping blended triangles, and capture/replay of all 21 feature
scenes with byte-identical replay output. Formatting, workspace clippy with
warnings denied, core boundary and cargo-deny checks pass. Cargo-deny emits
two warnings for unused existing license allowances.

A fresh example `cargo check --locked` on the contribution base passes
with the published Git dependencies and the `rustyglide-poc` feature.

The targeted Rust-DOS example clippy check passes with four warnings in
unchanged upstream code. The adapter and runner have no lint warnings.

## Integration defect found during the game run

The first gameplay run repeated and cropped the candle, sword and compass
textures. The mirror's `first_level` is an integer mip index, while its LOD
bounds use 8.8 fixed point. Treating both as 8.8 made uploaded smaller mips
use the wrong coordinate scale. An isolated conversion correction restored
the HUD and temple view. A regression first failed at level 2 with four
times the intended UV coordinates, then passed after the fix.

The shared adapter now lives in `src/voodoo/rustyglide.rs`, used by both
the normal emulator and this example. Its dependencies are optional and
enabled by `rustyglide`; `rustyglide-poc` enables that feature as well.

## Observed result

The final corrected executable completed its 60-second run with exit code 0
and the DOS CPU still in `Running` state at the bounded stop. It sent
142,308 draw commands and 1,960,455 vertices through rustyglide, with a peak
process RSS of 339,759,104 bytes. Mirror frame/batch counts are not
presented frame rates.

The run loaded the original temple save through Continue, drew the
character, world geometry, textures and HUD, then responded to forward
movement and turning. The corrected candle count, sword and compass match
the Maiko baseline visually. The saved pre-movement views show the same
scene; the moving NPC and camera positions differ with runtime timing. An
earlier isolated correction run also reached the priest interaction prompt.
The final movement capture faces the altar after turning.

The source save still has SHA-256
`73efcaaea00d2721cbd01bf223a2e00abed0eb2c464d51a0a9554e73b35e9960`, matching
the original installation. Original assets and saves were preserved.

The final POC build, example regression, formatting and targeted clippy
checks pass. Clippy reports four warnings in unchanged upstream code.

This establishes that rustyglide can render real DOS Redguard inside
Rust-DOS through the mirror boundary. It does not establish complete
Redguard compatibility, parity across games, hardware accuracy, interactive
window behavior or performance parity with Maiko. An optional wgpu backend
is a concrete collaboration proposal; broad replacement of Rust-DOS's
renderer needs further register coverage and representative benchmarks.

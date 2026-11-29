# Headless rustyglide diagnostics

For the selectable backend in the normal emulator, see
[docs/rustyglide.md](../../docs/rustyglide.md).

This headless POC sends the Voodoo card's mirror commands to rustyglide's
wgpu renderer. DOS Redguard's `GLIDE2X.OVL` reaches the emulated card;
Windows Glide interception does not cover that route.

The optional `rustyglide-poc` feature enables Git dependencies pinned to
`fba5fd8b2510b974afc18d7fd206acebc063173c` in michidk/rustyglide. A
sibling checkout is not required. Build and run:

```sh
cargo build --locked --no-default-features --features rustyglide-poc \
  --example rustyglide-poc --profile test
timeout 90 /path/to/target/debug/examples/rustyglide-poc \
  /path/to/isolated-game-copy /path/to/results 60 continue
```

Use an owned Redguard installation with the DOS Glide overlay and a valid
Continue save. The example presses Enter at 20 seconds, Up at 40 seconds
for one second and Right at 45 seconds for half a second. It saves raw
framebuffers before gamma correction and window scaling. Keep game
assets and captures local.

Run the mip-coordinate regression with:

```sh
cargo test --locked --no-default-features --features rustyglide-poc \
  --example rustyglide-poc
```

Unsupported register combinations return errors. The adapter handles
standard double-buffered Voodoo layouts and is not a complete replacement
for the existing renderer. The example does not open an interactive
window or establish performance parity. The adapter remains under this
repository's GPL-2.0-or-later license.

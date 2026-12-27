# Building Rust-DOS

Most players download Rust-DOS from the
[releases page](https://github.com/dividebysandwich/rust-dos/releases),
and the [README](../README.md#start-here) says how to start. Build it
from source to play with fixes and features that main has and no release
has yet, or to work on Rust-DOS and run its tests and benchmarks.

## The program

Install Rust and SDL3's development files (`libsdl3-dev` and
`libasound2-dev` on Debian 13 and Ubuntu 25.04 or later, `sdl3` on Arch,
`SDL3-devel` on Fedora, `brew install sdl3` on macOS; older
distributions have none, and need SDL3
[built from source](https://wiki.libsdl.org/SDL3/README-cmake)), then:

```sh
cargo build --release
./target/release/rust-dos -d ~/dos
```

On Windows (MSVC), take SDL3's Visual C++ development package,
`SDL3-devel-<version>-VC.zip` from
[SDL's releases](https://github.com/libsdl-org/SDL/releases) (CI builds
with
[3.4.20](https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-devel-3.4.20-VC.zip)),
unpack it, and add its `lib\x64` to `LIB` so the linker finds `SDL3.lib`.
With 3.4.20 unpacked to `C:\`:

```powershell
$env:LIB = "C:\SDL3-3.4.20\lib\x64;$env:LIB"
cargo build --release
```

To run the program, put `SDL3.dll` from the same `lib\x64` next to
`rust-dos.exe` (in `target\release`) or on `PATH`. `cargo test` starts the
debug build in `target\debug` too, so put the DLL on `PATH` for the tests.

While you work on the code, `cargo build --profile quick` rebuilds much
sooner after an edit, but the program runs slower than a release build.
It writes to `target\quick` ("Choosing a build profile" in
[llm-debugging.md](llm-debugging.md)).

### Linux with musl

On a distribution whose C library is musl, such as Alpine, rustup's Rust
links programs statically, which leaves SDL no way to load its video and
sound drivers and can't make the libretro core at all. Turn that off:

```sh
export RUSTFLAGS="-C target-feature=-crt-static"
cargo build --release
```

Alpine 3.22 and later have SDL3 (`apk add build-base sdl3-dev
alsa-lib-dev`). The release's `-musl` packages are built with
`packaging/linux/musl/build.sh` and checked with `smoke.sh` beside it,
each in an Alpine container of its own. Their first lines give the Docker
commands, which work on any system with Docker. CI runs both for a
release, on pushes to main, and on pull requests that change the
manifests, `build.rs`, the packaging or the workflows, or that have the
`full-build` label, once they are marked ready.

## Tests and benchmarks

`cargo test` runs the tests. CI runs them with
[cargo-nextest](https://nexte.st) (`cargo install cargo-nextest --locked`,
then `cargo nextest run`), which runs each test in a process of its own and
times it. The tests in `tests/` are seven programs, one for each folder,
and a test's name starts with its file's:
`cargo nextest run --test dos shell_tests::` runs those in
`tests/dos/shell_tests.rs`. A few tests host a LAN relay or look for one by
broadcast, on all of the computer's network interfaces; if your firewall
asks about them on every run, `cargo test-local` skips those few (with
nextest, add `--features skip-host-network-tests`).
`cargo bench` runs the benchmarks ([benchmarks.md](benchmarks.md)).

## For a Linux distribution

A distribution's package is built with the `distro` feature alone:

```sh
cargo build --release --no-default-features --features distro
```

That leaves out:

- The settings window's downloads of files that aren't free software
  (`downloads`): the AWE32's ROM, the Sound Canvas's ROMs and 3dfx's
  `GLIDE2X.OVL`. Rust-DOS works without them, and users can still put
  their own copies in place, where
  [CONFIGURATION.md](../CONFIGURATION.md) says. That's meant for
  archives such as Debian's *main*, whose packages may not need anything
  that isn't free.
- The Gravis Ultrasound's patch set (`gravis-patches`), which has no
  licence that lets others distribute it. Users can put their own copy in
  Rust-DOS's `ultrasnd` folder. General MIDI plays with the system's
  SoundFont, so the package should recommend one: on Debian
  `timgm6mb-soundfont | sf2-soundfont-gm`. The sources compile with
  `crates/gus/assets` deleted.
- The features that need crates Debian doesn't have, or has only in an
  older version: VR headsets (`vr`), PDF and JPEG manuals (`manuals`), CHD
  images (`chd`) and 7z archives (`sevenz`). Each can be added to
  `--features` where its crates are packaged.

The check for a newer version at startup is off by default in this build,
as the distribution brings its users the new versions.

`rust-dos --version` names the commit in a build from a release's source
archive too: git writes it into `src/source_commit.txt` when it makes an
archive, as GitHub's downloads and `git archive` do. In a tree copied some
other way, put the commit's full hash into that file. The build reads it
only when git has no commit for the source itself. In a repository made for
the package, `--version` names that repository's commit, so build from a
copy without its `.git` to name Rust-DOS's.

The file differs between a git branch, which has git's placeholder, and an
archive. So where a Debian package's branch has a release merged in and its
orig tarball is that release's archive, `dpkg-source` stops with
`unexpected upstream changes`. This line in `debian/source/options` makes it
skip the file, and the source package keeps the tarball's, with the commit:

```
extend-diff-ignore = "^src/source_commit\.txt$"
```

CI builds this only for a change to the manifests, the downloads, the
Ultrasound's patches or its own workflow, so other changes can break it
unnoticed: try the build before you package a version.

Debian builds packages without the network, and from its own packages of
the crates where it has them. `python3 tools/debian_crates.py`, run on
Linux, lists the ones it lacks or has in another version. The source
package can carry those itself, in a tarball of its own beside
Rust-DOS's, as Debian's
[lightning-matrix](https://sources.debian.org/src/lightning-matrix/)
does. They don't belong in this repository. To keep them few, Rust-DOS
takes a range of versions of some crates, with the older ones that
Debian has. The crates in `vendor/` are changed copies that no package can
replace yet ([vendor/README.md](../vendor/README.md)).

Cargo resolves all that the manifests name before it compiles anything,
whatever features are on. So a build from Debian's crates alone stops
with `no matching package named ... found` for a crate that only a feature
left out, another system, or the tests and benchmarks need. The tool lists
those that Debian lacks last. The package's patches can take them out of
the manifests.

`src/win32/gdi32/truetype.bin`, the sizes and widths of the built-in
Windows' Arial, Times New Roman and Courier New, is made from
`truetype.txt` beside it. A package can make it again before the build,
with `python3 tools/truetype_metrics.py`, which needs only Python's
standard library. The result is the same file.

## The browser version

`web/` builds Rust-DOS for the browser as a WebAssembly module and a page
that runs it, in `web/www`. It needs the `wasm32-unknown-unknown` Rust target
and the `wasm-bindgen` program in the version `web/Cargo.lock` has (the build
script says which); `wasm-opt` is used if it is installed.

`cd web && cargo test --locked` tests the browser module. With Node.js
installed, `node --test web/tests/shader.test.mjs` tests the page's shader
uploads, overlays and fallback handling without opening a browser.

```sh
rustup target add wasm32-unknown-unknown
./web/build.sh
python3 -m http.server -d web/www
```

Then open http://localhost:8000/. `web/www` is the whole site, for any web
server that serves `.wasm` as `application/wasm`. The build also writes
gzipped copies of the module, `pkg/rust_dos_web_bg.wasm.gz` and
`pkg/rust_dos_web.js.gz`. The page downloads the `.wasm.gz`, about half
the size, and unpacks it itself, with the plain `.wasm` as the fallback,
so a server needs no compression set up. Using the page is described in
[REFERENCE.md](../REFERENCE.md#running-in-a-browser).

## The libretro core

`libretro/` builds Rust-DOS as a [libretro](https://www.libretro.com/)
core, with no SDL needed:

```sh
cd libretro && cargo build --release
retroarch -L target/release/librust_dos_libretro.so ~/game-files/keen.zip
```

[libretro/README.md](../libretro/README.md) has the details.

## The Linux Flatpak

The release workflow packs each Linux `-compat` tarball as a Flatpak,
without compiling Rust-DOS again. With `flatpak` and `flatpak-builder`
installed, the same script does it locally:

```sh
packaging/flatpak/build.sh rust-dos-<version>-linux-x86_64-compat.tar.gz rust-dos.flatpak
```

A release goes out without the Flatpak when its job fails. To add it
afterwards, fix the cause on main, then start the *Flatpak for a release*
workflow there with the release's tag, from the Actions page or with:

```sh
gh workflow run flatpak.yml --ref main -f tag=v1.10.2
```

It packs the release's own tarballs with main's `packaging/flatpak`, and
adds the files to the release, over any that are there. v1.9.4 is the
oldest release it can pack: the tarballs before it lack files that the
Flatpak installs.

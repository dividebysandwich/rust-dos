## What's Changed

### Kudos to our bug reporters

<!-- The authors of the issues the merged pull requests address, other
than the maintainers, with what each reported. @login for GitHub users,
the plain name for others. -->

Big thanks for their reports and requests to:

* @Ric-82: Star Trek: Deep Space Nine: The Fallen on the Voodoo3 in
  RetroArch

### Breaking changes

<!-- What a user of the last release has to act on: save states that
don't load, renamed or removed settings, changed defaults, flags, core
options, gamepad mappings, debug server API. What changed, what to do,
the pull request. Leave the section out when nothing breaks. -->

* `--import` of a DOSBox configuration turns `cycles=max` into rust-dos's
  `cycles=auto`. Profiles imported earlier keep `max`: import them again, or
  set `cycles=auto` in them by @kibertoad in
  https://github.com/dividebysandwich/rust-dos/pull/3110

### Highlights

<!-- At most 6 mechanisms users meet across programs, a paragraph each;
games appear only as examples (SKILL.md, step 5). -->

#### The Voodoo3 on the GPU in RetroArch

The libretro core draws a Banshee or Voodoo3 with RetroArch's OpenGL, its
desktop, overlay, cursor and 2D operations included, where it drew them on
the processor. Star Trek: Deep Space Nine: The Fallen on the Voodoo3 runs
171.4% faster in RetroArch.

Added by @kibertoad in
https://github.com/dividebysandwich/rust-dos/pull/3105 and
https://github.com/dividebysandwich/rust-dos/pull/3136

### Hardware emulation

#### Timing and speed

<!-- Speed changes and what decides the emulated speed, with the
measured gain from the pull request. -->

* VESA: a page flip converts only the rows whose pixels changed (The Sims
  19.4% less host time) by @kibertoad in
  https://github.com/dividebysandwich/rust-dos/pull/2947

#### Improved hardware support

<!-- Devices behaving closer to the real ones. More #### subsections
when the material calls for them. -->

* VGA: the pixel panning is latched at the end of the vertical retrace, as
  on a real VGA (Jungle Jack no longer jumps back and forth as it scrolls)
  by @kibertoad in https://github.com/dividebysandwich/rust-dos/pull/3132

### DOS and Windows

<!-- DOS, the shell, the BIOS services and the built-in Windows' DLLs,
by area. -->

* WINSPOOL: EnumPrintersA lists the built-in printer by @kibertoad in
  https://github.com/dividebysandwich/rust-dos/pull/3009

### Games fixed and optimized

<!-- One #### per game, bullets of what was fixed and what the player
sees. -->

#### Thief Gold

* DirectShow's video renderer in the graph (the intro film plays through the
  game's own renderer) by @kibertoad in
  https://github.com/dividebysandwich/rust-dos/pull/3117

### Other changes:

<!-- Docs, command line, debug server, test scenes, tests, tools, CI and
agent instructions, grouped. -->

* Tools: `tools/icount.py program` takes `--config` and `--fresh` by
  @kibertoad in https://github.com/dividebysandwich/rust-dos/pull/3024

**Full Changelog**: https://github.com/dividebysandwich/rust-dos/compare/v<previous>...v<version>

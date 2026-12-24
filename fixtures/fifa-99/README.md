# FIFA 99

The USA edition, Rev 1, with the 1.11 patch from its own disc installed.

## Setup

- `disc` is the CUE sheet of the disc, with its raw BIN beside it.
- `installed` is C: from the built-in Windows 98 SE. Start with an empty
  writable folder and a `svga_voodoo3`, run `AUTORUN.EXE` of the disc and
  take English and the typical installation, with Register Later. Then run
  `FIFA99~1.EXE` in the disc's `PATCH` folder, and `3dsetup.exe` in the
  game's `setup` folder: take 3dfx Voodoo3 and 1024x768. As installed, the
  game draws in software. Don't play from this folder: the game keeps
  its saves in `user` there, and `files.json` doesn't check for them. The
  plan uses an overlay on this folder.

`REGISTRY.REG` isn't in `files.json`, since it also holds the built-in
Windows' own keys, which change from build to build. It has the card and
the resolution that `3dsetup.exe` was given, so another choice there gives
other pictures.

## A match

    python fixtures/run.py fixtures/fifa-99/match.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

The plan skips the opening film, starts a friendly match and lets the
players' entrance and the match's first minutes run. It chooses no side on
the controllers page and sends no input after it, so it doesn't show whether
the controls work in a match. The menus are 640x480 and the match is
1024x768, both through Glide. The menus move, in a short cycle of pictures,
and each wait is for one of them. At the plan's speed the film leaves out
every second line, as the game does on a slow processor. The black edges
around the nearest spectators are the game's: it draws them opaque, with an
alpha test that passes the filtered edge.

## Results

From power-on on main 68c2bb524, a Windows build with XXH3-128
`53f81b40afd726b632f933cf2974ae78`, the same in two runs. Main 7f59f07dd meets every
wait too, at slightly other times.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 25000 | 25000000003 | 3715827893 | `096738980a586ea27abef5b4205ddd73` | `6278b54f29b852fe1b96385225be32bc` | 16795 |
| title+1000 | 26280000003 | 3905513166 | `3ac83f2024b789a8d381e246a7fe1315` | `6278b54f29b852fe1b96385225be32bc` | 25178 |
| menu+1000 | 29160000003 | 4335117035 | `2598f7b3498870c339ca0ef9f2ee30c9` | `6278b54f29b852fe1b96385225be32bc` | 14310 |
| teams+1000 | 31030000003 | 4613309485 | `fca67aee7377bffdcde357111dd83e99` | `6278b54f29b852fe1b96385225be32bc` | 18645 |
| stadium+1000 | 32900000003 | 4891208637 | `f46d28c5546b7a87bd25975318a199ef` | `6278b54f29b852fe1b96385225be32bc` | 24815 |
| controllers+1000 | 34840000003 | 5180074825 | `cde9100ef7f5d62361472e3289c1f2f3` | `6278b54f29b852fe1b96385225be32bc` | 29372 |
| match+5000 | 54174104123 | 7860295385 | `f6335b36e485224b490484f99d562018` | `de7d50d7d04d6bac8d8a9745b5fc58bf` | 26245 |
| match+25000 | 74174000003 | 10199862117 | `456ea6dc1a25e3fb5e47f21751228151` | `de7d50d7d04d6bac8d8a9745b5fc58bf` | 31709 |
| match+45000 | 94174000003 | 12375707945 | `63a27c85a7916d6eb644a20d8c61b015` | `de7d50d7d04d6bac8d8a9745b5fc58bf` | 32767 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 25280000003 | 3755550094 | 200 |
| menu | wait_frame | 28160000003 | 4185128833 | 1800 |
| teams | wait_frame | 30030000003 | 4463320575 | 760 |
| stadium | wait_frame | 31900000003 | 4741218675 | 760 |
| controllers | wait_frame | 33840000003 | 5030086160 | 830 |
| match | wait_mode | 49174891936 | 7278134064 | 14224 |

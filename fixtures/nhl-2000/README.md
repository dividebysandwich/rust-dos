# NHL 2000 (1999)

## Release and setup

The USA alternate rerelease CUE/BIN has one `MODE1/2352` track and
the volume `NHL_2000`. The game executable version is unknown.
Mount the original CUE read-only on D: and install from
`D:\AUTORUN.EXE` on the built-in Windows 98 SE. Choose Typical and
the default destination and program group. Accept the desktop
shortcut, acknowledge the DirectX version message, choose Register
Later, and finish setup. Use the resulting drive before starting
the game for the first time.

- `--arg installed=DIR` is the C: folder from setup, with
  `Program Files\EA SPORTS\NHL 2000` and `REGISTRY.REG`.
  The runner makes a writable copy.
- `--arg disc=FILE` is the original CUE sheet with its BIN beside it.
  Leave the disc mounted for the game's own CD check.

The scene uses built-in Windows 98 SE, Voodoo3 with its software
renderer, Pentium II, 128 MB and a US keyboard. It starts at
2000-01-03 12:00:00 with 100000 cycles.

## Scene: opening

    python fixtures/run.py fixtures/nhl-2000/opening.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

`NHL2K.EXE` starts from power-on. The plan skips the rest of the
movie with Esc at 25 s, selects Exhibition at 40 s, and assigns the
keyboard to Dallas. Buffalo at Dallas starts after the lineup
screen. At 118 s the skaters are moving near center ice. The plan
switches skaters and holds Right, then stops at 130 s.

The 640x480 rink, skaters, reflections and boards draw through
the built-in GLIDE3X.DLL. The plan checks the Voodoo3 renderer and
collects triangle counts, bus writes and Win32 call counts. The
triangle counter rises from 3,906,728 to 5,260,252 between 118 and
130 s: 1,353,524 triangles during 12 emulated seconds of play.

### Results

Release build: `f60ed916b33cf9e61c713418b7add1e593f50e8e`.
The shared Windows executable's XXH3-128 is
`1aaf849a001b7a91a46cfbaf09c59cda`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 25000 | 25000000000 | 2042098722 | `66e64fddd185388ba35547ca43d08301` | `136ec68b2498ec1b867d2413579663b4` |
| 34000 | 34000000000 | 2939856384 | `4d1838b413ba6dab51a632adbb59fe2b` | `2ed167eebdecf697caf843af42b1caa3` |
| 40000 | 40000000000 | 3433094327 | `f315b1afe98b0fb57e09235b35b7230d` | `20e0a5bbd64e6a41f1db75e9ee0131b3` |
| 46000 | 46000000000 | 3970562842 | `ee1386ac50947f903da059dc82c1872e` | `182e827693bf0d9e09ace3e4f9f41b04` |
| 52000 | 52000000000 | 4511884765 | `ccb3e79c8b686e2139fe88c0ae9f6e80` | `32b18e8fd53c7f99f3e55bb09011d037` |
| 58000 | 58000000000 | 5050423597 | `e8b13aa38900d6a3b33e37e56d0fe9db` | `3406dea582b58c50356fd021aac47a43` |
| 90000 | 90000000000 | 8069011966 | `d17b101d650bd424e97a0ad4deab7f4b` | `aa37d06202d7a9d5f38adf61a64dcfe2` |
| 118000 | 118000000000 | 10836669183 | `2226da9e56b75d7ad60ae2a28b06bd06` | `5fcaaa4543cd6ec3d3ba1f6e8fa3b2db` |
| 130000 | 130000000000 | 12033987772 | `aa2cb188e6747269090cd797d8d027fd` | `0ea471294870ca5cdcb2ec6e78a65002` |

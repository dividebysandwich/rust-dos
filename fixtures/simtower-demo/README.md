# SimTower demo

## Release and setup

The scene runs the setup of the Windows demo of SimTower. Its version is
unknown, and nothing has to be installed. The XXH3-128 of each of its 28
files is in `files.json`. `--arg demo=DIR` is a folder that has those
files, unpacked from the demo's archive, in `SETUP`. It is C: in the
machine. `files.json` doesn't check that nothing else is there, so look
at the folder before a run.

## Scene: setup

    python fixtures/run.py fixtures/simtower-demo/setup.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg demo=DIR

- **What it runs:** `C:\SETUP\SETUP.EXE`, the 16-bit Microsoft Setup.
  The plan leaves it again: Tab at 8 s and Enter at 9 s for Exit, Tab at
  12 s and Enter at 13 s for Exit in the question that follows, and Enter
  at 16 s for OK. The last stop is at 20 s.
- **Setup:** `svga.conf`, the built-in Windows 98 SE on `svga` (checked
  at every stop), with the default processor and memory (a 486 and
  16 MB), and the folder as C: with an overlay. 100000 cycles, from
  1998-12-01 12:00:00.
- **What it reaches:** the end of a 16-bit task while another one runs,
  after USER has made windows. `SETUP.EXE` runs as the task BOOTSTRP,
  and DSHELL starts after it and ends first. The emulator's log has this
  order: BOOTSTRP's `[W16] Task ... starts` line and its
  `USER.CreateWindowEx`, DSHELL's start and two `USER.CreateWindow`
  calls, DSHELL's `[W16] Task ... ended with exit code 0`, and then
  BOOTSTRP's. A task's lines have the same number in hex, and only the
  start has the name. `compare.py` doesn't compare logs, so look for the
  lines in both runs. From reading the code, such an end goes through
  `user32::destroy_thread_windows`. The log doesn't name that call. At
  20 s the prompt is there, and `SETUP.EXE` has ended with code 0
  (`last_exit` in the named answers).
- **Limits:** the log doesn't show whether another task's message was
  waiting when DSHELL ended, so the scene doesn't show what becomes of
  one. The scenes of Civilization II: Multiplayer Gold Edition have that.
  Nothing is installed.

### Results

Build: main at bed989ed. Two runs gave the same results, with the runner
at 51554a18, which sets `RUST_DOS_VOODOO_THREADS` to `0`. One run of
3f6e2f3c gave them too. All three logs have the four task lines in the
order above. `cargo -v`'s output for each build shows that cargo compiled
all 22 workspace packages from a checkout of that commit, with none
`Fresh`, and that it compiled `src/lib.rs` and `src/main.rs`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 6000 | 6000000000 | 596293952 | `f7451b7f28b5b57468d911fb9008a52a` | `7b23e0675d12dc970d222b1105c5baec` |
| 8000 | 8000000000 | 796291252 | `f7451b7f28b5b57468d911fb9008a52a` | `7b23e0675d12dc970d222b1105c5baec` |
| 9000 | 9000000000 | 896289552 | `2ce2535f32ff1c3ed1c4507ed38b0354` | `7b23e0675d12dc970d222b1105c5baec` |
| 10000 | 10000000000 | 996269719 | `84762f855313e4195935f478e9a3dc3d` | `7b23e0675d12dc970d222b1105c5baec` |
| 12000 | 12000000000 | 1196267019 | `84762f855313e4195935f478e9a3dc3d` | `7b23e0675d12dc970d222b1105c5baec` |
| 13000 | 13000000000 | 1296265319 | `d23afaaf58e6d7faa936b404f190da86` | `7b23e0675d12dc970d222b1105c5baec` |
| 15000 | 15000000000 | 1496017580 | `975a5a2a33f07431357c0bfa3a2feafa` | `7b23e0675d12dc970d222b1105c5baec` |
| 16000 | 16000000000 | 1596016230 | `975a5a2a33f07431357c0bfa3a2feafa` | `7b23e0675d12dc970d222b1105c5baec` |
| 20000 | 20000000010 | 1597089930 | `1ff8c2dd21108ebeddc17337bb74b351` | `801728802581b2d0fc3465832d946392` |

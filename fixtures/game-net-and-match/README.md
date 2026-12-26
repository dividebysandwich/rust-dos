# Game, Net & Match! (1998)

## Release and setup

Blue Byte's European CD, version 1.02d. It is installed with the disc's own
setup on the built-in Windows 98 SE, in the default folder,
`C:\Bluebyte\GAME, NET & MATCH!`, with the 3dfx renderer (`3dfx=1` in
`GNM.Ini`). `game-net-and-match-demo` has the demo.

- `--arg game=DIR` is the C: drive with that install. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc=FILE` is the CD's image, which is D:.

## Scene: glide-menu

    python fixtures/run.py fixtures/game-net-and-match/glide-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `GNM.EXE` from `[autoexec]`, on an 800x600 desktop. The
  plan leaves the film with Esc and waits for the main menu's picture. It
  moves the pointer into the lower right corner and then onto Exit, clicks
  it, waits for the credits, clicks once more and waits for the prompt.
- **What it shows:** the menu's pointer, a racket, goes out of the picture
  at the lower right corner. A build whose screen stays 800x600 while Glide
  shows 640x480 stops it at the left edge of the Start button. The last
  picture is the prompt after the game's end.
- **What it reaches:** `grSstWinOpen` without a window at 640x480, and
  `grGlideShutdown` while the window is shown, both on a desktop of another
  size (`src/win32/glide/window.rs`).
- **Setup:** `voodoo3.conf`, a Voodoo3 that draws in software. 150000
  cycles, from 1998-11-01 12:00:00.

### Results

A quick build of 356b40e41. Main (d41add52a) gives the same.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 12000 | 12000000003 | 834284501 | `b516839ea19fa1864394aa77d390098c` | `883eda312a9c62d1ffd70343cd7976c1` | 32512 |
| menu+2000 | 14080000450 | 965054314 | `559cf7edc5bb15af5560562362d9dfec` | `f8c41590cd363a57890be35fa9fbdd1a` | 16384 |
| menu+3000 | 15080000603 | 1025084000 | `a20409f455819064f415b48d87200a91` | `952b626b771868859845d587c30b8537` | 16384 |
| menu+4000 | 16080000863 | 1094125836 | `b4b33dfc2a61283e3854ca3d55ad2a03` | `c2e562d4a8b7190431a1506aa9e052af` | 16384 |
| credits+1000 | 17250000003 | 1252266627 | `87fe19c26a2cb4d40898d9b4278579e7` | `f55584cd9ea6338908efe734a3077af0` | 16384 |
| prompt+1000 | 18390000010 | 1271415254 | `87aaf28eaf2c36a9cbab78f7c077fd02` | `2ec7315c93d603a0a054e61119c701b0` | 16384 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 12080002463 | 839359763 | 0 |
| credits | wait_frame | 16250000970 | 1110075481 | 60 |
| prompt | wait_frame | 17390000010 | 1271414020 | 30 |

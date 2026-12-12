# Civilization II: Test of Time

## Release and setup

The disc is the Hasbro Interactive CD of 1999 (a `.cue` and one `.bin`).
The game was installed from it on rust-dos's built-in Windows 98 SE:
Typical setup, the default folder, DirectX Media 6 from the disc, no
DirectX 6 drivers, no registration. No patch is applied. Nothing else was
checked to tell which release it is.

- `--arg game=DIR` is the installed C: drive, with an overlay. Its
  `civ2.exe` and `Intro.dll` are in `files.json`.
- `--arg disc=FILE` is the `.cue`, as D:. It and its `.bin` are in
  `files.json`.

`s3.conf`: the built-in Windows 98 SE, `svga_s3`, `pentium_ii`, 128 MB.
150000 cycles, from 1999-11-01 12:00:00. `[autoexec]` starts `CIV2.EXE`
from its folder.

## Scene: intro

    python fixtures/run.py \
        fixtures/civilization-2-test-of-time/intro.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

No input. Shots every 4 s from 10 s to 90 s cover the MicroProse logo and
the intro film. Both are Indeo 5 films that the game plays into an 8-bit
DIB, after ICM_DECOMPRESS_GET_PALETTE and ICM_DECOMPRESS_SET_PALETTE
(#3942). On builds without #3948, those calls fail and the films show in
posterized, wrong colours. With it, they show in their own colours.

Results on rust-dos 2ea3382e6 (#3948's branch). Main bc83f6175 differs in
the picture at all 21 stops, with the same instruction counts.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10001266270 | 1206266978 | `87f5193f04777473064e7f713404e4fa` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 22521 |
| 14000 | 14001267343 | 1618367643 | `d3965d43b223441a50a1c3587c3652d8` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32746 |
| 18000 | 18001266663 | 2030468045 | `3d111c8aa44af8b5160dd686300b946c` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 8700 |
| 22000 | 22001265863 | 2442568429 | `e596ee9c630aa03dd5a1cd659ffee533` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 18932 |
| 26000 | 26001267030 | 2854669108 | `cd0a9a96d863d538b5a748104aada530` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32502 |
| 30000 | 30000000003 | 3271686716 | `9865b2dde3bfe0b6fa8d5e26acf1b2d9` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 22010 |
| 34000 | 34000000003 | 3715084780 | `6efb2df3346b717e1ea9efa11dcef05e` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 17152 |
| 38000 | 38000000003 | 4158482956 | `a31a559bf6cf404c56b9c3fb75330eaa` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 16640 |
| 42000 | 42000000003 | 4601881020 | `f5ea920364e1496df87a3359a713e9a3` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 18135 |
| 46000 | 46000000003 | 5045279084 | `ec9725e74b30aef096cb683a60421d38` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 21840 |
| 50000 | 50000000003 | 5488677148 | `fddc7b7da002ba6b719d7b7450ce1019` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 28272 |
| 54000 | 54000000003 | 5932075212 | `30d9d4737809f02fa07f99311a581c20` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 29468 |
| 58000 | 58000000003 | 6375473388 | `b74530bc4398df6e1124902204da4f14` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 21127 |
| 62000 | 62000000003 | 6818871452 | `6b07c07f98d5001361c383a38861efb0` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 19294 |
| 66000 | 66000000003 | 7262269516 | `ffd8a5c4eaae5d540eeb068f260f615a` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 24550 |
| 70000 | 70000000003 | 7705667580 | `2d3349030af624660ac6d1626843b89b` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 23464 |
| 74000 | 74000000003 | 8149065644 | `9dca2c87dadec947da5dd2b0396477a9` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 18391 |
| 78000 | 78000000003 | 8592463708 | `b13626ce499e079ee0c75770a495a787` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 20802 |
| 82000 | 82000000003 | 9035861884 | `720107ca5d1fd01e8ae89bc6b4264a89` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 18647 |
| 86000 | 86000000003 | 9479259948 | `b9d2611b86cd323e19d8803e1010cd8b` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 16343 |
| 90000 | 90000000003 | 9922658012 | `1a953b46df1517b5658357d4fad7e5bf` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 17367 |

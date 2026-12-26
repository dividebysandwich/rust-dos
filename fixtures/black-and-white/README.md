# Black & White (2001)

## Release and setup

The USA rerelease CD, as a Redump bin/cue, installed with its own setup
on the built-in Windows 98 SE. Its version is unknown. `files.json` has
the XXH3-128 of `runblack.exe`, the install's `REGISTRY.REG` and the
disc.

- `--arg game=DIR` is the installed C: drive's folder, with
  `Program Files\Lionhead Studios Ltd\Black & White` and `REGISTRY.REG`.
  It is C: in the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

From 56a379298 (#3163) until #3323 was fixed, main failed the game's
reads of the first track's pregap, and the game took a page fault
before 60 s and exited to the desktop. Its results below are from the
last main before that, and the fix's branch repeats them at every stop.

## Scene: prologue

    python fixtures/run.py fixtures/black-and-white/prologue.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `RUNBLACK.EXE` from power-on. Escape every 10 s
  from 20 to 70 s through the intro films, the made-up name `abc` at
  90 s and Enter at 95 s. Stops every 5 s from 150 to 300 s.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop), `pentium_ii`, 256 MB.
  150000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the in-engine prologue from 150 s: three figures on
  the path through the palms, then the night sky by 300 s.
  `RUNBLACK.EXE` still runs at the last stop.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: #4586 at 46197e77f. Runs from power-on on it and on four
earlier commits of #4586, before and between its changes to the socket
events, gave the same lines at every stop.

These results replace those of b469c77ba, the last main before #3163.
Since adc801cee the built-in WSOCK32 makes the game's UDP socket, as
Windows 98 SE does, and the game's multiplayer library then calls
`WSAEventSelect`, which main before #4586 lacked: `RUNBLACK.EXE` ended
at about 30 s. The stops to 40 s give the answers of b469c77ba; from
50 s on, the answers, the counts and the pictures differ, as the game
now runs with its socket and the emulator has changed since. The
scene reaches the same places: the prologue from 150 s and the night
sky by 300 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000010 | 2581227184 | none | `2b9b70696deb4676418277d2a4b7c32f` | 0 |
| 30000 | 30000000003 | 2912433522 | none | `2e0357ae49238bf2ae20c60725bf1056` | 3331 |
| 40000 | 40000000003 | 4315504631 | none | `ad2827218fbfd64bd53dcf34d9a2fc91` | 15812 |
| 50000 | 50000000003 | 5705818531 | none | `4a314ea36af419a1673d6f7b6a4f8bb1` | 9282 |
| 60000 | 60000000003 | 7193220263 | none | `3aa8fc5e75110e51654fdd3846bc2159` | 0 |
| 70000 | 70000000003 | 8678102145 | none | `640bfb3b2f745199c7e7219b283ee30f` | 0 |
| 90000 | 90000000003 | 11647859960 | none | `2317f8aadde298e30a2a358e11d2c0d1` | 0 |
| 95000 | 95000000003 | 12392077686 | none | `2d8b94ed40fa5ecb3bf1e3cb4e31c368` | 0 |
| 150000 | 150000000003 | 20613944500 | `802f9dbda3c1cdf5dc6b75491be94331` | `92eebb1cbf71ee122aa2d62cb832e2fc` | 19081 |
| 155000 | 155000000003 | 21359527496 | `441063d6fc1dd1fd237e08ad4096113b` | `98dfc97465dabaf6188388654e2818dc` | 6191 |
| 160000 | 160000000003 | 22105159632 | `92167240c1b8a1aca57122e861ec4987` | `92c723158cf4ee34d37e95522d90fe94` | 5576 |
| 165000 | 165000000003 | 22849790880 | `a380684421cfb604e8294629b58281b5` | `a77283ea56bbda8188534655f04ee65d` | 21268 |
| 170000 | 170000000003 | 23591103565 | `28f58be93e419beeb9f598b151c1d72f` | `3a0f027c1677379b224735a70981d303` | 18753 |
| 175000 | 175000000003 | 24333829257 | `f8d97f95d6dd73b442d0ecbf1ef88925` | `3e014e698df7bee88b24b1493e704d50` | 13386 |
| 180000 | 180000000003 | 25072454246 | `830a83dd6c1db3c99e6a626427b43571` | `d356ca3fdf0cce3bd0526f1f9300ccc7` | 32768 |
| 185000 | 185000000003 | 25695604722 | `7b90c4507ef45d6e436f50c927a632e7` | `ae2721f107747eff7f238a7867d9956f` | 8607 |
| 190000 | 190000000003 | 26396007610 | `85695c10c4698ed4ad901d4d24a34a0f` | `6fb5dd8591f8168a714a68dfd6921333` | 23846 |
| 195000 | 195000000003 | 27125941916 | `a1e7e04d9c5ee0f6e06bd2d2c3906d32` | `1d1ee60e8d228a588b0b2f24527506a9` | 32761 |
| 200000 | 200000000003 | 27837442479 | `ba686033978345d670454d5f23de1602` | `6ef86285519e52e1061c1c6bb33c3b44` | 32768 |
| 205000 | 205000000003 | 28432152935 | `94b39656f253e334ae316f2e0f6cda14` | `2305481824fbd7565170b87ba0f6dd89` | 21161 |
| 210000 | 210000000003 | 29112426825 | `426af6fb79f4c983c4c62cf56fed73b1` | `d35b38625a86c2a22d0dd0570430bbd4` | 8954 |
| 215000 | 215000000003 | 29823699266 | `d725c8535053cecbb6304147d6826165` | `3899b404a81ea934a2f9a0fa1b6d9261` | 9135 |
| 220000 | 220000000003 | 30544470505 | `6555a307ccfc05ade0417aaab41d8c9f` | `349c2bd575088300eb93ae6aa12c9680` | 29864 |
| 225000 | 225000000003 | 31263587139 | `5c67fae5c1f5cdf24cefa7f7de2316e8` | `ddf3abf16b5445c552f3481c2e605fbf` | 30020 |
| 230000 | 230000000003 | 31987050290 | `b21f6616edbf6cbc6d620bf15ef538b7` | `561d1a0f00336a271c13b2be1712c19f` | 30163 |
| 235000 | 235000000003 | 32709893157 | `f7cd8bed75253eab3b6b07cc0aab86e8` | `ec6540c70a9b28a835de587b4983f7b3` | 31299 |
| 240000 | 240000000003 | 33431263634 | `ff00f590ebfe744bafb7c208401d1fb2` | `b22950816b1854cce273929acc7d1dd5` | 31705 |
| 245000 | 245000000003 | 34150746626 | `b746742cddab912d8bb403dfa3169a2d` | `965b00512fd7f03883296ebc5ded3344` | 31658 |
| 250000 | 250000000003 | 34870313125 | `413b3a52f64e0c3426717a32b0ff5b92` | `7e27d33c27a4774ee7605a6346058056` | 31969 |
| 255000 | 255000000003 | 35592155488 | `e9220f4362e90d4b70adb77eff7666fa` | `f6e48b7a262284ed09c930dc007e7b44` | 30653 |
| 260000 | 260000000003 | 36298735776 | `dd34a9ee0e582c3ce6caa313610f4b1f` | `4e6a1c86e773e579c8e1eec6e3e9b0b3` | 32764 |
| 265000 | 265000000003 | 37021292825 | `272aeabba826bf9f4731e4d54adb2be6` | `a89719a6c50f3304a96923e90fb43410` | 30370 |
| 270000 | 270000000003 | 37740477927 | `04dbdf11bb788a44773c567d9e7c3a95` | `da7f6172eb714e07c50c6f2e33cc9b64` | 31570 |
| 275000 | 275000000003 | 38461293048 | `b10ead2c7917e941e1a7d9938321f6b1` | `b4425f58f1915779a56352fb2be22c5c` | 32333 |
| 280000 | 280000000003 | 39176747794 | `68ba71f29f9d821c5d3f46a605b1b26a` | `238621bc2a334d59dea62cb770c602ab` | 31458 |
| 285000 | 285000000003 | 39885916290 | `68ff457615f6788578c7846135eed254` | `d8df129828f8e2e83176bd1cbf469f6e` | 10525 |
| 290000 | 290000000003 | 40605203977 | `dbb286b7335e33a0f56aaec7c3fb94f9` | `4b525667d4db2dc64fc2087199cbf736` | 9870 |
| 295000 | 295000000003 | 41326263635 | `c9c971f2fd737e06fa4987da07889afa` | `3607e605c238414942d661d7fc3923e0` | 14566 |
| 300000 | 300000000003 | 42047651191 | `756409958a4a89770c9ca4cf3e3a4699` | `9574e2341520dd81e0a2539167934631` | 11631 |

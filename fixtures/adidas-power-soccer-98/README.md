# adidas Power Soccer 98 (1998)

## Release and setup

The European CD (English, French, German, Spanish, Italian and Dutch),
installed with its own setup, which asks for the version: the scene
"films" uses an installation of the 3dfx version, and "match" one of the
Direct3D version. `films.files.json` and `match.files.json` have the
XXH3-128 of that version's program and of the disc's two files.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Psygnosis\adidas Power Soccer 98`. It is C: in the machine, with
  an overlay.
- `--arg disc=FILE` is the disc's CUE sheet. It is D:, a read-only CD.

`voodoo3.conf`: the built-in Windows 95, a Voodoo3 drawn in software
(checked at every stop), `pentium_ii`, 128 MB, 200000 cycles, from
1999-06-01 12:00:00.

## Scene: films

    python fixtures/run.py fixtures/adidas-power-soccer-98/films.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SPAPS98.EXE` from power-on, with no input after it
  starts. The logos play until about 40 s, then the first 20 s of the
  introduction.
- **What it reaches:** MPEG-1 films whose motion vectors have a step of 16
  times the picture's scale. Until `oxideav-mpeg12video` 0.0.14 the decoder
  refused such pictures, and blocks of earlier ones stayed on the screen,
  most of all at 12 s and at 60 s.
- **Limits:** the stops are at fixed times, with no waits.

### Results

Build: 6349f082f, with 0.0.14. One run.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000005 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` | 0 |
| 8000 | 8000000005 | 45486815 | `ccdd7888390a9b07f33f074728d41a35` | `967adbd4a1931956c2d2ec740e303d34` | 11772 |
| 10000 | 10000000005 | 82610566 | `db6f240d18c2c5c5ed7eb08d2f3fdc68` | `967adbd4a1931956c2d2ec740e303d34` | 27104 |
| 12000 | 12000000005 | 119734302 | `d6b50840af82b12b16c447c134e64ca0` | `967adbd4a1931956c2d2ec740e303d34` | 16869 |
| 14000 | 14000000005 | 156858036 | `53389366aebd391d19e1bad272ce5bef` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 16000 | 16000000005 | 193981787 | `49b95eab38fc55e7388acefaafe1014c` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 18000 | 18000000005 | 231105523 | `a6ec14f5ed87731b24cc09612b8d6248` | `967adbd4a1931956c2d2ec740e303d34` | 25705 |
| 20000 | 20000000005 | 268229274 | `6f4313abb4c475f201ebc9953f36ea62` | `967adbd4a1931956c2d2ec740e303d34` | 1808 |
| 22000 | 22000000005 | 305353010 | `0a649becd1420780dc97828f4cc43117` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 24000 | 24000000005 | 342476744 | `f75b5913a0bd349b68c54b804b891d36` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 26000 | 26000000005 | 379600497 | `decfa0f322ee80f053941a48f0201d4c` | `967adbd4a1931956c2d2ec740e303d34` | 32767 |
| 28000 | 28000000005 | 416724229 | `c64b428716effb89e906b4c58e99be5d` | `967adbd4a1931956c2d2ec740e303d34` | 31311 |
| 30000 | 30000000005 | 453847980 | `7421c0a4d2d140f259071454596ba9ce` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 32000 | 32000000005 | 490971716 | `6c3da25086ac4b89112e2f13f384bcf6` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 34000 | 34000000005 | 528095467 | `b57c67e457db9c651dc6dcbdf94454f1` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 36000 | 36000000005 | 565219203 | `447e27b06ef471d090347671b64ab2b2` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 38000 | 38000000005 | 602342937 | `5b61d06a069aa1b625d64bda935313a3` | `967adbd4a1931956c2d2ec740e303d34` | 27795 |
| 40000 | 40000000005 | 640226091 | `7d4f7a059c2e66540a855c691772f003` | `967adbd4a1931956c2d2ec740e303d34` | 1537 |
| 42000 | 42000000005 | 677349798 | `53ca61096b5e24250313394d68251164` | `967adbd4a1931956c2d2ec740e303d34` | 8285 |
| 44000 | 44000000010 | 714333267 | `59c6c26bf5f3dafe6bf541b7ed3edcec` | `967adbd4a1931956c2d2ec740e303d34` | 7294 |
| 46000 | 46000000025 | 751406879 | `6cdcce3e1449974618318c5f1bbe4f89` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 48000 | 48000000025 | 788530613 | `871b7d981c148107956f034a8ed7500e` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 50000 | 50000000025 | 825654366 | `922f05f5e45bc1110a081cd7aa77e745` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 52000 | 52000000025 | 862778100 | `7b8a2a21fc8fbe677dbb803aaff2ce23` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 54000 | 54000000010 | 899901809 | `0bfc12fb9833bab4ee0d236b0bc4e5af` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 56000 | 56000000025 | 937025587 | `f86b81fb10cded029d83b2bdd6052674` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 58000 | 58000000025 | 974149323 | `b69e2b3b873ba5187a5815663917695c` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |
| 60000 | 60000000025 | 1011273074 | `c33a63c000526e83582bbaeaab22d151` | `967adbd4a1931956c2d2ec740e303d34` | 32768 |

Main at 30ff6bb17, with 0.0.13, has other pictures at 12, 14, 18, 50 and
60 s. The rest is equal.

## Scene: match

    python fixtures/run.py fixtures/adidas-power-soccer-98/match.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DXAPS98.EXE`, the Direct3D version, from power-on. It
  skips the films, starts a quick match, Volendam against the Orlando
  Pirates, with the keyboard for one side, and then leaves the match to
  itself.
- **What it reaches:** Direct3D's Retained Mode with a user visual, whose
  function draws the match: the way to the kick-off (45 s), play, a goal
  (63 s), its replay (69 to 81 s) and the next kick-off. The stadium's
  textures come from LoadTexture of IDirect3DRM2, and its faces from
  CreateFace and AddFace. The writing on the boards shows whether the
  textures are upright.
- **Limits:** the stops are at fixed times, with no waits. A build that
  lacks LoadTexture or user visuals is back at the prompt from 45 s on.

### Results

Build: 79f67c724. One run.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000005 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` | 0 |
| 8000 | 8000000015 | 45519126 | `ccdd7888390a9b07f33f074728d41a35` | `3419a3f240acdeef54ceeacd0b379f13` | 11772 |
| 12000 | 12000000005 | 120477680 | `dd3411a6c04c67a73d235e190048dfd2` | `3419a3f240acdeef54ceeacd0b379f13` | 8285 |
| 16000 | 16000000005 | 247869362 | `b4668bb0902c13cd4d9343d9e29cd6d0` | `3419a3f240acdeef54ceeacd0b379f13` | 10240 |
| 20000 | 20000000005 | 319757090 | `4cbece66d5c0f325e6deef847dd0a66c` | `3419a3f240acdeef54ceeacd0b379f13` | 21248 |
| 23000 | 23000000005 | 349934143 | `bd10c6081c478741749ab3aeb52d6021` | `3419a3f240acdeef54ceeacd0b379f13` | 21248 |
| 39000 | 39000000005 | 575340558 | `b2b8eb2d30ec0515d032ac8c5f6a4f9f` | `3419a3f240acdeef54ceeacd0b379f13` | 19712 |
| 45000 | 45000000005 | 1012374930 | `f33f8c301b7d78242b2425023029afa2` | `3419a3f240acdeef54ceeacd0b379f13` | 24832 |
| 51000 | 51000000005 | 1161475376 | `5da9b2a908b17daa3e4599a4c80273c6` | `3419a3f240acdeef54ceeacd0b379f13` | 30720 |
| 57000 | 57000000005 | 1313456465 | `56318f37d57239836ddd933e78c606ef` | `3419a3f240acdeef54ceeacd0b379f13` | 32768 |
| 63000 | 63000000005 | 1481818663 | `168ad1762599b6f7662921c4fa38a7f0` | `3419a3f240acdeef54ceeacd0b379f13` | 32512 |
| 69000 | 69000000000 | 1649852742 | `9021dbadd5f991532344db8fea17cba8` | `3419a3f240acdeef54ceeacd0b379f13` | 32768 |
| 75000 | 75000000005 | 1885432425 | `c1d4987101bcf2538299a7ce8ccbe014` | `3419a3f240acdeef54ceeacd0b379f13` | 23040 |
| 81000 | 81000000005 | 2098625558 | `32b8380ad30e68df1f92708172a487eb` | `3419a3f240acdeef54ceeacd0b379f13` | 6400 |
| 90000 | 90000000005 | 2371789273 | `70c1151a4683df7331baa2ff8964b2ee` | `3419a3f240acdeef54ceeacd0b379f13` | 7168 |
| 100000 | 100000000005 | 2617089495 | `d2e2fc62b575bb78004d0adfce4b03f0` | `3419a3f240acdeef54ceeacd0b379f13` | 6912 |
| 110000 | 110000000005 | 2833297966 | `c30bf06936af239e26ba823e0a415fb8` | `3419a3f240acdeef54ceeacd0b379f13` | 6656 |

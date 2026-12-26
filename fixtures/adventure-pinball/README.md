# Adventure Pinball: Forgotten Island (2001)

## Release and setup

The CD, installed with its own setup on the built-in Windows 98 SE and not
started since. `films.files.json` has the XXH3-128 of `PB.exe` and of the
disc's two files.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\AdventurePinball`. It is C: in the machine, with an overlay.
- `--arg disc=FILE` is the disc's MDS file. It is D:, a read-only CD.

`voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3 drawn in software
(checked at every stop), `pentium_ii`, 128 MB, 200000 cycles, from
1999-06-01 12:00:00.

## Scene: films

    python fixtures/run.py fixtures/adventure-pinball/films.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `PB.EXE` from power-on, with no input after it starts.
  Its film, `intro1.mpg`, plays from about 12 s to 24 s. Then the game's
  first configuration dialog opens and stays.
- **What it reaches:** an ordinary MPEG-1 film.
- **Limits:** the stops are at fixed times, with no waits.

### Results

Main at 30ff6bb17, with `oxideav-mpeg12video` 0.0.13, and 6349f082f, with
0.0.14, gave these same results. One run each.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000005 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` | 0 |
| 10000 | 10000000000 | 471734015 | `8bf0b5625253893a3bae5d9000f10823` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 12500 | 12500000005 | 820344445 | `b51a10493295171c22c46cedc2200d9a` | `64673f8fb1b69684ba28214b485bc0cd` | 0 |
| 15000 | 15000000005 | 820350457 | `c57d089011520caa898c05e8311fd02d` | `64673f8fb1b69684ba28214b485bc0cd` | 24114 |
| 17500 | 17500000005 | 820356452 | `8ae7be1af121c4d994ce8e3eec8f577f` | `64673f8fb1b69684ba28214b485bc0cd` | 26337 |
| 20000 | 20000000005 | 820362460 | `eabbbdb6a87df52694f2516c484936bf` | `64673f8fb1b69684ba28214b485bc0cd` | 26708 |
| 22500 | 22500000005 | 820368455 | `563943e820786ca183f21c216c226ee1` | `64673f8fb1b69684ba28214b485bc0cd` | 14597 |
| 25000 | 25000000005 | 929011809 | `9c01a0b307fdb4093ca8c71956cbe762` | `3fdfc162f77dafe6c41664672ff7e3d7` | 2023 |
| 27500 | 27500000000 | 1091594134 | `9c01a0b307fdb4093ca8c71956cbe762` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 30000 | 30000000000 | 1554375759 | `9c01a0b307fdb4093ca8c71956cbe762` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 32500 | 32500000005 | 1648970908 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 35000 | 35000000005 | 1648976690 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 37500 | 37500000005 | 1648982455 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 40000 | 40000000005 | 1648988237 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 42500 | 42500000005 | 1648994002 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 45000 | 45000000005 | 1648999784 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 47500 | 47500000005 | 1649005549 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 50000 | 50000000005 | 1649011331 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 52500 | 52500000005 | 1649017096 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 55000 | 55000000005 | 1649022878 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 57500 | 57500000005 | 1649028643 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |
| 60000 | 60000000005 | 1649034425 | `48253c075711a47baff61f8b2ffc8cf7` | `3fdfc162f77dafe6c41664672ff7e3d7` | 0 |

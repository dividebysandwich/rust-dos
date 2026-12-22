# Rodent's Revenge (1991)

Rodent's Revenge from Microsoft Entertainment Pack, version unknown:
`RODENT.EXE` and its help, copied to a folder.

## Setup

- `--arg game=DIR` is that folder, with `RODENT.EXE` in it. It is C:
  in the machine, with an overlay, so a run changes nothing in it.

`files.json` checks `RODENT.EXE`. The scene uses `win16.conf`: the
built-in Windows 98 SE on a 640x480 desktop, `cpu=pentium`, 32 MB.
60000 cycles, from 1995-04-11 12:34:56.

## Scene: menus

    python fixtures/run.py fixtures/rodents-revenge/menus.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `RODENT.EXE`, from `[autoexec]`, with #3288's menu
  steps: a click on Game at 11 s, Right at 14 and 17 s, Escape at 20
  and 21 s. Then F2 (New Game) at 24 s, and Up three times, Left
  twice and Down at 25 s.
- **What it shows:** the board at 10 s, the Game, Options and Help
  menus open at 13, 16 and 19 s, the board again at 23 s, the new
  game's mouse and cat at 25 s, and the mouse moved, with the blocks
  it pushed, at 28 and 35 s. Until New Game the board has no mouse or
  cat, and Pause in the Game menu is greyed.
- **What it reaches:** the 16-bit `LoadBitmap` (8 calls),
  `CreateDIBitmap` (5), `StretchDIBits` (2), `CreateBitmap` (1),
  `CreateCompatibleBitmap` (16) and 1,323 `BitBlt` calls by 35 s.

## Results

On Windows with `d6bc4bae339354a426f13062d2b89395383a298f`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000000016 | 1286772 | `06352039c19fbb1370c33c2e507cabe6` | `97e81c130ae1a5c9ab04fac1577def93` |
| 11000 | 11000000016 | 1299238 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 13000 | 13000000016 | 1331503 | `1cc0fbea98c116683a9a255ca7eb5f61` | `97e81c130ae1a5c9ab04fac1577def93` |
| 14000 | 14000000016 | 1342973 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 16000 | 16000000016 | 1367488 | `e2334c45f77e3fb39f6908057d21dbe4` | `97e81c130ae1a5c9ab04fac1577def93` |
| 17000 | 17000000016 | 1378958 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 19000 | 19000000016 | 1403458 | `2fb4aae566135f21b3491422fffe3f22` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000016 | 1414945 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 21000 | 21000000016 | 1426493 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 23000 | 23000000016 | 1453456 | `c2fdab2cb974d4499ca6c024ca243346` | `97e81c130ae1a5c9ab04fac1577def93` |
| 24000 | 24000000016 | 1465922 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 25000 | 25000000016 | 1791604 | `e532941abf3696824195cb20445a2cf0` | `97e81c130ae1a5c9ab04fac1577def93` |
| 28000 | 28000000016 | 2067073 | `9ed639a9a25a7445a1ad6b64fa36e9cd` | `97e81c130ae1a5c9ab04fac1577def93` |
| 35000 | 35000000016 | 2589881 | `3afb308a33ae5bdda05f5302ab8afe15` | `97e81c130ae1a5c9ab04fac1577def93` |

With `1d9d6227ca40c281bd188b9104cc3ecc3e569111`, whose `__fpMath` rounds for `Int` (#4988), New Game puts the
cat in another place, as the number the game draws for it is rounded down.
The pictures until 23 s are the same:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 25000 | 25000000016 | 1767256 | `f856ccef921dbae28c666316783b9eb1` | `97e81c130ae1a5c9ab04fac1577def93` |
| 28000 | 28000000016 | 2027867 | `4570aed2ddeb7783747602014f526ed4` | `97e81c130ae1a5c9ab04fac1577def93` |
| 35000 | 35000000016 | 2459258 | `e859494b2cdea9f63d1a6b4fddd08aaa` | `97e81c130ae1a5c9ab04fac1577def93` |

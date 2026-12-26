# Metal Gear Solid (PC, 2000)

## Release and setup

Metal Gear Solid for Windows, published by Microsoft in 2000, the US
release on two CDs. Disc 2 is for VR Missions (`MGSVR.EXE`) and the second
half of the game. No patch from the publisher was found.

`files.json` and the scenes' own lists have the XXH3-128 of each disc's
CUE sheet and BIN file, and of the installed files a scene runs.

- `--arg empty=DIR` is an empty folder, C: for the setup scene. The run
  writes to an overlay, so the folder doesn't change.
- `--arg game=DIR` is C: after the setup scene, for the other two: its
  overlay's files, with the game in `Program Files\Metal Gear Solid`.
  Neither `MGSI.EXE` nor `MGSVR.EXE` may have run on it yet. The license
  page comes up only while `FIRSTRUN` in the registry key
  `HKEY_CURRENT_USER\Software\Metal Gear Solid\1.0` is 0, as the setup
  leaves it. Accepting the license in either program sets it to 1. The
  lists check only that `mgsvideo.cfg`, which the first start writes,
  isn't there, so after a run take the setup's files again: deleting
  that file doesn't bring the license page back.
- `--arg disc1=FILE` and `--arg disc2=FILE` are the CUE sheets of the
  discs, each with its BIN file beside it. The setup and title scenes
  take disc 1, and vr-alert takes disc 2.

All scenes run on the built-in Windows 98 SE. Their plans wait for the
program before each input. Where a page stands still, the wait is for
its frame. The film, the title and the VR Missions menus never do, so
there the wait is for an address in the game that runs once as the
screen opens. The setup's pages with the product ID get such a wait too,
and the tables below leave out their frame hashes.

## Scene: setup

    python fixtures/run.py fixtures/metal-gear-solid/setup.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc1=FILE

- **What it runs:** the disc's menu from power-on, with a Voodoo3 at
  150000 cycles. The plan clicks Install and keeps what the setup offers:
  the Minimum installation, the default folder, the shortcuts and the
  readme. Then it finishes the setup and opens the disc's menu again.
- **Shots:** each page of the setup, the readme, the last page and the
  disc's menu after it.
- **What it shows:** the setup opens `README.RTF` by its file type once
  the files are copied. With nothing that opens an `.rtf` file it goes to
  the message for the error (#4048), and crashed there when the system
  had no text for it (#4397). Then most of the game's registry key is
  missing, and the menu offers only to install the game again. Where both
  work, the last page says that the game is installed, and the menu
  offers Play MGS.

## Scene: title

    python fixtures/run.py fixtures/metal-gear-solid/title.plan.json \
        --setup verite --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE

- **What it runs:** the installed game from the prompt, with a Vérité at
  200000 cycles. The plan accepts the license, closes the notice that the
  card lacks what the game needs, so that it draws with its software
  renderer, and skips the first film.
- **What it shows:** the title screen at 16 bits a pixel. Where the
  display driver ignores the Vérité's byte order, each pair of
  neighbouring pixels is swapped (#4423). The notice's frame is then
  another one, so the run ends at the wait `video-message`.

## Scene: vr-alert

    python fixtures/run.py fixtures/metal-gear-solid/vr-alert.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc2=FILE

- **What it runs:** VR Missions with the software renderer, with an S3
  card at 200000 cycles: Sneaking Mode, No Weapon, Practice, level 1.
  Snake runs into the corridor, where the guard sees him.
- **Shots:** each menu page, then the level. The guard sees Snake about
  5 s after it starts (`seen-2`) and shoots.
- **What it shows:** the renderer writes the first pixels of a shot's
  streak into the row in front of its picture when the line comes in at
  the top. Where that memory can't be written, the game ends with a page
  fault and the prompt is there from `alert-1` on (#4418). Where it can,
  the mission ends with the game's own message.

## Results

The tables are from main at 0dd64c1e0, one run of each scene from power-on
without the state cache. The hash of a picture is the one that `compare.py`
gives. Times are emulated. Builds before #5194 stop at `install-type` and
`license-page`: the license asks for Arial Narrow and gets Arial, as on
Windows 98 SE, and the setup asks for Gill Sans MTCondensed, bold, and gets
System.

### setup

| Wait | Met at (ms) | Instructions |
|---|---|---|
| `welcome` | 13960 | 105168196 |
| `install-type` | 16977 | 145983427 |
| `folder` | 18802 | 168323985 |
| `readme` | 59200 | 5632379737 |
| `last-page` | 59820 | 5632394144 |
| `menu-back` | 61350 | 5688126657 |

| Shot | At (ms) | Instructions | Picture |
|---|---|---|---|
| `menu` | 12000 | 69762042 | shows the product ID |
| `welcome` | 14960 | 105593595 | shows the product ID |
| `type` | 17477 | 145995556 | `68791530198a4957fafbd611ac8e010a` |
| `folder` | 19302 | 168347531 | `779bfcceca405caa12af2f7eda770a04` |
| `readme` | 59700 | 5632389652 | `840e91d6c66d2f3b8fec7918e7c74186` |
| `last-page` | 60320 | 5632404035 | `042c1efb8fd8da476e9461446ddfb7b2` |
| `menu-installed` | 63350 | 5689577204 | shows the product ID |

### title

| Wait | Met at (ms) | Instructions |
|---|---|---|
| `license-page` | 11850 | 1035913505 |
| `video-message` | 14480 | 1037319355 |
| `film-start` | 23780 | 1746175937 |
| `title-open` | 26080 | 1907556430 |

| Shot | At (ms) | Instructions | Picture |
|---|---|---|---|
| `prompt` | 4000 | 4943 | `90a538dbfcdd518d7005d84e77912383` |
| `license` | 12350 | 1035914658 | `294a175b4e3c576d17a1204349d96a8c` |
| `message` | 14980 | 1037320508 | `30342ec24563b79f9416be910937ef96` |
| `film` | 25780 | 1861744332 | `b51a10493295171c22c46cedc2200d9a` |
| `title` | 30081 | 2656488401 | `84dcdddb8162ff78abf71fbf6142d971` |
| `menu` | 36080 | 3780403642 | `06a82c0842a5d721cac6f02d4e99e816` |

### vr-alert

| Wait | Met at (ms) | Instructions |
|---|---|---|
| `license-page` | 12410 | 1053758279 |
| `video-message` | 15040 | 1055190810 |
| `film-start` | 24660 | 1722339315 |
| `title-open` | 27280 | 2185877697 |
| `mode-open` | 31440 | 2914320971 |
| `weapon-open` | 37290 | 3619040284 |
| `kind-open` | 43190 | 4298902817 |
| `level-open` | 49090 | 4983443631 |
| `brief-open` | 53290 | 5538801548 |
| `play-open` | 59590 | 6535313914 |

| Shot | At (ms) | Instructions | Picture |
|---|---|---|---|
| `prompt` | 4000 | 4943 | `90a538dbfcdd518d7005d84e77912383` |
| `license` | 12910 | 1053759449 | `294a175b4e3c576d17a1204349d96a8c` |
| `message` | 15540 | 1055191963 | `30342ec24563b79f9416be910937ef96` |
| `film` | 26660 | 2107486526 | `6a2e352d1d6885bfff9cc914b132e683` |
| `title` | 30280 | 2748847412 | `2ca5a9242658a20244ed9f2c7f2c0fe5` |
| `mode` | 34440 | 3290300951 | `008ded97ce4f589740099bf31db02ac0` |
| `weapon` | 40290 | 3962907575 | `a02d3ca1f788d17506132540516d15b1` |
| `kind` | 46190 | 4646885046 | `e38303ba3c928a3ee3026bf5d1518f13` |
| `level` | 52090 | 5331699148 | `917292662f5b5e62531a011d0578d06f` |
| `brief` | 56290 | 6042847661 | `715b700fdff0720e60d790d85593871e` |
| `run` | 61190 | 6749164610 | `500280e336e3c5ceebce0562723579f6` |
| `corner` | 62590 | 6935438327 | `38a53dc1c1bf838fb0e5a3e27193303b` |
| `seen-1` | 64190 | 7149233363 | `e024bcea4331201ec4b601c5ba7db378` |
| `seen-2` | 65190 | 7282849017 | `926a20906718379db9209cb04864ce4e` |
| `alert-1` | 66190 | 7453074976 | `aad31d36b74619349c815889ef10e594` |
| `alert-2` | 67190 | 7632906198 | `db587e7cfae94ed8898918391d2b5b93` |
| `alert-3` | 68190 | 7800732962 | `b8b9869e9bc5a6a4388c97512f815740` |
| `alert-4` | 70190 | 7817772852 | `c578eff272fc9567a3fca89c22bc4908` |
| `alert-5` | 72190 | 7834910902 | `520d606335cf196d68fce68486fdbcd2` |
| `alert-6` | 74190 | 7851953012 | `f37bf66ee1a4e779f5777dbf11b95274` |
| `alert-7` | 78190 | 7886037298 | `1972523bf62ab79dcce3c97dba8100e7` |

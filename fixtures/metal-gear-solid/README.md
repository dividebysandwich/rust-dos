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

On main at 680e9c630. A second run and a run on another build gave the
same frames, times and instruction counts. The hash of a frame is
`/api/frame/hash`'s. Times are emulated.

The tables are that build's. The plans wait for newer frames, main's at
8425db521: `4a18d14a6cf02b8772596892` for `install-type`,
`e99eedd7bead531d3e1324c8` for `folder`, `daf5289367bd09cc50e2096d` for
`readme`, `6abbb2ca0f09b7b68a0f2515` for `last-page`,
`6f2e93427848c46f088fc9b0`, main's at 0dd64c1e0, for `license-page` and
`f72998d92d3758760b38013c` for `video-message`. They differ from the tables'
in four ways: the license asks for Arial Narrow and gets Arial (#5194), as
on Windows 98 SE, the 16x16 icon in the game's caption is the large one
averaged, as Windows does (`fixtures/probe-class-icon`), the license text
keeps its fonts and sizes, and pixels between 16-bit bitmaps and the screen
are converted as Windows 98 SE converts them.

### setup

| Wait | Met at (ms) | Instructions |
|---|---|---|
| `welcome` | 13960 | 105167907 |
| `install-type` | 16976 | 146016105 |
| `folder` | 18822 | 168357582 |
| `readme` | 58801 | 5632364627 |
| `last-page` | 59420 | 5632379158 |
| `menu-back` | 60950 | 5688347904 |

| Shot | At (ms) | Instructions | Frame |
|---|---|---|---|
| `menu` | 12000 | 69761726 | shows the product ID |
| `welcome` | 14960 | 105593308 | shows the product ID |
| `type` | 17476 | 146028234 | `25c0fc6825de2c7239441f7f` |
| `folder` | 19321 | 168380976 | `cc387e07ab94600867ccb8a8` |
| `readme` | 59300 | 5632374728 | `332b25330b5720d7d3c756b8` |
| `last-page` | 59920 | 5632389051 | `7de5da7a25220adecc5d03b9` |
| `menu-installed` | 62950 | 5689559224 | shows the product ID |

### title

| Wait | Met at (ms) | Instructions |
|---|---|---|
| `license-page` | 12280 | 1035903805 |
| `video-message` | 14910 | 1037312257 |
| `film-start` | 24210 | 1746169430 |
| `title-open` | 26530 | 1907541593 |

| Shot | At (ms) | Instructions | Frame |
|---|---|---|---|
| `prompt` | 4000 | 4943 | `5e44d2ede1d13f2981ff9e4f` |
| `license` | 12780 | 1035904958 | `c2038bdcd34f7be1e0c915c4` |
| `message` | 15410 | 1037313410 | `d956cc0bf6a38fbd602a75f8` |
| `film` | 26210 | 1861771761 | `685dbab309eda6236d7d782f` |
| `title` | 30531 | 2656521378 | `6e048edb50ed66809d891b19` |
| `menu` | 36530 | 3780388805 | `5289f50a79522167286f3aae` |

### vr-alert

| Wait | Met at (ms) | Instructions |
|---|---|---|
| `license-page` | 12420 | 1053738128 |
| `video-message` | 15050 | 1055173263 |
| `film-start` | 24670 | 1722324599 |
| `title-open` | 27290 | 2185863495 |
| `mode-open` | 31450 | 2914307838 |
| `weapon-open` | 37300 | 3619167807 |
| `kind-open` | 43200 | 4299029528 |
| `level-open` | 49100 | 4983571048 |
| `brief-open` | 53300 | 5538883202 |
| `play-open` | 59600 | 6535398542 |

| Shot | At (ms) | Instructions | Frame |
|---|---|---|---|
| `prompt` | 4000 | 4943 | `5e44d2ede1d13f2981ff9e4f` |
| `license` | 12920 | 1053739281 | `c2038bdcd34f7be1e0c915c4` |
| `message` | 15550 | 1055174416 | `d956cc0bf6a38fbd602a75f8` |
| `film` | 26670 | 2107471960 | `8503d4495a39192d5b4d96d2` |
| `title` | 30290 | 2748833210 | `135ce200caa6d91c5c68c29e` |
| `mode` | 34450 | 3290382445 | `2c45586705ff47da6dc69e1f` |
| `weapon` | 40300 | 3963034437 | `4f06d2fc61d3961a9733c103` |
| `kind` | 46200 | 4647012637 | `cd5ea614c552aac3168d2da6` |
| `level` | 52100 | 5331826921 | `819549ba9246b0c24dfe6b21` |
| `brief` | 56300 | 6042932067 | `abe2035804b7f3cf4ba5817a` |
| `run` | 61200 | 6749249797 | `350bea80eaddec674f25b32d` |
| `corner` | 62600 | 6935528350 | `758182326e0a793b44a6abc0` |
| `seen-1` | 64200 | 7149324242 | `8c0d189d0264a4f7bca5628d` |
| `seen-2` | 65200 | 7282940259 | `83c11c79f9361ae86e40f395` |
| `alert-1` | 66200 | 7453166596 | `21705b64bbc6b2088d6fd7b1` |
| `alert-2` | 67200 | 7632901447 | `c828f04d40740d89686dbbb1` |
| `alert-3` | 68200 | 7800782516 | `74e26b3436d3e18338b0436e` |
| `alert-4` | 70200 | 7817822683 | `ffc050e396beede348f8627c` |
| `alert-5` | 72200 | 7834960994 | `761652ed8d3aad1337cfc108` |
| `alert-6` | 74200 | 7852002865 | `ab6ec9fb3977c9bfdea3f393` |
| `alert-7` | 78200 | 7886087641 | `49b46d4f864a74540e567b91` |

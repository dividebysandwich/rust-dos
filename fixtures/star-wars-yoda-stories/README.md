# Star Wars: Yoda Stories

## Release and setup

The 1997 CD (LucasArts), installed by the CD's own setup on the built-in
Windows 98 SE with its default choices. No patch is applied. The game's
version wasn't confirmed. `files.json` gives the XXH3-128 of `YODESK.EXE`,
its data file `YODESK.DTA`, the two DLLs it ships, `WAVEMIX.INI`, the game's
`Yodesk.ini` and the install's `REGISTRY.REG`, and has `savegame.wld`, the
world that save-load saves, as absent.

- `--arg installed=DIR` is the folder the setup installed to C:, with
  `Program Files\LucasArts\Yoda`, the `WINDOWS` folder and the
  `REGISTRY.REG` of the built-in Windows that ran the setup. It is C: in the
  machine, with an overlay. The game hasn't run from it: the game writes
  `WINDOWS\Yodesk.ini` as it starts, and the setup leaves that file empty,
  as `files.json` has it.

The game runs from C: and doesn't read the CD, so the scenes mount none.

Both scenes use `svga.conf`: the built-in Windows 98 SE on the default
Super VGA card, `svga` (checked at every stop by `video.adapter`), a
Pentium and 32 MB, with `[autoexec]` starting `YODESK.EXE` from its
folder. 100000 cycles, from 1997-06-01 12:00:00. The named answers are
the picture's width, height and depth and the instruction count; each
stop also saves the sound's peak.

A new world's map depends on the game's random numbers, so the scenes rely
on the fixed start time and cycles. A build that changes what the game sees
before it makes the world can give another map. If the picture of the
arrival changes, the wait "arrival" isn't met, and the run ends as
incomplete when the wait times out, 64 s after power-on. Otherwise the walks
end elsewhere: look at the pictures.

## Scene: dagobah

    python fixtures/run.py \
        fixtures/star-wars-yoda-stories/dagobah.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** `YODESK.EXE` from power-on. The game starts a new
  world at once: the X-wing lands on Dagobah ("landing", 4 s) and Luke
  says that Yoda must be around. The plan waits for that picture, the
  speech bubble in the game's window ("arrival", a `wait_frame`), and
  1 s later clicks the bubble's button, which closes it, and holds the
  Right arrow for 2.5 s. Luke walks off the screen to the east. Then
  Up for 4 s, which walks him into the zone to the north, and Left for
  2 s, into the zone to the west. The stops are at 1, 5, 10 and 13 s
  after "arrival".
- **What it reaches:** the game's window drawn with GDI, its tiles,
  sprites and the speech bubble; keys held down for walking; the zone
  changes that redraw the whole view; WaveMix's sound through WINMM.
- **Limits:** it doesn't reach Yoda's hut, talk to anyone or use an
  item.

## Scene: save-load

    python fixtures/run.py \
        fixtures/star-wars-yoda-stories/save-load.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** the same start as dagobah, to the walk east
  ("before-save"). Then Ctrl+S (File, Save World): the Save As dialog
  shows `savegame` in the Yoda folder ("save-dialog"), and Enter saves
  `savegame.wld` ("saved"). Up for 4 s walks Luke into another zone
  ("moved"). Ctrl+L, Load World, asks whether to discard the current
  world ("discard-question"), Enter answers Yes, and the Open dialog
  lists `savegame.wld` ("open-dialog"). The plan types `savegame`, the
  name Save World offered, over the selected `*.wld` and presses Enter.
  The dialog adds the game's default extension `wld` (`lpstrDefExt`)
  before it checks that the file is there, as Windows 98 SE's does
  (fixtures/probe-file-dialog-defext), and the game is back in the zone
  it saved, with Luke where he was ("loaded").
- **What it reaches:** COMDLG32's Explorer-style dialogs,
  `GetSaveFileNameA` and `GetOpenFileNameA` once each, a message box,
  and the world file written to the overlay and read back.
- **Limits:** "loaded" and "saved" differ in the mouse pointer's place and
  in a few single pixels scattered over the view. A build before #3951's
  fix checked that the file was there before it added the extension, so
  `savegame` got "File not found", and "loaded" shows that message in
  front of the Open dialog.

## Results

Main at ef8732bb9, a release build. Each plan ran twice, and the runs are
identical: the same pictures, answers, audio peaks, instruction counts
and the wait met at the same time. On main at aca3a546e, before #3951's
fix, "loaded" shows "File not found" in front of the Open dialog.

The hash of the wait "arrival" is that of the whole desktop, so a change
to how captions or text are drawn changes it. If the wait isn't met, look
at the picture first. Until 00fad3c33 the picture was
`f898a947c9c5f228ee56318180ca08fd`. Three changes on main made the one
below, with the game, its map and its waits the same:

- #4509: the caption's icon, shrunk from 32 to 16 pixels, kept the other
  row and column of each two. #5015 replaced this.
- #5002 and #5005: the ends of the round shapes, as Windows 98 SE draws
  them (`fixtures/probe-polygon-fill`), and "Lightsaber", now sans serif.
  Its letters come from Liberation Sans, so they resemble Windows' and
  aren't the same pixels.
- #5015: the caption's icon averages each 2 by 2 pixels, as Windows 98 SE
  does (`fixtures/probe-class-icon`).

The wait "arrival", the same in both scenes:

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| arrival | wait_frame | 5460000010 | 323596733 | 1450 |

dagobah:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000000 | 183708774 | `2e8ba4982c33b0d589fcf4bae1858f76` | `9a9b389cd6e185ca32aa0e571925f9ad` | 32768 |
| arrival+1000 | 6460000010 | 323604831 | `e3f29d4175d2795444812b3cb70e707c` | `443ed6854189a5bec08eb62177a7bfd4` | 32768 |
| arrival+5000 | 10460000010 | 418387356 | `520d141f7039057058e9128759994eb7` | `a937637d37b0bf811cfd3721ee5fcd8e` | 29672 |
| arrival+10000 | 15460000010 | 421329981 | `0777deccef2f44898b00f9645c975ae0` | `9d50d10ff774871e6b3399e03506ce09` | 32512 |
| arrival+13000 | 18460000010 | 514618504 | `8bb2cd46a2522d28524f09ed8a6e9210` | `2257f31a9536b190bf4592c19bde8d58` | 15813 |

save-load:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000000 | 183708774 | none | `9a9b389cd6e185ca32aa0e571925f9ad` | 32768 |
| arrival+1000 | 6460000010 | 323604831 | `e3f29d4175d2795444812b3cb70e707c` | `443ed6854189a5bec08eb62177a7bfd4` | 32768 |
| arrival+5000 | 10460000010 | 418387356 | `520d141f7039057058e9128759994eb7` | `a937637d37b0bf811cfd3721ee5fcd8e` | 29672 |
| arrival+7000 | 12460000010 | 418574372 | `5936fb28032a11ebeb947caa71ab141b` | `6f3d9b185d6e2231ce677cb32f671853` | 20010 |
| arrival+9000 | 14460000010 | 419261994 | `42caf39875adced73fe42fa0fac02a04` | `d30bbda95b9e6bc5faac5f2bd4923993` | 13691 |
| arrival+14000 | 19460000010 | 422272692 | `dbafbd88981b2ca997e06a16c7d7ffc5` | `df52d0ff57c51793177feaa5e8e1dc24` | 32512 |
| arrival+16000 | 21460000010 | 422395133 | `30fe607df239328aebfdfc030b30072e` | `87d040a32d03f761031acacdba1e4a11` | 3817 |
| arrival+18000 | 23460000010 | 422616162 | `ddf61f5da7e48379bef0b239743cd314` | `f0a89cb07ae116cc018cc7663d10f11a` | 3773 |
| arrival+21000 | 26460000010 | 501987894 | `42b68aa79e54765c51a87b55eb6facd1` | `c81c670e226149984872ca1a85ed3e92` | 31794 |

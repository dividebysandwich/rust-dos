# LEGO Creator: Knights' Kingdom (2000)

## Release and setup

The Windows CD, installed with its own setup, an InstallShield 6 one, on
the built-in Windows 98 SE. `files.json` has the XXH3-128 of the disc.

- `--arg empty=DIR` is a folder with two empty folders, `WINDOWS` and
  `Program Files`. It is C: in the machine, with an overlay.
- `--arg disc=FILE` is an `.iso` of the CD, which is D:.

`setup.conf` has the built-in Windows 98 SE with a desktop of 800x600, a
Voodoo3, `pentium_iii` and 128 MB. The plan runs it at 150000 cycles from
2000-12-01 12:00:00.

## Scene: setup

    python fixtures/run.py \
        fixtures/lego-creator-knights-kingdom/setup.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `SETUP.EXE` from the CD, from power-on, by keyboard
  alone: Enter on the welcome, licence, destination and program folder
  pages. It copies the game from 40 s to about 232 s, installs DirectX
  Media and ends on "InstallShield Wizard Complete" at 240 s.
- **What it reaches:** a wizard whose second thread opens its pages, each
  owned by the setup's main window, while a disabled popup of the main
  thread is in front (`fixtures/probe-thread-msgbox`); and a start of the
  DirectX Media installer by a command line with a blank in front
  (`fixtures/probe-command-line`). Before #5053 the welcome page answered
  Enter, the licence page opened inactive, and the setup stayed there.
- **Limits:** the input is at fixed times, with no waits. The setup is
  left on its last page, which asks to restart Windows.

### Results

Build: a local one with #5053 and other open changes. One run, from
power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000010 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` |
| 20000 | 20000000010 | 136866599 | `a757b68ea35a94af6c20b0eda64e54c6` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 25000 | 25000000010 | 146418341 | `78cac28a8211eabd6cff54155cfb2dda` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 30000 | 30000000010 | 148298060 | `b35ec4a628362ff868f94614d6d163e1` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 35000 | 35000000010 | 151116252 | `db8e918d39478fb8d5687d6ea28528d0` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 60000 | 60000000003 | 3879019050 | `fc5532b6ce9c6d67764577590b7f0691` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 230000 | 230000000003 | 29271529721 | `aa6634776c550cea64fdbf37fc701e04` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 240000 | 240000000010 | 30395647427 | `445a157393f99b6ff46f19905387b9c3` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |

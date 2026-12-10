# Star Wars: Force Commander (2000)

## Release and setup

Star Wars: Force Commander by LucasArts, the US release on two CDs
(`FORCE.EXE` launcher, `SETUP.INI` version v1.0). No later official
patch for this release is known.

`files.json` has the XXH3-128 of each disc's CUE sheet and BIN file.

- `--arg empty=DIR` is an empty folder, C:. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc1=FILE` and `--arg disc2=FILE` are the CUE sheets of the
  discs, each with its BIN file beside it. D: has disc 1 from power-on.

## Scene: install

    python fixtures/run.py fixtures/star-wars-force-commander/install.plan.json \
        --setup install --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc1=FILE --arg disc2=FILE

- **What it runs:** the disc's launcher, `D:\FORCE.EXE`, from power-on
  on the built-in Windows 98 SE with a Voodoo3, at 150000 cycles. The
  plan clicks Install, accepts the licence, keeps the Minimum
  Installation (456 MB) in the default folder and starts copying. When
  the setup asks for CD 2 it puts disc 2 in and clicks Yes. It then
  keeps the Start menu shortcuts, declines the desktop shortcut and the
  readme, and clicks Finish without installing DirectX.
- **Shots:** each page of the setup, the request for CD 2, and the
  launcher at the end.
- **What it shows:** the setup reads which setup types each group of
  files belongs to from `SETUP.INI`'s `InstallSizeN = 0x07`, with
  GetPrivateProfileIntA. Where that reads `0x07` as 0, the setup copies
  no files, never asks for CD 2, and ends with "Couldn't load
  ...\Install\LecSetup.dll" (#3776). Where it reads 7, it copies the
  game and the launcher offers Start Game.

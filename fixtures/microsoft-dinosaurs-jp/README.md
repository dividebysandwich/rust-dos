# Microsoft Dinosaurs (Japanese)

The Japanese Microsoft Dinosaurs CD, its setup dated January 1995; the
release number is unknown. The scene needs no install: it starts the
CD's `SETUP.EXE` from an empty C: drive.

`empty` is a folder that holds only `EMPTY.TXT`, a file we wrote with
the line `empty drive for setup` and a CR LF, which `files.json`
hashes so that the runner can check the folder; the run works on a
copy of it. `disc` is the CD's ISO.

```sh
python fixtures/run.py fixtures/microsoft-dinosaurs-jp/setup-mnemonics.plan.json --setup win98se --exe RUST-DOS --work WORK --name NAME --arg empty=DIR --arg disc=ISO
```

## setup-mnemonics

`setup-mnemonics.plan.json` starts from power-on in built-in Windows 98
SE with `windows_locale=ja-JP`, an S3 card, a Pentium II and 64 MB
(`win98se.conf`). At 5 seconds setup's welcome dialog is up; its
buttons are labelled with Japanese Windows' mnemonic prefixes, such as
`終了 (` 1Eh `X` 1Fh `ｼ)`, which Japanese Windows draws as `終了 (X)`
with the X underlined. The plan presses X and waits for the dialog that
asks whether to quit setup (`wait_frame`), and stops when it comes.

A build without the 1Eh and 1Fh prefixes draws them, and the hidden
kana, as characters, and X then presses nothing, so the wait fails.

| Stop | Picture hash (rust-dos 9dc39d90e) |
| --- | --- |
| 5000 ms, welcome dialog | `81bc459f7eca1ec067cda4888007db38` |
| Quit dialog, met at 5080 ms | `0478e266667b13de3a5a8589b3a8171a` |

On main 774accb3b the welcome dialog shows `終了 (!X!ｼ)` and the wait
for the quit dialog isn't met.

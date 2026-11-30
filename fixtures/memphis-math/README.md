# Memphis Math: Treasure of the Tombs

## Release and setup

The scene runs the installer on the game's CD (1994). The game's version
is unknown, and nothing has to be installed. It takes two arguments:

- `--arg disc=FILE` is an `.iso` of the CD. Its XXH3-128 is in
  `files.json`. It is D: in the machine.
- `--arg empty=DIR` is an empty folder. It is C: in the machine, with an
  overlay. `files.json` checks that it has no `WINDOWS` and no
  `MEMPHIS`. It doesn't check that nothing else is there, so look at the
  folder before a run.

## Scene: install-dialog

    python fixtures/run.py fixtures/memphis-math/install-dialog.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg disc=FILE --arg empty=DIR

- **What it runs:** `D:\INSTALL.EXE`, the CD's 16-bit installer, up to
  its "Memphis Math Install" dialog. The plan types `INSTALL` and Enter
  at 4 s, and presses nothing in the dialog. The dialog is there at
  10 s. The last stop is at 25 s.
- **Setup:** `svga.conf`, the built-in Windows 98 SE on `svga` (checked
  at every stop) with `win32_depth=8`, a Pentium II and the default
  memory (16 MB). 20000 cycles, from 1995-04-11 12:34:56.
- **What it reaches:** USER32's SetDlgItemTextA, called through the
  16-bit SetDlgItemText. With the default `win32_trace`, the emulator's
  log has three `[W32]` lines for `USER32.SetDlgItemTextA`, then a line
  with `USER32.SetDlgItemTextA x7 more`: 10 calls. `[W16]` lines show
  `USER.SetDlgItemText` six times, and a line with `x4 more` makes that
  10 too. `compare.py` doesn't compare logs, so look for these lines in
  both runs.
- **Limits:** the three calls that have their own lines return 0, and
  the log doesn't show why. It doesn't show what the other seven return.
  It doesn't show a message to another thread's control, or a reply that
  was waiting, so the scene doesn't show what becomes of one. The log
  has no line for GetWindowTextLengthA, GetDlgItemTextA,
  SendDlgItemMessageA, IsDlgButtonChecked or SetScrollPos, or for their
  16-bit versions. Nothing is installed.

### Results

Build: main at bed989ed. Two runs gave the same results, with the runner
at 51554a18, which sets `RUST_DOS_VOODOO_THREADS` to `0`. One run of
3f6e2f3c gave them too. All three logs have the lines above, with the
same counts. `cargo -v`'s output for each build shows that cargo compiled
all 22 workspace packages from a checkout of that commit, with none
`Fresh`, and that it compiled `src/lib.rs` and `src/main.rs`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000050 | 4943 | `94ee41e7983c6a8667dafa19b7ba9b50` | `b5d54e54c827f30b107156410a1c03ae` |
| 10000 | 10000000000 | 111751620 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |
| 15000 | 15000000000 | 211750255 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |
| 20000 | 20000000000 | 311748890 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |
| 25000 | 25000000000 | 411747525 | `04c59f926b870eaf4f0314e16ff70c70` | `9ad7f9da18c0d7869c8917fe40ee2e72` |

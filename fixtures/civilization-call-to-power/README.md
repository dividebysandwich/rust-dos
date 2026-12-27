# Civilization: Call to Power installer

The original English Xplosiv mixed-mode disc has one data track and
ten audio tracks. The installer does not show its version. The plan
runs the disc's own installer with no patches.

```text
python fixtures/run.py fixtures/civilization-call-to-power/install.plan.json \
    --setup game-deterministic --exe RUST-DOS --work WORK --name NAME \
    --arg empty=EMPTY_DIR --arg disc=CUE
```

`empty` is an empty directory for C:, with an overlay for the run's
writes. `disc` is the CUE sheet for D:; the runner mounts it read-only
and checks its track file against `files.json`.

The plan uses built-in Windows 98 SE, Voodoo3 in software, Pentium II
and 128 MB. It starts `D:\SETUP\SETUP.EXE`, accepts the license and
the DirectX Media prompt, continues through the hardware warning, and
selects Maximum with the default destination.

## Results

The build is `97a2b32118a2d86145d5a6f1f1066c0fab0a2cde`, with
100000 cycles and a start time of `1999-06-01 12:00:00`. At the last
stop, Setup is copying game files. Main at `9175bc7a2` had already
exited with `C0000005` at `0040398B` and returned to the prompt.
Its log shows the VWIN32 code-1 call with AX `440D` and CX `086E`
before the fault. All nine earlier stops match.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000000010 | 12683835 | `1a4bf574aa9a4e5586b664cd8b3d6b8c` | `04f845e154cc41bcbbc056ac2835af6b` |
| 13000 | 13000000010 | 14522835 | `1a1275dc64feff2471b2ae381b13d4fe` | `04f845e154cc41bcbbc056ac2835af6b` |
| 16000 | 16000000010 | 18353556 | `ffb8d354b24b503dda0053e638663593` | `04f845e154cc41bcbbc056ac2835af6b` |
| 19000 | 19000000010 | 18604815 | none | `04f845e154cc41bcbbc056ac2835af6b` |
| 22000 | 22000000010 | 22170521 | `461796f3bd2952a8052640ad7fb1a84f` | `04f845e154cc41bcbbc056ac2835af6b` |
| 27000 | 27000000010 | 26274017 | `159303fbfbcb9d90519c52af02c24cb3` | `04f845e154cc41bcbbc056ac2835af6b` |
| 30000 | 30000000010 | 30549017 | `59ab034760a767902eb225448f9f13c7` | `04f845e154cc41bcbbc056ac2835af6b` |
| 33000 | 33000000010 | 35605407 | `f5e6cec7859d3d7f39cc0caa4681c8aa` | `04f845e154cc41bcbbc056ac2835af6b` |
| 36000 | 36000000010 | 41205831 | `0eda7d708d7084e7b7ddec780b343875` | `04f845e154cc41bcbbc056ac2835af6b` |
| 45000 | 45000000000 | 871082173 | `583dd25886a0f8a9cda533de70d8cab9` | `04f845e154cc41bcbbc056ac2835af6b` |

# Longbow 2 Setup

This scene runs the stock v2.07F installer on disc 1 with built-in
Windows 98 SE, Voodoo3, Pentium II, 128 MB and an 800×600 desktop.
It selects Casual and Express and stops at the copy result. Setup
queries `VerFindFileA` late in the copy phase, before it moves the
shared file into place.

Pass an empty directory as `blank` and the read-only disc image as
`disc`. The command uses a release build.

```sh
python fixtures/run.py fixtures/longbow-2-setup/express-copy.plan.json \
    --setup installer --exe RUST_DOS --work OUTPUT --name express \
    --arg blank=EMPTY_DIR --arg disc=LB2_207F_1.iso --limit 720
```

On main at c089430eab251d4586f99391cd877ff05a02ff43, Setup received
1 from `VerFindFileA`, and `MoveFileA` succeeded. The result screen
shows “Components Installed, No Errors.” Its XXH3-128 is
`252b9f6d1156cfdd00ce025126945697` at emulated time 527220000050 ns.

On 55a78b5d741b5258259554f321eb769410057bad, both calls gave the
same values. The formal comparison found identical pictures, emulated
times, instruction counts and named answers at all four stops.
The older main build c054321da7f1d85ddf40f819ab8c291cc77e9ef4 also
matched those checkpoints and waits.

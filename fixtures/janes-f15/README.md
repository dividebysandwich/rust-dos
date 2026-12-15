# Jane's F-15 Setup

The plan starts stock Setup from the v1.02F CD on built-in Windows
98 SE. It uses a Voodoo3, Pentium II, 128 MB and an 800×600 desktop.
It selects the default Casual and Express choices from a fresh
writable drive and captures the result of the copy phase.

Pass an empty directory as `blank` and the supplied CD's Alcohol
120% descriptor as `disc`, with its MDF file beside it. From the
repository root, use a release build and run:

```sh
python fixtures/run.py fixtures/janes-f15/express-copy.plan.json \
    --setup installer --exe RUST_DOS --work OUTPUT --name express \
    --arg blank=EMPTY_DIR --arg disc=F15_V102_F.mds
```

At c089430eab251d4586f99391cd877ff05a02ff43, the final screenshot
shows the file-copy error (XXH3-128
`e089bede52c5ac22c57937bf3a5510a4`). The Setup trace reaches
`VerFindFileA` and gets 0. No files are copied into the game directory.

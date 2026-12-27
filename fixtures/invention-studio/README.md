# Invention Studio setup

English Windows CD, version unknown, no patches applied. Use an empty
folder as `empty` and the CUE sheet with INVENTION.bin beside it
as `disc`. The C drive uses an overlay. Use an existing work folder
and a new run name for each build.

```sh
python fixtures/run.py fixtures/invention-studio/setup.plan.json \
  --setup win98se --exe "$exe" --work "$work" --name "$name" \
  --arg "empty=$empty" --arg "disc=$disc"
```

The plan starts from power-on on built-in Windows 98 SE, Voodoo3,
Pentium II, 64 MB, 800x600 at 16 bits, 80000 cycles, with the clock
set to 1999-06-01 12:00:00.

The plan runs SETUP from the CD and accepts Quick Install.
Check the italic heading on the second page at 8800 ms. Main
1ad5abebc clips the wrapped line. On 69101cc2b the heading fits
on one line. The final stop shows installation complete. The empty
program group on both builds is tracked separately in #3928.

Picture hashes from `python fixtures/compare.py --table`:

| Time (ms) | Main 1ad5abebc | 69101cc2b |
|---|---|---|
| 7500 | `a798a93e720a6fdd1dbb4e071cffea3d` | `a53cf2c82c6ed2075077189d2c3f3088` |
| 8800 | `2b16819ded097b20532abd9e63691ba0` | `3f81c36f399adaab2b1beddc9aede3fa` |
| 10100 | `269788e98e9fa642636e4584b08140b5` | `13c18aff07fc382544e73d5037a9bc44` |
| 18500 | `770972af9d1f96bc34bc63f7917ecd0b` | `d04219828a2f2106c535d5546e14a236` |

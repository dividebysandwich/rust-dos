# Counting DOS handle lookups

Use `git apply` with `dosmain.patch` at 337ce9132 or `dosbranch.patch`
at ec397acf7. Build with `cargo build --release --bin rust-dos` and run
the S3 setups of the Dark Sun II and Desert Strike intros and the
Prehistorik 2 level 1 plan as their READMEs describe. Also run the
Wages of War setup plan with the voodoo3 setup for Windows writes.

Count `DEVICE read` and `DEVICE write` lines in each run's `output.txt`.
Each marks a call to `handle_device` in the INT 21h AH=3Fh device
selection or in `write_open_file`. The latter is also used by Windows.
These counts exclude any lookups in the callers of the write helper.

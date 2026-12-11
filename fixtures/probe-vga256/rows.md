# Counting changed band extensions

Apply `main.patch` to 6c76e9f86 or `rows.patch` to 4fe404564 with
`git apply`. Build with `cargo build --release --bin rust-dos`. Run the S3
plans in `prehistorik-2` (level 1), `dark-sun-2` and `desert-strike` (both
intros) as their READMEs describe.

In each run's `output.txt`, sum the numbers after `VGA256 bounds` on main
and `VGA256 extensions` on the branch. Both count changed rows after the
first in each draw. Each such row executes one minimum and one maximum
on main. Neither operation remains on the branch. The size lines mark
the two direct calls to `graphics_size` in the caller and decoder.

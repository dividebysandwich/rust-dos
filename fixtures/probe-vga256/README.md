# Counting work in 256-color scanout

Apply `main.patch` to 6c76e9f86 or `size.patch` to 5a7009ba3 with
`git apply`. Build with `cargo build --release --bin rust-dos` and run the
S3 plans in `prehistorik-2` (level 1), `dark-sun-2` and `desert-strike`
(both intros) as their READMEs describe.

In each run's `output.txt`, count `VGA256 outer-size` and `VGA256 inner-size`
lines. Each marks one call to `graphics_size` in the 256-color path. The
first is in the caller, the second in the decoder. Sum the numbers after
`VGA256 bounds` for the number of times the decoder takes the minimum and
maximum to extend a nonempty changed band. These probes count source
operations and make no measurement of elapsed time.

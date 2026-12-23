# Counting side exits during block construction

Use `git apply` with `dmain.patch` at 337ce9132 or `dbranch.patch` at
0fdb4d722. Build with `cargo build --release --bin rust-dos`. Run the
`dynamic` setups of the Dark Sun II and Desert Strike intros and the
Prehistorik 2 level 1 plan as their READMEs describe.

In the run's `output.txt`, each `EXITS stored` line gives a nonempty
vector's length on main. Sum the lengths for the number of indices
stored. The branch stores none. Each `EXITS visited` line counts the
matching jumps the iterator visits in one pass on the branch. A count of
seven means the builder retries with a shorter block. A pass without an
outgoing jump prints nothing on either build.

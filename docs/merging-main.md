# Merging main into a branch

How to resolve conflicts with main: which clashes to look for, when a
resolution needs a local build, and the steps for a save-state version
both sides raised. Step 4 of "A pull request's lifecycle" in
[AGENTS.md](../AGENTS.md) says when to check for conflicts and who
merges main. For outside code, "Outside code needs approval for each
commit" there comes first.

Main moves on while a pull request is in draft, so AGENTS.md asks for
the check before it is marked ready. GitHub's `mergeable` reads
`UNKNOWN` while GitHub computes it, and can describe the old head for
minutes after a push.

## Clashes to look for

Lines that compile on each side can still clash once both are kept. Read
the merged code around each conflict for these before pushing:

- two imports of one name;
- two items or two match arms for the same thing;
- one side's call to what the other side renamed.

Fix the branch if CI fails.

## Local builds

A resolution that keeps both sides' lines as they were, or moves a
save-state version, is pushed without a local build. CI builds and tests
it, because a build of the crate's tests takes many minutes. Build and
run the tests the conflict touches only where the resolution writes code
that neither side had, such as a call changed to fit the other side's
new signature.

## Save-state versions

When both sides raised a version (`WIN32_VERSION` and the like), the
branch takes the next free number, and main's joins the versions the
branch loads (`WIN32_LOADS`, its comment, and a line in
`WIN32_LAYOUTS`).

Main's saves of the clashing number don't hold what the branch added, so
the branch's own gates that named it move to the new number too: a
`Since<N, _>`, an `Until<N, _>`, a `*_SAVED` constant.

`python -I tools/win32_layout.py` prints the new `WIN32_LAYOUTS` hash
without a build. It exits with 1, saying what to change, while the
table's last line isn't `WIN32_VERSION` with that hash.

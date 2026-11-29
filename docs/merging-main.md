# Merging main into a branch

The steps for a save-state version both sides raised, and the reasons
for some rules about merging main. The rules that always apply are in
step 4 of "A pull request's lifecycle" in [AGENTS.md](../AGENTS.md):
when to check for conflicts, who merges main, which clashes to look for,
when a resolution needs a local build, and which number a save-state
version takes. This page adds to them and replaces none of them.

Main moves on while a pull request is in draft, so AGENTS.md asks for
the check before it is marked ready. GitHub's `mergeable` reads
`UNKNOWN` while GitHub computes it, and can describe the old head for
minutes after a push.

## Local builds

AGENTS.md leaves some resolutions to CI because a build of the crate's
tests takes many minutes. The tests the conflict touches are built and
run locally only for code that neither side had, such as a call changed
to fit the other side's new signature.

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

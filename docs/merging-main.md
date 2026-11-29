# Merging main into a branch

Examples and steps for resolving conflicts with main. The rules that
always apply are in step 4 of "A pull request's lifecycle" in
[AGENTS.md](../AGENTS.md): when to check for conflicts, who merges main,
and when a resolution needs a local build. This page adds to them and
replaces none of them.

GitHub's `mergeable` reads `UNKNOWN` while GitHub computes it, and can
describe the old head for minutes after a push.

## Lines that clash

Lines that compile on each side can still clash once both are kept:

- two imports of one name;
- two items or match arms for the same thing;
- or one side's call to what the other renamed.

A resolution that keeps both sides' lines doesn't get a local build,
since a build of the crate's tests takes many minutes. An example of
code that neither side had is a call changed to fit the other side's new
signature.

## Save-state versions

When both sides raised a version (`WIN32_VERSION` and the like), main's
joins the versions the branch loads in `WIN32_LOADS`, its comment, and a
line in `WIN32_LAYOUTS`.

Main's saves of that number don't hold what the branch added. So the
branch's gates that named the number move to the new one too: a
`Since<N, _>`, an `Until<N, _>`, a `*_SAVED` constant.

`python -I tools/win32_layout.py` prints the new `WIN32_LAYOUTS` hash
without a build. It exits with 1, saying what to change, while the
table's last line isn't `WIN32_VERSION` with that hash.

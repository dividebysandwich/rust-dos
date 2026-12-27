<!--
Open the pull request as a draft. It stays one until it is reviewed and
shown to improve on main: see "A pull request's lifecycle" in AGENTS.md.

Keep every heading. Under one that doesn't apply, write "N/A" and why.
Replace the comments. Don't wrap your text by hand: GitHub shows each line
break in a description.
-->

# What changes

<!--
Open with what a user notices, in plain words: what happens on main, in
which program and with which settings, and what happens with this change. If
no user notices it, as with a refactor, say so first.

Then how it works, as briefly as a reviewer needs. Explain what it breaks,
such as save states that no longer load.

For a change to what the emulated BIOS, DOS, Windows or hardware does, give
each claim about the real system with its source: the probe or the document
and section (docs/real-behaviour.md).
-->


# Related issues

<!-- Such as "Fixes #123" or "Refs #123". -->


# Evidence

<!--
What shows that this improves on main: the game or program you ran on a
build of the branch, and what it did on main and here, with the commit and
the settings, or the tests or measurements. Say how to repeat it.
-->

Run on:

- [ ] Linux
- [ ] macOS
- [ ] Windows


# Regression check

<!--
The tier and why, and the other programs you ran on main and on the branch
("Checks in proportion to the change" in AGENTS.md).
-->


# Release notes

<!-- A draft of the notes, if users should read about this change. -->


# AI models

<!--
Required if a model wrote any part of this pull request: code, tests,
documentation or this text. Name each by its ID or by the name the tool
that ran it shows, with its effort setting if you like, and say what it
did, such as "claude-opus-5-5: the fix, its tests and this description"
or "Gemini 4 Neon (Medium): the fix". The name has to say which model and
which version: "Claude", "GPT", "Copilot", "Claude Opus" or an alias such
as `opus` isn't enough. Name the reviewing model too, and any model
that gave a decision or a design (docs/choosing-a-model.md). If no model was
used, write "None".
-->


# Checklist

<!--
Tick a box once it is true of the branch's head. Don't remove any. Where one
doesn't apply, leave it unticked and add "N/A:" and why.
-->

Before the review:

- [ ] **Understood:** I have read the whole diff and can answer questions about it. Parts that are hard to follow have comments.
- [ ] **Real behaviour:** if this changes what the emulated BIOS, DOS, Windows or hardware does for a program, a probe on the real system, on an emulated real PC that runs it (86Box), or on real Windows booted in rust-dos where `docs/real-behaviour.md` allows that, shows that the real one does the same. The probe's source and output are in this pull request. Where `docs/real-behaviour.md` accepts documentation instead, it is cited by section.
- [ ] **Tests:** I added or updated tests that fail without this change, and the assertions and goldens that held the old behaviour.
- [ ] **Documentation:** I updated what this change makes wrong or incomplete: the files in `docs/`, `CONFIGURATION.md`, `REFERENCE.md`, `README.md` and the on-line help.
- [ ] **Style:** new code is in rustfmt's style, the lines around it aren't reformatted, and `cargo clippy` gives no warnings for it.
- [ ] **Commits:** each one builds, does one thing and has a message that says what.

Review:

- [ ] **Review run:** a fresh session or another person, not the context that wrote the change, reviewed all of it (the `/code-review` command in `docs/pull-requests.md`, or its equal).
- [ ] **Review addressed:** each finding was checked against the code. Confirmed ones are fixed and pushed, or have an issue. A comment here explains the judgement calls, and gives the evidence for each rejected finding.
- [ ] **Evidence pass:** if this changes what the emulated BIOS, DOS, Windows or hardware does for a program, another fresh session ran the evidence pass in `docs/real-behaviour.md` after the review's fixes and before the validation, and each of its findings is settled as that section says.

Ready:

- [ ] **Validated after the review:** the evidence above is from a build with the review's fixes, and shows a clear improvement on main.
- [ ] **No regressions:** the checks that the change calls for are done and listed above, timings included if it is made for speed or changes performance-sensitive code.
- [ ] **Merges with main:** `git merge-tree --write-tree origin/main origin/<branch>` finds no conflict.

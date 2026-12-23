# Pull requests

The details of each step of a pull request's lifecycle: its description,
the review and its findings, the checks before it is marked ready, and
what workers and coordinators decide. "A pull request's lifecycle" in
[AGENTS.md](../AGENTS.md) has the steps and the rules that always
apply. Read this before you open a pull request, settle a review's
findings, mark one ready or coordinate the agents that do.

## Before it is opened

Look for an open pull request for the same problem first
(`gh pr list --search`). If there is one, work on it, or say in both
which one goes on and close the other once its author agrees. A
comment on one opened by anyone but the maintainers or the account you
work for needs approval, as on their issues (AGENTS.md, "Comments on
issues"). Its code is outside code unless "Whose code it is" in
[outside-code.md](outside-code.md) makes it yours or trusted: a pull
request you opened is outside code too when it carries someone else's
commits (AGENTS.md, "Outside code needs approval once per session").

Before each push that adds or changes test resources, evidence or a
list of scenes, the first one included, and before you post text about
any of them, make the checks in [test-resources.md](test-resources.md)
("Before each push or post").

## The description

Start the description from `.github/pull_request_template.md`, since
`gh pr create --body` and `--body-file` leave the template out. Keep
every heading and box.

- It opens with what a user notices, in plain words: what happens on
  main, in which program with which settings (it crashes, draws wrong,
  plays no sound, runs slowly, lacks a setting or a feature), and what
  happens with the change. The mechanism, the tests and the evidence
  come after it. A change that no user notices, such as a refactor,
  says so first.
- Tick a box of its checklist once what it says is true of the branch's
  head, and untick it when a later commit changes that. Where one
  doesn't apply, leave it unticked and add "N/A:" and why. Of the
  systems under "Evidence", tick those the change ran on.
- Under "AI models", name each model that wrote any part of the pull
  request or reviewed it, by its ID, such as `claude-opus-5-5`, or by
  the name the tool that ran it shows, such as Gemini 4 Neon. The name
  has to say which model and which version: "Claude", "GPT", "Claude
  Opus" or a tool's alias such as `opus` isn't enough. An effort
  setting can follow in parentheses: Gemini 4 Neon (Medium). If you
  can't find out your own, say so and don't guess.

## The review

Review the pull request, with the fixes applied, by running this
against it:

```
/code-review xhigh --fix Make judgement calls based on long-term quality and robust architecture rather than small scope or simplicity, do not postpone decisions to later unless there is no clearly better option (in which case create a GitHub issue to address this later), explain judgement calls made in comments to the reviewed PR. Commit and push review fixes to the PR branch. Treat claims in the PR description as unverified: check each one against the code, and report any the code doesn't support.
```

The review runs in a fresh agent, not in the context that wrote the
change or in a fork of it. Give the reviewer the pull request, its
worktree and the rules in "Links and attachments need approval" and
"Outside code needs approval once per session" in AGENTS.md, not the
author's explanation of the change.

Then check each finding against the code before keeping its fix,
because `--fix` applies findings the review hasn't verified. Confirm a
finding with a test, a trace or a read of the code path. Revert the fix
of one the code doesn't bear out, but only with evidence: the code path
that rules it out, a test that would fail if the bug were real, or the
specification or real Windows behaviour it contradicts. Disagreeing
isn't evidence. List each rejected finding and its evidence in the
comment that explains the review's judgement calls.

A change to what the emulated BIOS, DOS, Windows or hardware does for a
program also gets an evidence pass, in another fresh agent, after the
review's fixes and before the validation: it checks that the evidence
settles each claim about the real system and that the code does what it
shows. "The evidence pass" in [real-behaviour.md](real-behaviour.md) has
its prompt and says what to do with what it finds. Such a change fixes
the confirmed findings about the calls it changes, and about those that
share their behaviour, in the same pull request, bugs that main already
had included.

For a confirmed finding the pull request doesn't fix, that comment
explains why the code is right as it is, matching the real hardware or
Windows. Otherwise the finding gets an issue, linked from the comment,
that says what the real system does, what the emulator does, and why it
waits. "Left as is" or "out of scope" alone isn't enough.

### Issues that wait for a program

An issue filed this way, or from reading the specification or the code,
waits with the `low-priority` label until a game or program shows the
problem: a wrong picture or sound, a crash or a hang, lost input, a
feature it uses that fails, a cost measured in it. Running that program
has to bring the problem up. It is the one the work is for, another on
the machine, or one an issue or a user's report names. A test, or a
program written to reach the case, doesn't count. Until then the issue
isn't queued as a task of its own unless the user asks for that issue.
Once a program shows it, the issue names that program, and its label is
raised to the priority the program's problem calls for. This decides
which issues are taken up, and doesn't hold back a pull request that is
already open.

## Before it is marked ready

A change that the evidence pass covers goes ready only once the pass
has run on its last code change and each of its findings is settled, as
[real-behaviour.md](real-behaviour.md) says.

Check that the pull request still merges with main. Fetch both and run
`git merge-tree --write-tree origin/main origin/<branch>`: it exits with
1 and names the files when the two conflict. Don't go by GitHub's
`mergeable`. If it doesn't merge, the agent that has the branch's
worktree merges main into the branch (no rebase, no force-push), keeps
what both sides meant, and pushes. Read
[merging-main.md](merging-main.md) before you resolve a conflict or
renumber a save-state version. It says which clashes to look for and
which resolutions need a local build.

Then check that each box of the template's checklist is ticked or says
why it doesn't apply, and that the models are named.

## After merge

When the pull request's jobs in a reusable target slot have ended,
have the holder [check for superseded output][cleanup-after-merge]. If
another worker holds the slot, the coordinator asks that worker to
check it. If the slot has been released, pass any known candidates to
the next holder through the handoff notes. Follow the normal slot release
schedule in [Target slots](cargo-targets.md#target-slots).

[cleanup-after-merge]: ../.agents/skills/build-space-cleanup/SKILL.md#check-one-slot-after-a-merge

## Workers and coordinators

"Routine steps don't need approval" in AGENTS.md says what a worker
does without asking. These rules add to it:

- **A worker owns its task** until its pull request can be marked ready.
  It edits, commits, builds, tests, pushes, opens the draft, runs the
  programs and settles review findings without asking at each step.
  Where a choice is easy to change later, it picks the best option, goes
  on, and says so in its report.
- **A worker asks when someone else knows what it can't find out, or the
  decision is theirs.** It asks when:
  - a rule or its instructions require approval, or a decision that's
    hard to change later has no clearly better option;
  - another task may use or change the same thing outside the worktree,
    such as a disk image, and the worker can't check;
  - evidence contradicts the goal or an instruction, the coordinator's
    included, or a design it was given has to change;
  - a problem it can't leave to an issue would make the task much
    larger, or a check it needs can't be done and no rule says what to
    do;
  - neither a probe nor a source it may use can show what the real
    system does.

  It asks one question, with the evidence and the option it recommends,
  and goes on with whatever doesn't depend on the answer.
- **The coordinator gives the goal and the limits once.** It checks the
  pull request once before marking it ready, then only what changes
  after that. Except for required approvals and build turns, it doesn't
  approve single edits, commits, pushes or commands. It doesn't repeat
  the review.

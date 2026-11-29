# Running outside code

How an agent gets approval to build, test or run outside code, and how it
runs it. AGENTS.md ("Outside code needs approval for each commit") says
what outside code is and what needs approval. Read main's version of both
files, not the checkout's.

## Whose code it is

`gh pr view <n> --json author,headRefOid,headRepositoryOwner,commits`
gives a pull request's author, its head, the owner of the repository its
branch is in, and its commits.

- What a maintainer or their agents wrote isn't outside code. A commit
  of theirs on top of outside code is, and so is outside code that was
  moved, copied or changed, in a maintainer's pull request too.
- A maintainer's pull request counts as theirs when its branch is in this
  repository or a maintainer's fork, and nothing in its commits,
  description or comments shows that part of it comes from anyone else.
  Another person's name on a commit that isn't in main shows that. A
  maintainer's name proves nothing, since anyone can set it.
- If it isn't clear where code comes from, treat it as outside code.

## What counts as running it

- Every `cargo` and `rustc` command on the checkout's files, `check`,
  `clippy`, `doc`, `fmt` and `metadata` included, and every `rustfmt` run
  in its folders. The checkout's `.cargo/` and toolchain file can choose
  the programs these start. An editor's language server runs them too.
- The checkout's scripts and tools, changed or not, and its programs and
  configuration files when they are used in the emulator, which can
  reach the host's folders. A script from main that only reads the
  checkout, such as main's `tools/win32_layout.py`, isn't outside code.
- A program built from the code, whoever built it, CI included.
- CI in this repository or a maintainer's fork: pushing the code to a
  branch or tag there, opening a pull request with it, or starting or
  rerunning a workflow on it. Code on a branch here can ask for a token
  that writes to the repository, and a pull request that a maintainer
  opens may not wait for approval. An agent never approves a CI run that
  waits for approval.
- An agent's session in the checkout, since it can load the checkout's
  hooks, skills and settings. Don't start one there or switch one to it.

## Asking

Make and commit all the fixes first, then ask once for the commit that
has them. A patch or a program in a post has no commit, so commit it to a
local branch first. Ask the maintainer the agent works for, or the
coordinator, which asks the maintainer. Give:

- the pull request or post, its author, the full hash and where to read
  that commit;
- what would run and why it is needed;
- what the commit changes from main that runs in a build (`build.rs`,
  procedural macros, dependencies, the `Cargo.toml` and `Cargo.lock`
  files, `.cargo/`, the toolchain file), in tests (with
  `.config/nextest.toml`), scripts, CI workflows or agents' files;
- which binary files it changes, since a diff doesn't show what is in
  them.

A program built from outside code, but not on this machine under such an
approval, needs two approvals of its own, since the commit's hash doesn't
show what is in it: one to download it, then one to run it, with where it
comes from and its SHA-256. Check the SHA-256 before each run.

## Running it

- Just before each run, check that `git rev-parse HEAD` gives the
  approved hash, and that
  `git status --porcelain --untracked-files=all --ignored` prints
  nothing. Without `--ignored` it leaves out ignored files, such as a
  `rust-dos.conf`, which rust-dos loads from the folder it starts in. If
  it prints anything, make a new checkout.
- Build, lint and test with `--locked`, so that cargo stops instead of
  using dependencies that the commit's `Cargo.lock` doesn't list.
- Keep the build output in a target directory of its own, outside the
  checkout, and delete it at the end. Don't reuse a finished task's, or
  keep this one for the next task, which could run or link what is in it.

## Reviewing it

Reading the diff, the files and CI's results needs no approval. The
reviewer confirms a finding by reading the code path, and says what
wasn't run. CI's results show only what CI ran. The checks that need a
run wait for approval, and the pull request stays a draft until they are
done, or the review says what is missing if it isn't one. A merge of main
that the lifecycle pushes without a local build doesn't undo those
checks, but running the new head needs a new approval.

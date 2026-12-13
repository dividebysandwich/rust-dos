# Running outside code

How an agent gets approval to build, test or run outside code, and how it
runs it. AGENTS.md ("Outside code needs approval for each commit") says
what outside code is and what needs approval. Read main's version of both
files, not the checkout's.

## Whose code it is

`gh pr view <n> --json author,headRefOid,headRepositoryOwner` gives a
pull request's author, its head and the owner of the repository its
branch is in. For its commits, run `git fetch origin main pull/<n>/head`
and then `git log --format=fuller origin/main..<head>`, with the head's
hash, where `origin` is this repository. `gh`'s own list of commits
isn't enough. It leaves out who committed them, and it starts at the
branch the pull request is for, so one for another branch than main
doesn't show that branch's commits.

- What a maintainer or their agents wrote isn't outside code. A commit
  of theirs on top of outside code is, and so is outside code that was
  moved, copied or changed, in a maintainer's pull request too.
- A maintainer's pull request counts as theirs when its branch is in this
  repository or a maintainer's fork, and nothing in its commits,
  description or comments shows that part of it comes from anyone else.
  Another person's name on a commit that isn't in main shows that. A
  maintainer's name proves nothing, since anyone can set it.
- If it isn't clear where code comes from, treat it as outside code.
- A file attached to a post isn't one of this repository's files, even
  when its address is under the repository's. A commit that is on none
  of this repository's branches, tags or pull requests isn't the
  repository's either, and nor are its files: GitHub shows a fork's
  commits under this repository's address too. A link to one is a link
  outside this repository (AGENTS.md, "Links and attachments need
  approval").

## What counts as running it

- Every `cargo` and `rustc` command on the checkout's files, `check`,
  `clippy`, `doc`, `fmt` and `metadata` included, and every `rustfmt` run
  in its folders. The checkout's `.cargo/` and toolchain file can choose
  the programs these start. An editor's language server runs them too.
- The checkout's scripts and tools, changed or not, and any of its files
  that the emulator runs or loads, such as a program, a configuration, a
  game package or a save state, since these can reach the host's
  folders. A script from main that only reads the checkout, such as
  main's `tools/win32_layout.py`, isn't outside code.
- A program built from the code, whoever built it, CI included.
- CI in this repository or a maintainer's fork: pushing the code to a
  branch or tag there, or to the branch of a pull request opened there,
  which can be in its author's fork; opening, reopening or marking ready
  a pull request with it; or starting or rerunning a workflow on it.
  Code on a branch here can ask for a token that writes to the
  repository, and a run that a maintainer's account starts may not wait
  for approval. An agent never approves a CI run that waits for
  approval.
- An agent's session in the checkout, since it can load the checkout's
  hooks, skills and settings. Don't start one there or switch one to it,
  and don't put the checkout inside a folder that a session works in,
  such as main's checkout: an agent that reads a file there can load the
  instructions and skills next to it.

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

The approval covers only what was asked for. One to run the tests on
this machine doesn't cover pushing the commit, which starts CI.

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
- Start only the approved command in the checkout, and keep the session
  in main's, such as with `(cd <checkout> && cargo build --locked)`. The
  parentheses keep the shell's folder as it was. `.cargo/` and the
  toolchain file are looked for from the folder cargo starts in, so a
  build started in main's checkout would use main's.
- Build, lint and test with `--locked`, so that cargo stops instead of
  using dependencies that the commit's `Cargo.lock` doesn't list.
- Keep each approved commit's build output in a target directory of its
  own, outside the checkout, and delete it once that commit's runs are
  done. Don't use one that had another commit's or task's output, and
  don't let another commit or task use this one, since its builds could
  run or link what is in it. The advice in AGENTS.md ("Several agents on
  one machine") to reuse target directories isn't for outside code.

## Reviewing it

Reading the diff, the files and CI's results needs no approval. The
reviewer confirms a finding by reading the code path, and says what
wasn't run. CI's results show only what CI ran. The checks that need a
run wait for approval, and the pull request stays a draft until they are
done, or the review says what is missing if it isn't one. A merge of main
into the branch that the lifecycle doesn't ask to build locally doesn't
undo those checks, but pushing or running the new head needs a new
approval.

---
name: game-survey
description: Test many games in the rust-dos emulator in bulk and file an informative GitHub issue for each distinct emulator problem they show. Takes a directory with one folder or archive per game, or a curated collection that keeps each game in an archive and its DOSBox launchers in a separate metadata archive, gives every game a short play session, and reports which games work, which fail and why. Files issues only and fixes nothing. Use when asked to survey, smoke-test, sweep or triage a game collection or a folder of games, or to find and report what breaks across many games.
argument-hint: <directory> [minutes-per-game] [--jobs N] [--filter REGEX] [--limit N] [--resume]
---

# Game survey

A survey plays many games briefly and turns what goes wrong into
issues that someone can pick up without replaying the survey. It finds
and reports, and fixes nothing: `game-polish` and `deep-polish` fix,
one game at a time. The issues are the product, so each one has to say
which game and version, which settings, how to get from power-on to the
problem, and what the emulator showed when it happened.

Read these before the first game:

- `docs/llm-debugging.md` and the `debug-emulator` skill, for launching,
  input, screenshots and stopping.
- `.claude/skills/game-polish/SKILL.md`: Phase 0 steps 3 to 5 (the
  shared build, the launch loop, the watcher), and in Phase 1 "What
  counts as a finding" and "Recording a finding". This skill uses them
  as they are and says only what changes.
- "Before each push or post" in `docs/test-resources.md`, which every
  issue's text has to pass.

## Arguments

- **directory** (required): where the games are. "Finding the games"
  below says which layouts are recognised. If none is given, ask.
- **minutes-per-game** (default 10): play time for each game, counted
  from the moment the game is running. Setup doesn't count, but has a
  limit of its own (Phase 2, step 1).
- **`--jobs N`** (default 3): games played at once, each by a session
  of its own. Lower it when the machine is short of memory or other
  agents are running emulators (`rust-dos-lock status`).
- **`--filter REGEX`**: only the games whose name matches.
- **`--limit N`**: stop after N games, counting those already done
  under `--resume`.
- **`--resume`**: continue a survey from its ledger (Phase 0, step 3)
  and skip the games it already has a result for.

Given no `--limit` and a collection of thousands of games, ask how many
to play and in what order (alphabetical, by year, a random sample)
before starting.

## Rules that hold for the whole survey

- **The collection is read-only.** Never unpack, write or run anything
  inside it. Every game is copied or unpacked into the survey's work
  folder, and the emulator writes only there.
- **Nothing of the game's goes into the repository or a post:** no game
  files, screenshots, save states, recordings or memory dumps. Describe
  what a screenshot shows instead. Hashes of the game's files are fine.
- **Never say where a copy came from.** An issue names the game, its
  release (floppy, CD, a digital re-release) and its version, and gives
  hashes of its main program. It doesn't name the collection, its
  maintainers, a download site, or the host's paths. A collection's
  short folder names and launcher names give it away too: use the
  game's own name.
- **Issues only.** No branches, pull requests or fixes. A cause found
  while narrowing a finding goes in the issue's "Where it goes wrong".
- **Approvals.** Comments on issues opened by anyone other than the
  maintainers wait for approval of their text ("Comments on issues" in
  `AGENTS.md`). Links in issues and comments are not opened without
  approval ("Links and attachments need approval"). Give every session
  you start both sections of `AGENTS.md`, and "Outside code needs
  approval once per session".

## Phase 0: set up

1. **Work folder.** One folder for the survey, `$W`, outside the
   repository and outside the collection, on a drive with room for the
   unpacked games that are running at once and for the kept copies of
   games with findings (step 2 of Phase 4). If the user's instructions
   name a place for game data, use it.
2. **Build** once, as `game-polish` Phase 0 step 3 says, and record the
   commit (`$C`) and `$BIN` in `$W/build.txt`. Every session runs that
   `$BIN`, and every finding is against `$C`. A survey that runs for
   days keeps one commit: a newer build starts a new survey with a
   ledger of its own. `--resume` takes `$C` and `$BIN` from
   `build.txt` and doesn't build the latest commit. If that build's
   folder is gone, it builds `$C` again, with `$C` in place of
   `origin/<default>` in `game-polish`'s commands.
3. **Ledger.** `$W/ledger.tsv`, one row for each game found in Phase 1:
   `id` (a number in the order Phase 1 found the games, such as `0042`,
   since two releases of a game share its name), `name`, `year`,
   `layout`, `source` (its path in the collection), `status`
   (`queued`, `running`, or an outcome from Phase 2 step 5), `issues`
   (numbers), `note`. The coordinator alone writes it; sessions write
   `$W/games/<id>/result.json`, and the coordinator copies each into
   the ledger when the session ends. `--resume` reads it, and for every
   `running` row stops the emulator by the PID in its folder's
   `emu.pid` (the watcher ends with it), empties the folder, and puts
   the row back to `queued`. Then it goes on.

## Phase 1: find the games

Walk the directory from the top and stop descending at each folder or
file that is a game. Recognise a game by what it holds, not by the
names of the folders above it. Write every game into the ledger, and
the folders that matched no layout into `$W/unrecognised.txt` with what
they hold, then show the user the counts by layout before playing.

### Layouts

1. **A folder per game.** A folder with a program (`.EXE`, `.COM`,
   `.BAT`), an installer, a disc image, or a configuration
   (`rust-dos.conf`, `dosbox.conf`, a GOG install's DOSBox files) is a
   game. Its name gives the game's name and year when it is written as
   `Name (Year)`.
2. **An archive or image per game.** A `.zip` or `.7z` file is a game
   package (`GAME-PACKAGES.md`) when it holds a configuration, else a
   game's files. A CD image (`.iso`, `.cue` with its `.bin`, `.chd`)
   or a floppy or hard disk image (`.img`, `.vhd`) is a game on its
   own. Images that differ only by a disc number (`(Disc 1)`, `(CD2)`,
   `Disk 1 of 3`) are one game, its discs in order.
3. **A curated DOSBox collection.** Large collections made for DOSBox
   split each game in two:
   - The game's files: an archive per game, named `Name (Year).zip`, in
     a folder of the collection (`<top>/<tree>/<Collection>/`). The
     archive holds one top folder, the game's short name (eight
     characters or fewer, made from the game's name), with the game
     installed in it, its disc images under `<short>/cd/` where it has
     any, and an empty marker file named after the game.
   - The launchers: a separate metadata archive, in `<top>/Content/`,
     holds for every game `<tree>/<Collection>/!<kind>/<short>/` with
     the game's `dosbox.conf`, a launcher batch file `Name (Year).bat`,
     `install.bat`, and `Extras/` (alternate launchers, manuals).
     `!<kind>` is a folder whose name starts with `!`, such as `!dos` or
     `!win3x`. The same layout may also be there unpacked.
   - The `dosbox.conf`'s `[autoexec]` mounts paths relative to
     `<tree>`, the folder above `<Collection>`, which the launcher
     changes to before it starts DOSBox: `mount c .\<Collection>\`
     then `cd <short>`, or `mount c .\<Collection>\<short>\` and
     `imgmount d .\<Collection>\<short>\cd\<image> -t iso`.
   - A Windows 3.x game's archive carries the Windows it runs on, where
     it needs one: a `WINDOWS` folder, `AUTOEXEC.BAT`, `CONFIG.SYS` and
     a `run.bat` that the configuration calls. `<tree>/util/` holds
     the collection's own DOSBox builds and helper programs in
     archives, which a survey doesn't need.

   Match a game's files with its launchers by the short name: the top
   folder in the game's archive is the `<short>` folder in `!<kind>`.
   The batch file's name in that folder is the game's full name.
4. **A collection in year folders.** Collections set up for rust-dos
   (and some later ones for other emulators) keep each game in
   `<Collection>/YEAR/NAME/`, with `YEAR` four digits, and its launchers
   in `<Collection>/!<kind>/YEAR/NAME/`: `NAME.conf` and `NAME.bat`.
   "Making a game's configuration" (`make-config`) in CONFIGURATION.md
   describes it.
5. **Folders of folders.** A tree of categories, platforms or letters
   with games further down. Descend until one of the layouts above
   matches.

Leave out what isn't a game: utilities, drivers, the collection's own
tools and front ends, manuals and soundtracks. A game in two releases
(a floppy and a CD version) is two rows.

## Phase 2: play each game

Start a session for each game, at most `--jobs` at once, and start the
next one as soon as a session ends. Each session is a subagent with its
own emulator, port, log and folder `$W/games/<id>/` (called `$G`
below), and the brief has: the game's ledger row, `$BIN` and `$C`, the
minutes, this file, the rules in "Rules that hold for the whole
survey", and the `AGENTS.md` sections named there. Sessions record
findings; they don't file issues (Phase 3 does).

1. **Make the copy** in `$G`, and limit setup to about 10 minutes. A
   game that isn't running by then gets the outcome `setup` or an issue
   (step 5 says which). A finding that stops setup is narrowed as step
   3 says, and its few minutes don't count toward the 10. When a changed
   setting gets past it, play the minutes with that setting.
   - Layouts 1 and 2: copy the folder, or unpack the archive, into
     `$G/c`. A package or a folder with a configuration is started by
     giving its path to `$BIN`, which imports it as a dropped file
     would; else mount `$G/c` with `-d`. A CD image stays where it is,
     since the emulator only reads it. Copy a floppy or hard disk image
     into `$G` and start with the copy: the game and the emulator write
     to it.
   - Layout 3: rebuild the part of the collection the game needs, with
     the same relative paths: unpack the game's archive into
     `$G/<tree>/<Collection>/`, its `!<kind>/<short>/` folder from the
     metadata archive into `$G/<tree>/<Collection>/!<kind>/`. Start
     `$BIN` with the path of that `dosbox.conf`. If the log says a path
     "isn't there from any folder it was looked for from", the rebuilt
     layout is wrong: fix the copy, not the configuration.
   - Layout 4: copy `YEAR/NAME` and `!<kind>/YEAR/NAME` into `$G` with
     the same relative paths, read `NAME.bat` for how it starts
     rust-dos, and start `$BIN` the same way.
   - An import (a package, a folder with a configuration, a
     `dosbox.conf`) writes a game profile into the `games` folder beside
     the configuration file, and fails under `--no-config`. Without
     `--config` that is the user's own configuration, whose settings
     would also go under the game's. So write `$G/rust-dos.conf`, empty
     but for `mt32roms` and `sc55roms` under `[sound]` where the machine
     keeps those ROMs, and start every import with
     `--config $G/rust-dos.conf`. Only a plain folder started with `-d`
     takes `--no-config`, as in `game-polish`.
   - In every layout, start `$BIN` with `$G` as the working directory,
     since once a game's profile ends the emulator's C: is the host
     folder it started in. Add the debug server, the log and the output
     files of `game-polish` Phase 0 step 4, and start the watcher of its
     step 5. Use the configuration's own settings, `cycles` included:
     they are what a player of the collection gets. Change one only to
     narrow a finding, and say so in the finding and in every finding
     made after it. Change it in the configuration the launch reads, not
     in the profile in `$G/games`: each launch of a `dosbox.conf` makes
     a new profile from it, and a package's profile is made again when
     its configuration changes. In a `dosbox.conf`, put the setting in a
     `[rust-dos]` section. A configuration of rust-dos's own (a
     package's `rust-dos.conf`, layout 4's `NAME.conf`) has no
     `[rust-dos]` section and only warns about one: put the setting in
     its own section there, such as `[emulator]` or `[sound]`. Take it
     out again when it has served.
   - To reach a part of the game its launcher's menu doesn't offer, or
     to run one of its programs by hand, edit the commands that run
     inside the emulator: the copy's `[autoexec]` (or `[launch]`), or
     the game's own batch file that they call. Layout 3's
     `Name (Year).bat` runs on the host and starts DOSBox, so rust-dos
     never reads it. Leaving the launcher with Ctrl+C ends the game's
     profile and its drives, and there is no way back into them but a
     new launch.
   - A launcher that shows a menu (sound card, video mode, language)
     gets its default choice first, or with no default the first one
     the configured machine can show (no Tandy graphics on a VGA
     machine). Try others only to narrow a finding.
2. **Play.** Once the game runs, write the time the minutes end to
   `$G/end-at`, and check the clock against it rather than guessing.
   Cover, in this order, as far as the minutes go:
   1. the start: the launcher, the installer or setup if it runs on the
      first start, and the game's own sound and video setup, with the
      configuration's sound card chosen;
   2. the intro, title screen and every menu and options screen;
   3. a new game, played as a player would: move, act, open the map or
      inventory, die if that's quick, save, load the save;
   4. quit to DOS (or Windows) and check the screen and video mode that
      come back. Save step 5's `end.*.json` first: where the commands
      that run in the emulator reach `EXIT` (layout 4's `NAME.conf`
      with `exit=true`, or a batch file of the game's that ends with
      it), rust-dos closes when the game ends (the log's last line is
      `[SHELL] Exiting Emulator via command...`). That is the expected
      end, not a crash, and leaves no prompt to check. The import of a
      `dosbox.conf` leaves out its own `EXIT`, so there the game's
      profile ends instead: its drives go back and the prompt says the
      game has ended. A game with no way to quit ends with
      `/api/control/reboot_shell`: say so in the result, and don't take
      the prompt that follows for the game's, since the profile has
      ended with it.

   Work in the act-then-look loop of `debug-emulator`, and look at each
   screenshot. Every couple of minutes read the watcher's `alerts.log`
   and `trouble.log`, and the audio peak in
   `/api/status?reset_peak=true`, the loudest sample since your previous
   such read. Before you file "no sound" or "silent", record `/ws/audio`
   over the scene and look for non-zero samples, since a peak can read 0
   when the game made sound, as when another reader reset it. When keys
   do nothing, find the game's controls before calling that a finding:
   read its manual if the copy has one, or the scan codes its keyboard
   handler compares (the INT 9 vector at `0000:0024`). Save a state at
   each new screen or area into `$G/states/`, with `/api/stats` and
   `/api/status` beside it, as `game-polish` asks.
3. **Record each finding** as `game-polish`'s "Recording a finding"
   says, into `$G/findings.txt`, with the capture in `$G/shots/` and the
   log lines around it. Reproduce it once from the nearest state and
   write how often it happens. Narrow it for a few minutes, not more:
   the instruction pointer and the interrupt, port or call where it
   goes wrong (`/api/log`, a short trace around it), the video mode and
   card fields, the audio fields. A failure that passes too fast for
   screenshots (a program that quits within a second) is caught with
   the breakpoints that stop at each program's start or end
   (`POST /api/breakpoints {"program_start":true}` or
   `{"program_exit":true}`), or by lowering the speed with
   `/api/speed`, before taking the pictures. A stop on a `wait_mode` or
   `wait_text` event (`resume {"until_wait":...}`) needs
   `--deterministic`, which a survey doesn't run with. For each finding
   also write its **signature**: the shortest line that another game
   showing the same cause would share, such as
   `trouble: Unhandled INT 2Fh AX=1687h`, `panic: <message>`,
   `invalid opcode 0F 0B at protected-mode entry`,
   `hang: tight loop polling port 3DAh bit 3`, or, when nothing better
   is known, the kind and the symptom (`graphics: palette black after
   mode 13h switch`).
4. **Tell the emulator from the game and the copy.** A finding is the
   emulator's when a real PC of the time, or DOSBox with the game's
   configuration, would run that part correctly. The makers of a
   layout 3 collection set up and checked each game in DOSBox, so a
   game that fails with the collection's own configuration is the
   emulator's problem until something shows otherwise, the import of
   that configuration included. A copy that misses files, a launcher
   that names a file the archive doesn't have, a game that is broken on
   real hardware too: those are the copy's or the game's. Another
   emulator can only be used for what it shows without input, since
   sessions never type into or click a window on the host desktop:
   started on a separate copy of the game (it writes to the game's
   folder), whether it stays up or exits, and its console output. Its
   picture isn't compared. Beyond that, write down what is known (the
   collection's configuration, the game's manual, how the hardware is
   documented to behave), and say in the finding what was compared.
   - A Windows 3.x game started from its own folder runs the Windows
     installed there, with the drivers it was installed with. Check
     its video driver against the card the import chose ("machine" in
     CONFIGURATION.md says when the import keeps DOSBox's S3), and
     test each of its programs: a disc can mix 16-bit and Win32s ones,
     which fail differently. Windows' mouse takes relative moves
     (`dx`, `dy`), which its acceleration enlarges.
5. **End the session.** Save `/api/stats` and `/api/status` as
   `$G/end.*.json` while the emulator runs (before the quit of step 2
   when it closes rust-dos), quit the game, stop the watcher and the
   emulator by their PIDs, and write `$G/result.json` with the outcome,
   the minutes played, what was covered (the list of step 2's parts
   reached, which says how much a `works` means), the findings with their
   signatures, the release and version, the SHA-256 of the main program
   and of each disc image, and the settings that ran (from `/api/status`
   or the log's import lines, as rust-dos settings). Outcomes:
   - `works`: played for the minutes with no finding;
   - `findings`: one or more emulator findings, the game played or not;
   - `copy`: the copy or its configuration is broken in a way a real PC
     or DOSBox would show too (missing files, a wrong path in the
     collection's launcher), with what is wrong;
   - `blocked`: the game needs what the session can't give (a serial
     number the copy lacks, a second player, a network peer, a device
     the emulator has no way to attach), with what it needs;
   - `setup`: not running when step 1's setup time ran out, for a
     reason no finding shows (an installer or a launcher the session
     couldn't get through in time), with how far it got;
   - `not-a-game`: found in Phase 1 by mistake.

   A game that doesn't start because rust-dos can't read its
   configuration, image or archive has `findings`, and so does a setup
   that fails on the emulator (a crash, a hang, a call the log says is
   unhandled).

## Phase 3: file the issues

The coordinator files, from every session's `result.json`, so that one
cause gets one issue across all the games that show it. File as results
come in, rather than at the end: a cause that is already filed then
only gains a game.

1. **Check each finding** against the files the session kept before
   filing it: the log lines it quotes, the addresses, the hashes, and
   each claim about the game's files. Sessions misread and mix up
   runs. Leave out the log-only lines that the real BIOS or DOS
   leaves unanswered too (a call the real system doesn't have is no
   gap), and findings the session couldn't tell from the game's own
   behaviour: list both in the report.
2. **Group by cause.** Findings with the same signature are one cause.
   Findings with different signatures can be one too, when the narrowing
   points at the same place (one unhandled call that leaves three games
   with black screens). Keep `$W/causes.md`: signature, issue number,
   games.
3. **Look for an issue first.** Search the repository's open and closed
   issues for the signature's key words (the interrupt and function,
   the port, the message) and for each game's name:
   `gh issue list --state all --search "<words>" --limit 30`.
   - An open issue covers it: if a maintainer opened it, or this survey
     did (`gh issue view <n> --json author`), comment with the new games
     and evidence, once the comment's text has passed step 7. Otherwise
     write the comment into the report for approval and post nothing.
   - A closed issue covers it: if it was closed as fixed
     (`gh issue view <n> --json stateReason` gives `COMPLETED`), that is
     a regression. File a new issue and link the old one. If it was
     closed as not planned or as a duplicate, file nothing for it: name
     it in the report with the new games.
   - The game has issues of its own for other problems: link them from
     the new one.
4. **Label.** Look at the repository's labels (`gh label list`) and
   invent none. Every issue gets `bug` (or `enhancement` for a feature
   the emulator lacks) and one priority label. A problem a player of a
   game meets (it doesn't start, crashes, hangs, draws or sounds wrong,
   loses input, runs below full speed) is `high-priority`. A gap seen
   only in the log that nothing visible depends on is `low-priority`,
   as "Issues that wait for a program" in `docs/pull-requests.md` says.
5. **Title.** What goes wrong and where. For one game: "Lemmings
   (1991): level select screen draws in wrong colours (Tandy video)".
   For several: the shared cause or symptom and the count, such as
   "Unhandled INT 2Fh AX=1687h stops DPMI start-up in 4 games".
6. **Body.**

   ```markdown
   ## What happens
   <one paragraph: what the player sees, hears or can't do>

   ## What should happen
   <one paragraph: what a real PC does, or DOSBox with the same
   settings, and how that is known (checked, documented, assumed)>

   ## Games
   | Game | Release, version | Main program (SHA-256, first 16) | Happens |
   |---|---|---|---|
   | <Name (Year)> | <CD, v1.2> | <hash> | every time / n of m / once |

   ## Settings
   <as rust-dos settings: machine, CPU and cycles, memory, video card,
   sound cards and MIDI, operating system (DOS version, built-in
   Windows), anything else the import set; for several games, what
   they share and where they differ>

   ## How to reproduce
   1. Start <the game> with the settings above at <commit>.
   2. <steps from power-on, with the keys pressed and the choices made>
   3. <the point where it goes wrong>

   ## Evidence
   <log lines, watcher figures (emulated_speed, fps, cpu_use),
   /api/status fields; a description of each screenshot; host paths
   taken out>

   ## Where it goes wrong
   <CS:IP or the address, the interrupt, port or call, a short trace;
   the emulator code that handles it, if found; else "unknown">

   Found at <commit> in a survey of <N> games, <minutes> minutes each.
   ```

   When an issue's steps only work past another finding (a setting
   changed to get further), file that finding first and give its
   number in "Settings", so each issue can be read alone.

   Leave a section out when it has nothing, apart from "What happens",
   "Games" and "How to reproduce", which every issue has. The states
   and screenshots stay in `$W`. Name them in the report, never in the
   issue.
7. **Check before posting.** Read the whole text of every issue and
   comment, and of each comment written into the report for approval,
   as "Before each push or post" in `docs/test-resources.md` says: no
   host paths (the log, the state replies and pictures of the prompt
   carry them), nothing of the survey's own files (the work folders,
   their paths and the ledger's ids, the names of states, screenshots
   and logs), no collection names, launcher names or short folder
   names, no serial numbers, nothing about where the copy came from.
   Describe what a file shows instead of naming it.
8. **Pace.** GitHub limits how fast an account can create content.
   Leave a few seconds between issues and comments, and when `gh`
   reports a secondary rate limit, wait the time it gives before the
   next one.

Write each issue's number into the ledger rows of its games and into
`causes.md`.

## Phase 4: finish

1. **Stop** every session's emulator and watcher by PID, and any poll
   loop the coordinator started.
2. **Clean up.** Delete `$G/c` and the rebuilt collection folders of
   games whose outcome is `works`, `copy`, `blocked`, `setup` or
   `not-a-game`.
   For games with findings, keep `$G` whole (the copy, states and
   shots), since a fix session starts from it.
3. **Report** to the user:
   - the directory, the layouts found and their counts, the commit, the
     minutes per game, and how many games were played;
   - the counts by outcome, and the `works` games as a list or a count
     when it is long;
   - a table of issues filed or commented on: number, title, games,
     priority;
   - the `copy`, `blocked` and `setup` games, each with what is wrong,
     missing or how far it got;
   - what waits for approval: each comment not posted, with its text
     and the issue, and each link the work needs;
   - the folders in `$W/unrecognised.txt`, if any;
   - where `$W`, the ledger and the kept game folders are.

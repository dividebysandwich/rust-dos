# Two Notepads on a booted Windows 98 SE or Windows 95

`check.py` checks the debugger's view of a Windows 95 or 98 booted from
a disk image: `GET /api/win9x`, `/api/win9x/resolve` and breakpoints
scoped to one process (`docs/llm-debugging.md`, "Processes of a booted
Windows 95 or 98"). It drives the debug server of an emulator that it
starts itself, from a saved scene with two copies of Notepad running.

## Releases and setup

- `win98se`: Windows 98 SE installed on a hard disk image, which isn't a
  fresh install and whose history is unknown, with the Windows 98 SE CD
  image as D:. `win98se.conf`: an S3 ViRGE, a Pentium III, 128 MB.
- `win95`: Windows 95 OSR2.5 installed on a hard disk image, mounted
  for the BIOS alone as the first hard disk (`2=` in `[drives]`). What
  else is installed on it isn't recorded here. `win95.conf`: a Voodoo3,
  a Pentium II, 256 MB and a Sound Blaster 16.

Both boot from the hard disk (`-boot`), with an overlay in the check's
folder, so the image doesn't change. The version of NOTEPAD.EXE is
unknown on both. `files.json` has the XXH3-128 of each image:

- `--arg disk98=FILE`, `--arg cd98=FILE` for `win98se`
- `--arg disk95=FILE` for `win95`

`check.py` stops if an image's hash differs.

## The scene

Windows has booted to the desktop, and two Notepads have been started
one after the other. Both are empty and untitled, and the second one is
in front with the focus. On Windows 98 SE the Welcome window that
Windows opens at the start is open behind them. How the Notepads were
started wasn't recorded. Start > Run, `notepad`, twice, gives that
picture.

This scene has no plan from power-on yet. `fixtures/run.py` can't play
one: it doesn't boot a writable disk image (its drives are folders and
read-only disc images), has no cache of states yet, and ends the
emulator at the last stop, where these checks would need to take it
over. The checks also run live, at `cycles=max`, with waits of host
time. So each check starts from a state of the scene, saved by hand:
start the emulator with the setup's configuration and the image as
above, wait for the desktop, open the two Notepads, and save a state
(`POST /api/state/save`) outside the repository. Give it with `--state
FILE`. The state and the files saved beside it are never committed.
Evidence from these checks gives the scene, the setup and the build,
and says that the run started from a saved scene.

## Running it

    python fixtures/windows-9x-notepad/check.py --setup win98se \
        --exe RUST-DOS --work DIR --state FILE \
        --arg disk98=FILE --arg cd98=FILE

Each check starts an emulator in a folder of its own in DIR (named
after the check, which mustn't exist yet), loads the state, and stops
the emulator by its process ID at the end. Each emulator takes the run
lock shared. DIR is outside any checkout. `-v` also prints the values
that it read: they come from Windows' memory, so don't commit or post
them.

- **scoped:** a breakpoint on USER32's `TranslateMessage`, scoped to the
  first Notepad, while text is typed into the second, then the same
  address with no process. It then puts a breakpoint scoped to the first
  Notepad at the return address of that call, which is NOTEPAD.EXE's
  own code at the same address in both, types into the second again,
  and switches to the first with Alt+Tab. At each stop it compares
  KERNEL32's current process with `FS:[30h]`. Last, it compares each
  module's size and entry in the list with its PE header in memory,
  where that page is present.
- **ended:** a breakpoint scoped to the second Notepad at NOTEPAD.EXE's
  entry point (from the module list), which doesn't run again, then
  Alt+F4 to close that Notepad. It reads the type byte of its process
  database before and after.
- **count:** how many aligned double words at FFFC0000h or above
  KERNEL32's image holds before its pointer to the module table. The
  search for that pointer tries each of them, so its address arithmetic
  has to wrap.
- **repeat:** two `--deterministic` runs (`--cycles 200000`) from the
  state, each with a breakpoint on `TranslateMessage` scoped to the
  first Notepad, Alt+Tab, and three stops.

`check.py` finds `TranslateMessage` through the module table and the
copy of USER32's headers that KERNEL32 keeps, with the fields that the
comment at the start of `src/debug/win9x.rs` lists. Nothing of Windows
is written into it.

## Results

Build: a release build of 11e36495 (`cargo build --release`), run on
Windows. Each setup ran once, from its own saved scene, with every
check, and printed `ALL PASS`. This is `win98se`'s output:

    == scoped
    PASS a Windows 9x is found
    PASS two NOTEPAD.EXE processes are listed
    PASS TranslateMessage is found in USER32's exports
    PASS the breakpoint is listed with its process
    PASS typing into the second Notepad doesn't stop at the first's breakpoint in 15 s
    PASS the same address with no process stops the second Notepad
    PASS FS:[30h] agrees with KERNEL32's current process
    PASS a breakpoint in NOTEPAD.EXE's code is set for the first
    PASS the second Notepad runs through that address without a stop in 15 s
    PASS after Alt+Tab the breakpoint stops the first Notepad
    PASS the stop names the breakpoint with its process
    PASS /api/disasm marks the breakpoint's row
    PASS /api/win9x/resolve names NOTEPAD.EXE in the first Notepad
    PASS KERNEL32.DLL's size and entry match its PE header in memory
    PASS at least KERNEL32's header was compared
    modules compared with their header: 1 of 9
    == ended
    PASS a Windows 9x is found
    PASS two NOTEPAD.EXE processes are listed
    PASS the second Notepad's process database has the type byte of Windows 98
    PASS a breakpoint is set for the second Notepad
    PASS Alt+F4 ends the second Notepad
    PASS its breakpoint is gone
    PASS the journal has breakpoint_removed with process_ended for it
    PASS its freed process database reads 0 in its type byte
    == count
    PASS a Windows 9x is found
    PASS two NOTEPAD.EXE processes are listed
    PASS KERNEL32's image points to the module table
    aligned double words at FFFC0000h or above before the module table's pointer: 856
    == repeat
    PASS a Windows 9x is found
    PASS two NOTEPAD.EXE processes are listed
    PASS three stops at the breakpoint, all in the first Notepad
    PASS a Windows 9x is found
    PASS two NOTEPAD.EXE processes are listed
    PASS three stops at the breakpoint, all in the first Notepad
    PASS both runs stop at the same instruction counts and times
    ALL PASS

`win95`'s differs in two lines: the type byte is Windows 95's, and the
count is 769.

- **scoped:** the module list has 9 modules for the first Notepad, and
  only KERNEL32's header page was present at the stop, so the other 8
  weren't compared with their headers.
- **repeat:** the three stops' instruction counts and emulated times
  depend on the state, so they aren't given here. Two runs from the same
  state on the same build give the same ones.
- The waits of 15 s are host time, outside deterministic mode. On a
  slower host the machine runs less far in them, so a pass of a check
  that no stop came shows only that none came in that time.

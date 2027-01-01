# DOS and Windows probes in 86Box

How to run a probe of a DOS or Windows call on the real system, in
86Box, with `tools/guest_probe.py`. [real-behaviour.md](real-behaviour.md)
says when a change needs one and what counts as evidence. A probe runs
once, on the version the program the work is for needs: MS-DOS 6.22 or
7.1 for a DOS program, Windows 98 SE for a Windows program, unless it
needs another.

To run a whole game in 86Box instead, on a machine set up for games,
see [86box-games.md](86box-games.md).

The script takes a disk image with the system installed, which you
make once (below), and never changes it. For each run it copies the
image into a work folder, writes the probe's files into the copy, makes
the system start the probe, boots the copy in 86Box on a standard
machine, waits until the probe's log is on the disk, stops 86Box by its
process ID, and prints the log. A run needs no input. It can run the
same probe on rust-dos's built-in DOS or Windows at the same time, and
then prints where the two logs differ.

86Box has no headless mode: each run opens its window on the desktop.
Nothing is typed or clicked into it, and the script doesn't activate
it.

## Setting up, once

### 86Box and its ROMs

The same as for BIOS probes ([real-behaviour.md](real-behaviour.md),
"Setting up, once"): the program from
https://github.com/86Box/86Box/releases and the ROM set of the same
version from https://github.com/86Box/roms/releases, unpacked so that
its folders are in a folder named `roms` beside the program. Set
`RUST_DOS_86BOX` to the program's path, or give it with `--86box`. The
script has been used with 86Box 6.0 (build 9001) and ROM set 6.0 on
Windows.

The script writes the machine's configuration and its CMOS itself: the
Award BIOS of the standard board would otherwise stop at "CMOS checksum
error" and wait for a key.

### Power throttling on Windows

Windows 11 slows the timers of a program whose window is covered by
others. 86Box then runs at 3 to 15% of real time behind the window you
work in, and a Windows 98 boot and probe run past their time limit. Turn
this off for 86Box once, in an elevated PowerShell (Run as
administrator) at the root of the checkout. `-ExecutionPolicy Bypass`
lets the script run where Windows' default policy blocks scripts:

```
powershell -ExecutionPolicy Bypass -File tools\86box-no-throttle.ps1 -Path C:\path\to\86Box.exe
```

Without `-Path` it takes `RUST_DOS_86BOX`. The script runs
`powercfg /powerthrottling disable /path` on the program, which you can
also type yourself. The setting is kept for that path until
`powercfg /powerthrottling reset /path` undoes it, so run the script
again when 86Box moves to another folder. In an elevated shell,
`powercfg /powerthrottling list` shows it. With it, a probe runs at
full speed whatever covers its window, so nothing has to raise or move
that window. BIOS probes ([real-behaviour.md](real-behaviour.md)) run
86Box too, and gain the same.

### The standard machine

Each kind of system has one machine, set in `MACHINES` in the script:

- an AOpen AX6BC board (Intel 440BX, Award BIOS), `ax6bc`;
- a Pentium II at 350 MHz (`pentium2_deschutes`, multiplier 3.5);
- 128 MB of memory for Windows, 64 MB for DOS, which is all that
  MS-DOS's HIMEM.SYS uses;
- an S3 ViRGE (`virge_pci`) and a Sound Blaster 16 PnP (`sb16_pnp`);
- a PS/2 keyboard and mouse;
- the disk image as the primary IDE master, with 16 heads and 63
  sectors a track, or a floppy image in drive A:.

`--set SECTION.KEY=VALUE` changes one value of the configuration for a
run, such as `--set Video.gfxcard=voodoo3_3k_pci` for a probe of a 3dfx
card. Name such a change in the probe's README. The CMOS the script
writes is the AX6BC's, so another board (`Machine.machine`) starts
with 86Box's own CMOS and may stop at its BIOS's checksum error.

### The installed system

Make the image once, in 86Box, from your own installation media, and
keep it as the base of every run:

1. Write the standard machine with an empty disk into a folder:

   ```
   python tools/guest_probe.py --kind windows --image w98se.img \
       --setup w98se-setup --cd YOUR-WINDOWS-98-SE.iso
   ```

   `--setup` makes a 2016 MB image (`--size-mb`) if `--image` isn't
   there, and puts `--cd` in an IDE CD-ROM drive and `--floppy` in
   drive A:. It starts nothing. Unlike a probe run, this machine uses
   the image itself.
2. Start 86Box on it under the run lock taken shared (AGENTS.md, "The
   run lock"), as 86Box doesn't take the lock itself:

   ```
   rust-dos-lock shared --name guest-probe-setup -- \
       "$RUST_DOS_86BOX" -P w98se-setup
   ```

   Install the system as on a real PC: partition and format the disk
   with FDISK and FORMAT from the setup's boot disk or CD, then run its
   setup. Change the BIOS's boot order in its setup (Del at start) if
   it has to boot from the CD. Leave out what the probes don't need,
   such as a network.
3. Let Windows finish its first start, close what it shows then, such
   as the welcome window, and shut it down from the Start menu, so the
   disk is left clean. A disk left in use makes ScanDisk run at the
   next start, which slows every run.

For MS-DOS, a hard disk image made in the same way, with `--kind dos`,
or a floppy image that boots MS-DOS (its system files and
`COMMAND.COM`) will do. A floppy has little room: `--delete` removes
files from the run's copy, such as `A:\QBASIC.HLP`.

An agent may make either image itself. While it does, it may send keys
and clicks to the 86Box process it started, found by 86Box's own
process ID (not that of `rust-dos-lock`), and to no other window on the
host's desktop. Windows can refuse to bring a window to the front, and
input then goes to whichever window has the focus: before each key or
click, check that the foreground window belongs to that process, and
if it doesn't, stop sending input and say so in the report.
`tools/window_shot.py PID shot OUT.png` shows the screen without
taking the focus. Use keys where they do the job, as both setups can
be done from the keyboard: a click on the machine's screen captures
the host's mouse until the keys that 86Box's status bar names release
it. Where a setup asks for a user's name, type a placeholder such as
`Probe`, and keep the product key out of commits and posts (AGENTS.md,
"Test resources"). Probe runs need no input, and the script sends
none.

An installed image made for rust-dos can be used too. Its FAT boot
sector gives 128 heads, where 86Box's BIOS gives a 2 GB disk 64 in its
LBA mode, and a boot sector that reads by cylinder, head and sector
needs the BIOS's. The script sets the heads in the copy to the BIOS's,
and says so.

Keep the image where it is safe from the runs: only copies of it
change. Don't commit it or say where the installation media came from
(AGENTS.md, "Test resources").

## Writing a probe

A probe is a program of our own that makes the calls, writes what each
left into a log file on the boot drive, and ends:

- Write the log to a fixed path, such as `C:\PRB\PRB.TXT`, close it,
  and exit. End it with a line of its own, such as `done`, and give
  that line with `--done`: the script stops the machine as soon as the
  log holds it. Without `--done` it waits until the log has stayed the
  same for `--settle` seconds. Windows 98 writes a file to the disk
  some seconds after the program wrote it, and the script reads the
  disk from outside.
- Ask for nothing: no dialog, no key, no click. Make the windows the
  probe needs itself, and read what Windows gives back instead of
  looking at the screen.
- Log values, and the fact that a handle or pointer is null or not,
  rather than handles and addresses, which change from one run to the
  next.
- A Windows program starts from the `run=` line of `WIN.INI`, after
  the desktop. Other windows can be open then, such as the "Add New
  Hardware" wizard on a first start: log the active and foreground
  windows where the probe depends on them.
- A program for Windows 98 needs subsystem version 4.0 in its header;
  `fixtures/probe-kernel32-win98/subsys.py` sets it on what MSVC links.
- A DOS program starts from a line added at the end of `AUTOEXEC.BAT`.
  Give it its redirection there, such as
  `--run 'A:\PRB.COM > A:\PRB.TXT'`, or put a batch file with the
  lines and run that. `--put` replaces `CONFIG.SYS` when the probe
  needs another one.

`fixtures/probe-child-popup/` is an example of a Windows probe.

## Running it

Run it under the run lock taken shared, as every emulator run is
(AGENTS.md, "The run lock"): 86Box doesn't take the lock itself.

```
rust-dos-lock shared --name guest-probe-<name> -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-<name>/prb.exe='C:\PRB\PRB.EXE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-<name>/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-<name>/results-rust-dos.txt \
    --work D:/probe-work/<name>
```

- `--put HOST=GUEST` copies a file into the guest, making the folders
  on the way; give it once for each file. Guest names are 8.3 names.
- The logs are written with CRLF turned into LF (`--raw` keeps them as
  they are).
- `--work` is a new folder for the run's copy of the image, which is as
  large as the image: put it on a drive with room. Without it the copy
  goes into a temporary folder. `--keep` keeps the folder after the
  run, with the copy and the machine's configuration.
- A Windows 98 SE run takes a few minutes: the copy, the start of
  Windows, and the probe. `--timeout` (600 s) bounds the wait for the
  log.
- With `--rust-dos`, a folder with the same files is the guest's drive
  for rust-dos, which runs the `--run` line from its configuration's
  `[autoexec]`: on its built-in Windows 98 SE for `--kind windows`, on
  its built-in DOS for `--kind dos`. `--no-86box` runs rust-dos alone.
- `--cd IMAGE` puts a disc (an ISO, a CUE sheet or an Alcohol 120%
  `.mds`) in an IDE CD-ROM drive of both machines, D: unless
  `--cd-letter` says otherwise. The run links or copies a CUE sheet's
  tracks into the work folder under plain names first (`disc.cue`,
  `track01.bin` and on, and the `.sub`, `.subcode`, `(Track 0).bin` and
  `.pregap.json` files beside them), with the FILE lines rewritten, so no FILE line has to quote a
  name with an apostrophe or spaces. Another image is used where it
  is. In 86Box the batch file `GPCD\CHECK.BAT` on the boot drive lists
  the drive's root into `GPCD\CD.TXT`. Windows starts it from
  `WIN.INI`'s `load=` line, in a DOS window that runs beside the probe,
  so a probe of the drive's state or of the open windows can meet it.
  A probe that shuts Windows down can close that window before the
  list is written, and the run then fails: leave the shutdown out, as
  the script stops 86Box once the log is complete. DOS calls the batch
  file from `AUTOEXEC.BAT` before the probe's line. If the list isn't
  that of a CD (DIR gives "0 bytes free") with a file or folder in it
  (Windows 98 SE lists an image it can't read as an empty root), the
  run counts as failed and leaves `--out` as it was, so a probe of a CD
  call never reports what a machine without the disc answered. A DOS
  system needs its own CD-ROM driver and MSCDEX for the list.

A run that ends with "no log" or "incomplete" exits with 1, and leaves
`--out` and `--rust-dos-out` as they were: only a complete log is
written to them, and an incomplete one is only printed. Give `--shot FILE`
to save a picture of 86Box's window as the script stops it: it shows
where the system stopped, such as a BIOS message, ScanDisk, or a dialog
that the probe or Windows opened. `tools/window_shot.py` takes
such a picture of a running 86Box by its process ID, which the script
prints, and lists or stops its windows. It never sends keys or clicks.
Pictures stay local: they show the system's screen.

`tools/fat_image.py` lists, reads and writes the files of a FAT disk
image from the command line, such as the run's copy kept with
`--keep`.

## Where it goes

Commit the probe in `fixtures/probe-<name>/` in the pull request that
uses it, as [test-resources.md](test-resources.md) says: its source,
the script that builds it, its log from 86Box as
`results-<system>-86box.txt`, such as `results-win98se-86box.txt`, and
a README. The README says what the probe calls and why, the system and
version it ran on, the machine (the standard one, or what `--set`
changed), the command line without your machine's paths, and what the
results show, with the values that change between runs, such as
handles, named as such. The log of a run on real Windows booted in
rust-dos, where [real-behaviour.md](real-behaviour.md) allows one, goes
in the same folder, named as that document says, such as
`results-win98se-booted.txt`, and the README gives what it asks for.

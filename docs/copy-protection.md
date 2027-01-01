# Copy-protected games

Rust-DOS runs a game's copy protection as it is, and the protection
checks the disc image as it would check the disc in a real drive. That
works with images of discs you own: a full rip of your original CD, made
with a tool that keeps what the protection checks. Rust-DOS doesn't
patch or skip a CD's protection, and this page says only which images
keep a disc as it is.

## Do this

1. Find the game's protection in the table below, and the image it
   needs. If it isn't there, make the most complete image: step 2 with
   `--dpm always` added.
2. Dump your disc with disc-archiver 4.14 or later, in its
   `bincue-split` format (see [Dumping a disc](#dumping-a-disc)). On
   Windows, that one dump keeps what every disc protection the table
   names checks: it measures the DPM data by itself when the disc has
   SecuROM 4.8 or later, the only one of them that checks it.
3. Mount `bincue-split/<name>.mds` if the dump wrote one, and
   `bincue-split/<name>.cue` otherwise, with every file of that folder
   beside it (see [Mounting the image](#mounting-the-image)). For
   SafeDisc 2.80 and later, mount the `.cue`. Newer versions put `<name>
   (Track 0).bin`, where the drive read data before sector 0, and the
   record `<name>.pregap.json` beside it; with an older one, copy
   redumper's `archival/<name> (Track 0).bin` there, if there is one. On
   the built-in Windows the games tried pass the check without these
   files too.
4. Start the game. If the check fails, see [When the check
   fails](#when-the-check-fails).

When an image is mounted, the [log file](../REFERENCE.md#log-file) names
the disc's protection, with its version where the disc shows it, and
says what the image lacks for that protection's check and how to make
an image that keeps it. It finds the protection from the files on the
disc, its primary volume descriptor, and the programs in its root and
one folder down. A protection rust-dos hasn't been shown to pass
(LaserLok, StarForce, TAGES, CD-Cops and others) is always named, with
that said. For the others, a disc whose image lacks nothing the table
asks for gets no note, though its check can still fail: a dump that
rebuilt the sectors the drive couldn't read looks complete when it is
mounted. A protection that marks only the program a game installs, as
the ProtectCD of Battle Isle: The Andosia War does, isn't found.

[compatibility.md](compatibility.md) has what particular games need
beyond this, such as which of their discs to mount.

## The image each protection needs

Each row says what an image has to keep for the protection's check to
pass, which tool to dump it with, and which images fail. Each example
game's check passes on the built-in Windows with an image its row says
works.

| Protection | Example game | What the image keeps | Recommended | Also works | Fails |
|---|---|---|---|---|---|
| SafeDisc 1 to 3 | Age of Empires II, Oni, IGI 2: Covert Strike, The Sims 2 | Whole 2352-byte sectors, the unreadable ones included; for SafeDisc 2.80 and later, the first track's pregap too, or `cd_pregap=auto` in its place on the built-in Windows | disc-archiver or redumper: BIN and CUE, with redumper's `(Track 0).bin`, where it wrote one, beside the CUE under the CUE's name (disc-archiver keeps it in `archival/`) | A BIN and CUE without the `(Track 0).bin`, a CHD made from such a BIN and CUE, Alcohol 120% in raw mode, or another dumper's BIN and CUE that wrote zeros for unreadable sectors: SafeDisc 2.80 and later only on the built-in Windows | ISO, or a BIN made from one; a BIN whose dumper rebuilt the unreadable sectors; an image built from the disc's files |
| CopyLok | KISS Psycho Circus | Whole 2352-byte sectors with the band of unreadable sectors | disc-archiver or redumper: BIN and CUE, as Redump's images are | CHD made from such a BIN and CUE | ISO, or a BIN made from one |
| ProtectCD (VOB) | Battle Isle: The Andosia War | Every track, and the subchannel | disc-archiver or redumper: BIN and CUE, with the `.sub` or `.subcode` beside the CUE | | ISO; an image of the first track only |
| SecuROM 1 | Jeff Wayne's The War of the Worlds | The disc's tracks; keep the subchannel to be safe | disc-archiver or redumper: BIN and CUE, with the `.sub` or `.subcode` beside the CUE | A BIN and CUE without the subchannel file: this game's check passes from one | |
| SecuROM 4.8 | Grom | The DPM data | disc-archiver on Windows: its `.mds` with the DPM data, and the `.sub` beside it | Alcohol 120% or BlindWrite with DPM | Any image without DPM |
| Not listed here | | The most a dump keeps: whole sectors, the subchannel and the DPM data | disc-archiver on Windows with `--dpm always`: its `.mds`, with the `.sub` beside it | Alcohol 120% with subchannel and DPM | |
| Code wheels, manual lookups | | The manual or wheel | A PDF or picture (see [Manuals and code wheels](#manuals-and-code-wheels)) | | |

The recommended tools are in [Dumping a disc](#dumping-a-disc). An
image a row doesn't name may still work: its Recommended and Also works
cells name those a game has been checked with, or that keep what the
protection checks.

What each image keeps:

- An ISO keeps only the 2048 bytes of data of each sector. SafeDisc's
  discs have sectors mastered to be unreadable, and they read back from
  an ISO as good ones, so the check fails, as it would on a real PC.
- An image of whole 2352-byte sectors keeps each sector's
  error-detection code, and rust-dos reads a sector whose code doesn't
  match as an error, as the drive did. redumper keeps the sectors it
  couldn't read that way. A BIN made from an ISO has whole sectors, but
  each one's error-detection code is 0 or made from its data, and rust-dos
  doesn't check a code of 0, so it keeps no unreadable sector.
- Some other dumpers write 2352 zeros where the drive failed to read a
  sector. A sector of a data track has its sync pattern on the disc, so
  rust-dos reads such a sector as the drive's read error too, in the
  track proper (from its INDEX 01). The image works if the dumper
  wrote zeros there and didn't make the sector up: one that rebuilds
  each sector's sync, header and error-detection code fails the check.
- A SafeDisc disc's primary volume descriptor (sector 16) holds a record
  that the protection's loader checks. Every tool that reads the disc
  keeps it, even one that writes an ISO. An image built from the disc's
  files, as a burning tool makes one from a folder, doesn't (see [When
  the check fails](#when-the-check-fails)).
- SafeDisc 2.80 and later also read the first track's pregap, the sectors
  before sector 0, which most disc images leave out (IGI 2: Covert Strike,
  #4223). Their discs hold data there, as far as discs have been read. Given
  zeros there, the game crashes at start or asks for its disc. redumper
  writes what it read there as `<name> (Track 0).bin` beside its BIN and
  CUE, and rust-dos reads that file beside a CUE sheet of the same name:
  `disc.cue` reads `disc (Track 0).bin`, so rename it with the sheet.
  redumper writes the file only when the drive read data there: a disc with
  nothing there has none, and nor does a rip from a drive that can't read
  the pregap. disc-archiver keeps it in `archival/`, and older versions
  leave it out of `bincue-split`, and `redumper split` writes it again from
  the `.scram` file of a rip that read it, without the disc. rust-dos reads
  it beside no other image, and a CHD file can't keep it. disc-archiver also
  writes `<name>.pregap.json` beside the sheet, the record of which of these
  sectors had data, were empty or couldn't be read, and rust-dos reads them
  so ([CD images](../CONFIGURATION.md#cd-images)). Where neither file says
  anything of them, rust-dos finds SafeDisc's version in the program that
  reads the pregap, on the built-in Windows, and those sectors read as
  errors for 2.80 and later, with which the games known to read them start.
  For earlier versions, whose discs are taken to be empty there, they read
  as zeros, which Black & White (2.10) needs. An image that keeps the data
  is still the better one, and the one that works everywhere. When an image
  of a SafeDisc disc keeps no pregap, the log says so, and once a program
  reads it, what it got and why.
- A CopyLok disc has a band of sectors a drive can't read, and the game
  runs only when reading them fails. redumper writes each sector it
  couldn't read with an error-detection code that doesn't match, so
  rust-dos reads the band as errors, as the drive did. When a CopyLok
  disc is mounted, the log file says what its image lacks: an ISO lacks
  the band, and an image of whole sectors has it only if its dumper kept
  the sectors it couldn't read.
- ProtectCD reads sectors of the disc's last data track, which comes
  after its audio tracks. The image needs every track, so an ISO or an
  image of the first track only fails. On the built-in Windows, rust-dos
  gives the protection the disc's track list as Windows 98 SE does. The
  disc's Q subchannel in that track gives other sectors' addresses, and
  a real drive reports them as they are. The check has passed only from
  an image with the dump's subchannel file beside the CUE sheet, so keep
  it there.
- SecuROM marks the disc in its subchannel. SecuROM 1 seeks and asks the
  drive where its head is. rust-dos answers from the Q subchannel the
  image keeps for the sector, and from where the disc's layout has the
  sector when the image keeps none or its Q there has a bad CRC. The War
  of the Worlds' check passes from a BIN and CUE without a subchannel
  file. Later versions haven't been tried without one and may check the
  marks, so the log says, for any SecuROM disc mounted without
  subchannel data, that some versions check it.
- SecuROM 4.8 also times reads to find where sectors lie on the disc,
  which only data position measurement (DPM) keeps: an Alcohol 120% or
  BlindWrite image made with DPM, or disc-archiver's `.mds` when it
  measured them. SecuROM checks the DPM data from 4.8 on, as Alcohol
  120%'s "SecuROM NEW (4.8x and higher)" preset has it. The War of the
  Worlds' SecuROM 1 runs without the DPM data, and Grom's 4.84 needs it.
  The log names the DPM data for a disc whose marks show 4.8 or later,
  or leave the version open.

## DOS games

On the built-in DOS, games read their CDs through MSCDEX. A sector the
image keeps as unreadable (one of the two kinds above) reads as a CRC
error there, and a file read over it as a data error, as on a real
drive. MSCDEX's reads aren't timed, so a DOS protection that times the
drive doesn't see a real drive's times. Where MSCDEX says the head is,
after a seek or a read, comes from the image's subchannel, or from the
disc's layout where the image keeps none or its Q has a bad CRC, as for
SecuROM 1 above.

Floppy protections need an 86Box `.86f` image, which keeps sectors with
bad CRCs and missing sectors. The built-in DOS has no floppy controller,
only INT 13h, so protections that depend on the controller's timing
don't pass there. A [booted
system](../CONFIGURATION.md#booting-a-disk-image) has one, which reads
only 512-byte sectors. Sectors of other sizes aren't kept, and weak bits
read the same each time, on either ([disk
images](../CONFIGURATION.md#disk-images)).

## Manuals and code wheels

Games that ask for a word from the manual or a symbol on a code wheel
need the manual or wheel. Put a PDF or a picture of it in the game's
profile, and Ctrl+Shift+M shows it over the game:
[manuals and extras](../CONFIGURATION.md#manuals-and-extras) and
[GAME-PACKAGES.md](../GAME-PACKAGES.md).

## Dumping a disc

Rip the discs you own and obtained legally with
[disc-archiver](https://github.com/kibertoad/refurbished-dinosaurs-toolkit/tree/main/packages/disc-archiver)
4.14 or later. It dumps the disc with
[redumper](https://github.com/superg/redumper), the dumper Redump uses,
which reads every sector of every track raw, with the disc's
subchannel. On Windows it also measures the DPM data in the same drive.
For example:

```
disc-archiver rip --drive E: --output "My Game" --name "My Game" --format bincue-split --accept-personal-use
```

Its `bincue-split` folder then holds:

- `My Game.cue` and a `.bin` for each track: every sector of the disc;
- `My Game.sub`: the subchannel read from the disc, when redumper made
  the dump (one that fell back to cdrdao, as disc-archiver does when it
  can't get redumper, has none);
- `My Game.mds`: an Alcohol 120% descriptor of the same `.bin` files,
  with the DPM data, when the measurement ran and was accepted.

Mount `My Game.mds` if it is there, and `My Game.cue` otherwise.
Rust-DOS finds `My Game.sub` beside either, as it has the name of both.
disc-archiver measures the DPM data only on a disc on which redumper
finds SecuROM 4.8 or later, or SecuROM marks of a scheme it can't name
(`--dpm auto`, the default). That covers every protection on this page
that checks DPM, so leave the default: `--dpm always` measures every
disc, which adds several minutes, and is only for keeping the DPM data
of a protection redumper doesn't detect (StarForce, CD-Cops), which
rust-dos doesn't run yet. A disc dumped without it can be measured
later, with the disc, by `disc-archiver dpm`. The measurement runs only
on Windows, covers the first data track, and goes into the `.mds` only
for a disc of one session. disc-archiver's README has the other
options.

A dump from a disc-archiver older than 4.14 has no `.sub` in
`bincue-split`. Run `disc-archiver convert` with `--format
bincue-split` on the dump's `archival/<name>.cue`, which writes the
copy again with it and needs no disc, or copy `archival/<name>.subcode`
beside the `.mds` or `.cue`, keeping its name.

redumper alone makes the same image without the DPM data: a CUE sheet
and BIN files beside its own files (`.scram`, `.subcode`, `.toc`,
`.log` and others). Mount the CUE sheet, with the `.subcode` file
beside it under the name redumper gave it. In a drive missing from
redumper's database of drives, give it `--auto-detect`, as disc-archiver
does: read in the wrong order, every sector of the dump comes out damaged.

| Tool | Mount | Passes |
|---|---|---|
| [disc-archiver](https://github.com/kibertoad/refurbished-dinosaurs-toolkit/tree/main/packages/disc-archiver) 4.14+, `bincue-split` with DPM (Windows) | `<name>.mds`, with the `.bin` files and `<name>.sub` beside it | Every protection [named above](#the-image-each-protection-needs); SafeDisc 2.80 and later only on the built-in Windows, or from the `.cue` as below |
| disc-archiver 4.14+, `bincue-split` without DPM | `<name>.cue`, with the `.bin` files and `<name>.sub` beside it, and for SafeDisc 2.80 and later `<name> (Track 0).bin` and `<name>.pregap.json`, where there are | SafeDisc, CopyLok, ProtectCD, SecuROM 1 |
| [redumper](https://github.com/superg/redumper) | its `.cue`, with its `.bin` files and `.subcode` beside it | SafeDisc, CopyLok, ProtectCD, SecuROM 1 |
| [Alcohol 120%](https://www.alcohol-soft.com/), raw, with subchannel and DPM | `.mds`, with its `.mdf` beside it | SafeDisc, SecuROM 1 and 4.8 |
| [chdman](https://docs.mamedev.org/tools/chdman.html), from a redumper or disc-archiver dump | `.chd` | SafeDisc (2.80 and later only on the built-in Windows), CopyLok. Rust-DOS reads no subchannel from a CHD, and one made from a CUE sheet has none to read: chdman doesn't read the `.sub` or `.subcode` beside the sheet, nor the `(Track 0).bin`. |

Each tool's own documentation says how to make an exact copy with it:
raw sectors of 2352 bytes, the subchannel, and DPM where the tool has
it. Keep every file the tool makes together, under the names it gave
them.

Rust-DOS reads Alcohol 120% descriptors of version 1, of CDs, with each
track in one data file beside the descriptor.

Images you already have from BlindWrite 5 or 6 (`.b5t` or `.b6t`, with
their data files and `.bwa` DPM file), CloneCD (`.ccd`, `.img` and
`.sub`, one session) or DiscImageCreator (CUE, BIN and `.sub`) work too:
a BlindWrite image with subchannel and DPM keeps what Alcohol 120%'s
does, and a CloneCD or DiscImageCreator image what redumper's does.
[CD images](../CONFIGURATION.md#cd-images) lists every format and what
each keeps.

## Mounting the image

Mount the descriptor or CUE sheet, not the data file:

```ini
[drives]
D=~/game-files/my-game/disc.mds cdrom
```

At the DOS prompt, `MOUNT D ~/game-files/my-game/disc.mds` does the
same. For a game on the built-in Windows, that drive line goes in the
game's profile ([Windows games](../CONFIGURATION.md#windows-games)). A
booted Windows image gets the CD in its IDE CD-ROM drive
([booting a disk image](../CONFIGURATION.md#booting-a-disk-image)).

Keep the CD on the drive letter it had when the game was installed: the
game looks for its disc there ([the CD's drive letter and
label](../CONFIGURATION.md#the-cds-drive-letter-and-label)).

## When the check fails

1. **An ISO, or an image made from one:** dump the disc again in one of
   the formats the table says work for its protection. A BIN made from an
   ISO, or one whose dumper rebuilt the sectors it couldn't read, fails
   in the same way.
2. **An image built from the disc's files:** a burning tool can make an
   ISO from a folder of files, and such an image isn't the disc. A
   SafeDisc disc's primary volume descriptor (sector 16) holds a record
   from its byte 1139 on, up to 256 bytes of binary data, and SafeDisc's
   loader refuses a disc without it. Every tool that reads the disc
   keeps the record, even one that writes an ISO, while an image built
   from files has zeros there, spaces, or the tool's name at byte 883
   (ImgBurn writes "ImgBurn v2.5.8.0"). When the log says that a
   SafeDisc image "was built from the disc's files", rip the original
   disc.
3. **The wrong disc:** a game on several CDs may check only one of them.
   Its readme or [compatibility.md](compatibility.md) says which.
4. **A file missing beside the image:** a `.sub` or `.subcode` file has to
   have the name of the CUE sheet, the `.mds` or a data file, and an image's
   data files (plus BlindWrite's `.bwa` file and any companion `<stem>
   (Track 0).bin` pregap file and `<stem>.pregap.json` record beside a CUE
   sheet) stay beside its descriptor. The log file says which subchannel,
   Track 0 pregap or record file is read, the sectors it has, and why any
   other one found isn't read.
5. **The first track's pregap:** most images don't keep the two seconds
   before sector 0, where SafeDisc 2.80 and later look for data. On
   the built-in Windows, rust-dos chooses by the program what those
   sectors read as, and the log says what and why. On a Windows image it
   can't see the program, and they read as zeros: put redumper's `(Track
   0).bin` beside the CUE sheet under the sheet's name (see [the image
   each protection needs](#the-image-each-protection-needs)), or, without
   that file, try `-pregap unreadable` on the drive's line ([CD
   images](../CONFIGURATION.md#cd-images)). A profile or a configuration
   that sets `cd_pregap=zeros` or `-pregap zeros` turns the choice off.
6. **The other Windows:** a game that fails on the built-in Windows may
   pass on a Windows 98 image, and the other way round.
7. **On the built-in Windows, a message naming a function or DLL:** the
   check may have passed, and the game stops at something the built-in
   Windows doesn't have yet. The last `[W32]` lines of the [log
   file](../REFERENCE.md#log-file) name it.

If it still fails,
[open an issue](https://github.com/dividebysandwich/rust-dos/issues)
that names the game, its release and region, the protection and its
version if you know them, the tool and format you dumped with, which
Windows it ran on, and the last lines of the log. Don't attach the disc
image or anything taken from the disc.

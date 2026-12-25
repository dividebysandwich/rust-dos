# File commands with names in double quotes

`COPY "My File.txt" C.TXT` gave "Too many parameters" at rust-dos's prompt
(#5331). This probe shows what Windows 98 SE does with names in quotes in
COPY, REN, TYPE, DEL, MD, RD and after `>` and `<`, and with what stands
between names.

`run.exe` takes the lines of `lines.txt`. For each it makes a new folder,
fills it with `files.bat`, and runs the line with `COMMAND.COM /C`. It logs
what the line printed, error messages too, what it wrote to the screen
(`CON:`), the printer (`LPT1:`) and the serial port (`COM1:`) as devices,
and then the names in the folder, each with its 8.3 name if it has one of
its own and with its text.
`COPYCMD` is `/Y`, and a question is answered with Y from a file. A line
that starts with `@` sets up the one after it: other answers, a batch file,
attributes, or more files (`run.c` lists them).

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

- **Quotes:** a name can be quoted whole or in part (`My" "File.txt`,
  `"My Folder"\C.TXT`), and the parts make one name. Blanks, `,`, `;`,
  `=`, `+` and `/` in quotes are part of it. `""` counts as no name.
- **Between names:** a blank, `,`, `;` or `=`. A `/` right after a name
  starts a switch.
- **Long names:** a copy has its source's long name, also when the line
  names it by its 8.3 one, and a new name keeps its letters' case.
  Wildcards match long names and 8.3 ones, also on a line without quotes,
  and `DEL "SAVE*"` deletes `SAVE1.DAT` too.
- **COPY** shows the names of a folder's files, and of those that wildcards
  find, with the folder as it was typed. Files joined as text get an end of
  file mark (1Ah), and so does a copy with `/A`. A file read as text ends at
  its first 1Ah. That goes for files that are joined, for a file that
  wildcards find and that goes to one name (`COPY *.SAV A.BAK`), and for a
  copy to the screen, the printer or the serial port, unless `/B` stands
  before or after its name or after the device. A device gets no mark, but
  for the files that wildcards find.
- **`/A` and `/B`** after a source count for it, and before the first one
  for all. The last one says whether files that are joined get the mark, but
  with `/B` before the first they get none. After the destination, `/B`
  counts over `/A`.
- **Of several sources,** one that isn't there is passed over without a
  word. If none is there and no destination is named, COPY says "Access
  denied". The joined file has the name of the first source found, in a
  folder or behind wildcards. A destination that is also a later source has
  lost its text, and COPY says so. A letter that isn't a switch (`/Q`) is
  ignored.
- **Hidden files** aren't found by COPY, DEL and REN, but TYPE shows one.
  DEL doesn't find a system file, and the others do. DEL says "Access
  denied" for a read-only file, and nothing for one that wildcards find. REN
  renames it.
- **Questions:** DEL asks before it deletes all files of a folder, from a
  batch file too, and with `/P` for each file. COPY asks with `/-Y`, and not
  without it, in `COMMAND /C` or a batch file.
- **REN** gives a folder a new name too, ignores what follows the new
  name, and stops at the first name that is taken. A `/` in quotes in the
  new name moves the file, to a path from the folder it was in.
- **A `/` in quotes** separates folders where a file or folder is made
  (`COPY A.TXT "My Folder/B.TXT"`, `MD`, `REN`'s new name, after `>`) and
  for `RD` and `CD`. `TYPE`, `DEL` and mostly `COPY` and `REN` don't find a
  file by it.
- **TYPE, DEL, MD and RD** take one name and say "Too many parameters"
  for more. RD then removes nothing.
- **After `>` and `<`** a name ends where one of a command does, and the
  rest stays in the line: `ECHO x>N.TXT,y` writes `x,y`. In quotes it can
  hold all of these. Blanks, `,`, `;` and `=` before the name are passed
  over, and a `/` there makes no redirection. The file after `>` is made
  before the command runs: `TYPE A.TXT >A.TXT` leaves it empty, and
  `IF NOT EXIST L.TXT ECHO y >L.TXT` writes nothing, and with a false
  condition the file is made too. If it can't be made (no
  such folder, a folder's name, a read-only file), or the file after `<`
  isn't there, the command doesn't run. FOR makes it anew for each command.

Not run: a line typed at the prompt, a drive that isn't there, a full disk,
and REN with wildcards behind a folder with a dot in its name. The log has no
file times.

## What rust-dos does otherwise

`tests/dos/quoted_names_tests.rs` runs the same lines in rust-dos, on a
folder and on a disk image, and compares what they print and the files
with this log. It lists the lines that differ, each for one of these
reasons:

- **A backslash at the end of a folder's name** (`COPY A.TXT C:\GAME\`,
  `RD "Old Game\"`): rust-dos takes the folder. Windows 98 SE says
  "Invalid directory" or "Path not found". rust-dos has always taken such
  a name in COPY, and players' `[autoexec]` sections can hold such lines.
- **A line without quotes** keeps to 8.3 names, as on MS-DOS: wildcards
  match those alone, and copies and new files get them, in upper case. REN
  with wildcards leaves folders out. For a new name that is too long, that
  gives a batch file the name it had on MS-DOS (`LONGERNA.TEX`, where
  Windows 98 SE makes `LONGER~1.TEX`). The rest is rust-dos's choice, so that
  a line without quotes does one thing throughout. In a host folder a new
  name that isn't an 8.3 one stays as it was typed.
- **A `/` in quotes** finds files too: `DEL "C:/GAME/A.TXT"` deletes one.
  Paths written on Linux and macOS have such names.
- **A `/` in a name without quotes** separates folders as well
  (`DEL C:/GAME/A.TXT`, `ECHO x>GAME/A.TXT`), also right after a name.
  Windows 98 SE starts a switch there, or ends the name after `>`. rust-dos
  has always taken such lines, and players' configurations hold them. So
  `DEL GAME/P` names a file P, where the switch would delete all of GAME's
  files. A switch stands on its own: a `/` and one letter. COPY takes its
  own right after a name too (`A.TXT/B`), but a name with a `/` in it takes
  its switches as words of their own (`GAME/B.TXT /A`). COPY and DEL refuse
  a word of a `/` and more letters (`/QQ`, `/GAME/A.TXT`), which MD, RD,
  TYPE and REN's first name take for a path from the root. REN refuses a `/`
  in a new name without quotes, as it does a `\`.
- **The file after `>`** keeps its text until a built-in command has run, so
  `SORT <LIST.TXT >LIST.TXT` sorts the list, which Windows 98 SE loses. The
  file is still made before the command if it isn't there.
- **Questions:** DEL and COPY ask none, and take `/P` and `/-Y` without
  effect. DEL takes `/Q` and `/F` too, and RD `/Q`, which Windows 98 SE
  refuses as invalid switches (`DEL *.TXT /Q`): players' lines have them
  from `cmd.exe`, and they ask for what DEL and RD do here anyway. `/S`,
  which promises subfolders, is refused.
- **The order of files** in a host folder is that of their names. A host
  folder has no hidden and system attributes, and the host decides whether a
  read-only file can be deleted, so the test runs the lines about them on
  the disk image only.
- **Blanks in messages:** a name is padded with blanks there, which the
  test leaves out, and three messages have a blank more or less.
- **COPY's odd corners:** a source that is a device, a `+` before the
  first name, two commas in a row, `A.TXT+,,` (which appends an end of
  file mark), and copying more than one file to a folder that isn't
  there, where rust-dos gives the error for each file, a new name `*.BAK`
  behind a `/`, a letter after a switch (`/AX`), a `+` in the destination's
  name without quotes, how often it says "Content of destination lost
  before copy" when that file is the last, "Access denied" when no source is
  there, and the listing that `COPY *.TXT DIR >L.TXT` copies along, which is
  still empty here.
- **IF with a file after `>`:** rust-dos looks at the condition first, and
  the file is made when the command runs. `IF NOT EXIST L.TXT ECHO y >L.TXT`
  writes the line, and a false condition makes no file and empties none.
  Players' batch files hold such lines, and this way they do what they say.
- **ECHO** leaves out the blanks at the end of its text, so
  `ECHO x >L.TXT` writes "x" where Windows writes "x " ([382]).
- **CD** ignores or misreads what follows the folder's name, and FOR doesn't
  show the commands that it runs.

## Running it

`build.cmd` builds `run.exe` with OpenWatcom. From the repository's root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-quoted-names/run.exe='C:\PRB\RUN.EXE' \
    --put fixtures/probe-quoted-names/lines.txt='C:\PRB\LINES.TXT' \
    --put fixtures/probe-quoted-names/files.bat='C:\PRB\FILES.BAT' \
    --run 'C:\PRB\RUN.EXE' --log 'C:\PRB\OUT.TXT' --done done \
    --out fixtures/probe-quoted-names/results-win98se-86box.txt
```

`run.exe` lists long names with INT 21h AX=714Eh, which rust-dos's DOS
prompt doesn't have, so it runs on Windows only.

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
`COPYCMD` is `/Y`, and a question is answered with Y from a file.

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
  Wildcards match long names and 8.3 ones.
- **COPY** shows the names of a folder's files, and of those that wildcards
  find, with the folder as it was typed. Files joined as text get an end of
  file mark (1Ah), and so does a copy with `/A`; the last `/A` or `/B`
  counts. The screen, the printer and the serial port get no mark, but for
  the screen after `COPY *.TXT CON`. Of several sources, one that isn't
  there is passed over without a word, all of them too. A letter that isn't
  a switch of its own (`/Q`) is ignored.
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
  hold all of these.

## What rust-dos does otherwise

`tests/dos/quoted_names_tests.rs` runs the same lines in rust-dos, on a
folder and on a disk image, and compares what they print and the files
with this log. It lists the lines that differ, each for one of these
reasons:

- **A backslash at the end of a folder's name** (`COPY A.TXT C:\GAME\`,
  `RD "Old Game\"`): rust-dos takes the folder. Windows 98 SE says
  "Invalid directory" or "Path not found". Lines like that work in
  players' configurations.
- **A line without quotes** gives new files 8.3 names in upper case, as
  the prompt is MS-DOS's until a Windows program runs. In a host folder a
  new name that isn't an 8.3 one stays as it was typed.
- **A `/` in quotes** finds files too: `DEL "C:/GAME/A.TXT"` deletes one.
- **The order of files** in a host folder is that of their names.
- **Blanks in messages:** a name is padded with blanks there, which the
  test leaves out, and four messages have a blank more or less.
- **COPY's odd corners:** a source that is a device, a `+` before the
  first name, two commas in a row, `A.TXT+,,` (which only appends the end
  of file mark), and copying more than one file to a folder that isn't
  there, where rust-dos gives the error for each file, a new name `*.BAK`
  behind a `/`, and `COPY *.TXT CON`, which gets no end of file mark.
- **CD** ignores or misreads what follows the folder's name, and a command
  whose `<` file isn't there runs with nothing to read.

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

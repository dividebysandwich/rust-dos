# WriteProfileInt and WriteProfileString of MFC42

`profile.c` starts its own CWinApp and, in InitInstance, writes numbers
(ordinal 6402) and strings (6403), reads them back with GetProfileInt (3521)
and GetProfileString (3522), and looks at what was stored. It does so first
in the .INI file that a program has without SetRegistryKey (6117), then in
the registry. Each write's result and the last error, which is 4242 before
the call, are in the log. `titled.exe` is the same program with a title
resource (string E000h), which names the application. `/early` calls
SetRegistryKey, WriteProfileInt and GetProfileInt before AfxWinMain too, and
`/named` does so with a name given to CWinApp's constructor. All keys,
sections and values are the probe's own, and it deletes them at the end.

## Results

Both runtimes gave the same log.

- **SetRegistryKey** puts a copy of the key's name at offset 128 of the
  application, and replaces the profile's name at 148 by the
  application's name. That was the program's name with `.INI`. It frees
  the two old texts.
- **Before AfxWinMain** an application that got no name has none at 148
  after SetRegistryKey, and its sections are keys of `Software\<key>`
  itself. AfxWinMain then puts the program's name with `.INI` at 148, so
  later calls don't find them, until the next SetRegistryKey names the
  profile after the application. With a name for the constructor, all go
  to one key.
- **~CWinApp** frees the texts at 124, 128 and 148, and leaves their
  addresses in the fields.
- **The section's key** is `Software\<key>\<profile's name>\<section>`
  under HKEY_CURRENT_USER. It follows the title resource, a name that the
  program puts at 148 itself, and a second SetRegistryKey.
- **WriteProfileInt** stores a REG_DWORD and returns 1, also over a
  string. NULL and an empty text for the entry both name the key's
  default value. An empty section is the application's key. A backslash
  in a section's name goes one key deeper.
- **WriteProfileString** stores a REG_SZ with its NUL and returns 1.
  With NULL for the value it removes the entry, and with NULL for the
  entry the section, with the keys in it. An empty section then stands
  for the application's own key. Both return 0 when there was nothing to
  remove. Removing an entry makes its section if it isn't there, and
  removing a section only the application's key.
- **Sections without a plain name.** NULL and a lone backslash stand for
  the application's own key, and a backslash at a name's start or end
  changes nothing. Removing a section is the exception: with NULL, or a
  backslash before the name, it removes nothing and returns 0. A lone
  backslash removes the application's key. With two backslashes in a row,
  at the start, inside or at the end, every write and removal returns 0,
  and a read gives the default.
- **In the .INI file**, numbers are written in decimal with their sign.
  NULL removes an entry or a section as above, and returns 1 even if there
  is none. GetProfileString returns at most 4095 characters from there,
  and all 5000 from the registry.
- **The last error** stays as it was in all of these but the first write,
  which makes the .INI file and leaves 2.
- **KERNEL32's private profile calls** (String, Section and Struct to
  write, Int, String, Section and SectionNames to read) leave 2 when they
  find no file, also where the write then makes it. Otherwise the writes
  keep the last error. Windows keeps the last files in memory for a while,
  and leaves the last error alone when it doesn't look for the file again:
  with a file that was deleted just before, two runs gave different
  results. So the probe uses each name once. The built-in KERNEL32 always
  looks, and leaves 2.
- **ADVAPI32's own calls** (the lines with `key`) return 1010 for a name
  with two backslashes in a row. RegCreateKeyEx takes a name after a
  backslash, and RegOpenKeyEx and RegDeleteKey don't find it. A lone
  backslash is the key itself. RegDeleteKey with NULL returns 87.

## The runs

`build.cmd` builds both programs in an x86 Visual Studio 2022 developer
prompt. They go to C:\ as `PROFILE.EXE` and `TITLED.EXE`, and
`C:\PROFILE.EXE` in WIN.INI's `run=` line starts the runs, one after
the other. The log is `C:\PROFILE.TXT`, whose last line is `done`.

| Log | MFC42.DLL |
|---|---|
| `results-win98se-booted.txt` | 6.00.8447.0, Windows 98 SE's own |
| `results-421-booted.txt` | 4.21.7160, from Sorry!'s CD, as `C:\MFC42.DLL` |

Both ran on Windows 98 SE booted in rust-dos, as "Real systems booted in
rust-dos" in [real-behaviour.md](../../docs/real-behaviour.md) allows.
What it shows is what calls return and write (the first kind there), and
the registry keys, values and the .INI file that the probe wrote (the
second and the fifth). MFC42, ADVAPI32 and KERNEL32 compute all of it
from the probe's own names and values. None of it is taken from the
processor, the clock, a device or the machine that Windows found.

- rust-dos 265f399a9, with this configuration and a copy of the image for
  each run. The image has an installation that was only used for probes.
  Its boot sector's number of heads was set to 128, as rust-dos gives the
  disk.

      [emulator]
      machine=svga_s3
      cpu=pentium_ii
      memsize=128
      cycles=200000
      builtin_windows=false
      game_fixes=false

      [drives]
      C=COPY.img -inplace -boot

- The log of the emulator says `[BOOT] Booting from drive C: at startup`.
- `tools/fat_image.py` put the files into the copy, and read the log from
  it after the run.

## Built-in comparison

Set `$probe` to the folder with the built programs and `$exe` to the
emulator:

```powershell
python tools/guest_probe.py --kind windows --no-86box --rust-dos $exe --put "$probe/profile.exe=C:\PROFILE.EXE" --put "$probe/titled.exe=C:\TITLED.EXE" --run 'C:\PROFILE.EXE' --log 'C:\PROFILE.TXT' --done done --work $work --rust-dos-out $out
```

The log is the same as `results-win98se-booted.txt`, but for what the
probe can't see there. It watches MFC42's calls of MSVCRT's `free`
through MFC42's import table, which the built-in one doesn't have, so
the line `watching free` is missing and no text shows as freed. A new
text can also have another address than the old one, which the lines with
`changes` show. The lines with `key` differ too, since the built-in
ADVAPI32 skips empty parts of a key's name (issue #5764), and so do two
reads without a file: GetPrivateProfileSection makes one on Windows only,
and GetPrivateProfileSectionNames returns 1 there and 0 here (issue
#5769).

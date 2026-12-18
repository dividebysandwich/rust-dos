# Spaces around profile section and key names on Windows 98 SE

This probe was for the setup of The Magic School Bus Explores Inside the
Earth (Microsoft, 1996). Its `SETUP32.EXE` builds the key it reads from
`SETUP32.INI` with the C library's `sprintf("main%1.0d", 0)`, which
gives `"main "`: precision 0 prints no digits for 0, and width 1 pads
with a space. The file has `main=!..\system\`. The built-in Windows
looked for the key with its trailing space, didn't find it, and the
setup looked for its pictures in the wrong folder and showed a black
window.

`prfkey.c` writes `C:\PRF\T.INI`:

```
[init]
main=!..\system\
cdaudio=1
  spaced key  = two
[ sec2 ]
k=three
```

and logs to `C:\PRF\PRF.TXT`:

- what wsprintfA makes of `%1.0d` and other formats with precision 0
  (USER32's formatting, which the setup doesn't use);
- GetPrivateProfileStringA for section and key names with spaces and
  tabs before and after them, and for a section whose name has spaces
  inside its brackets;
- GetPrivateProfileIntA with spaces around the names;
- WritePrivateProfileStringA with spaces around the names, followed by
  reads and the file's text.

`build.cmd` builds `PRFKEY.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py` ran it on the standard Windows machine of
[guest-probes.md](../../docs/guest-probes.md) (Windows 98 SE, 86Box 6.0)
and on rust-dos's built-in Windows 98 SE at the same time:

```
rust-dos-lock shared --name guest-probe-prfkey -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-profile-key-spaces/prfkey.exe='C:\PRF\PRFKEY.EXE' \
    --run 'C:\PRF\PRFKEY.EXE' --log 'C:\PRF\PRF.TXT' --done done \
    --rust-dos path/to/rust-dos.exe
```

`results-win98se-86box.txt` is Windows 98 SE's log,
`results-rust-dos-main.txt` main's (00eb0d56d) and
`results-rust-dos-branch.txt` the change's (ce8e128eb). The branch's
log differs from Windows 98 SE's only where the README says: the first
writes, which Windows 98 SE kept in its cache (and so didn't find
`added`, whose key it kept with its leading space there), the caller's
strings it trimmed, and the section-name count.

## Results

- **Spaces and tabs around the names a program asks for don't count.**
  `"main "`, `" main"`, `"  main  "`, `"main\t"`, `"init "` and
  `" init"` all found `main` in `[init]`, for GetPrivateProfileStringA
  and GetPrivateProfileIntA. Main found none of them.
- **The spaces around a key in the file don't count either:**
  `  spaced key  = two` is found as `spaced key` and as
  `" spaced key "`. Spaces inside a name do: `"spaced  key"` isn't
  found.
- **The spaces inside a file's brackets count.** `[ sec2 ]` is found
  neither as `sec2` nor as `" sec2 "`. Main found it as `sec2`.
- **A key of spaces alone finds nothing**, as the empty key doesn't.
- **wsprintfA ignores the precision of an integer:** `%.0d` of 0 gives
  `0`, as `%1.0d` does. Main does the same.
- **Windows 98 SE trims the spaces after a name in the caller's string.**
  The probe formats each write's line after the call, and the names it
  passed as `" sec2 "` and `" k "` print as `" sec2"` and `" k"`.
  The built-in Windows reads the names and leaves the program's strings
  as they are.

The first writes (to `T.INI`) weren't on the disk when the probe read
the file, as Windows 98 keeps them until it writes its cache. The
second part works on `T2.INI`:

```
[ sec2 ]
k=three
[ ]
z=1
[a]
b=2
```

made again before each write, which it follows with the all-NULL
WritePrivateProfileStringA that writes the cache, then reads the file:

- **GetPrivateProfileSectionNamesA lists the names as the file has
  them,** `" sec2 "` and `" "` included. Its return counts the list's
  last zero (12 for `" sec2 \0 \0a\0\0"`), where the built-in Windows
  gives the NT count, 11 (#3676).
- **GetPrivateProfileSectionA and the key list look the section up as
  GetPrivateProfileStringA does:** `"a "` finds `[a]`; `"sec2"` and
  `" sec2 "` find nothing, and neither `" "` nor `""` finds `[ ]`.
- **The spaces and tabs before a section name a write is given don't
  count either:** `" a"` and `"\ta"` change `b=2` in `[a]`.
- **A write looks the section and the key up in the same way:** `"a "`
  and `" b "` change `b=2` to `b=seven`, and deleting the section `"a "`
  or the key `" b "` removes it. `"sec2"` and `" sec2 "` don't find
  `[ sec2 ]`: a value goes into a new section, and a delete does
  nothing.
- **A section or key that a write adds goes in without the spaces after
  its name and with those before it,** `[ sec2]` and ` k=six`, after an
  empty line when the section is new.

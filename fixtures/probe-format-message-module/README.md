# FormatMessageA and a module's own message table on Windows 98 SE

This probe is for #3649: Jane's F/A-18's WRAPPER.DLL takes its buttons'
labels from its own message table, with
`FormatMessageA(FORMAT_MESSAGE_FROM_HMODULE, <module>, id, 0x409, ...)`,
and the built-in KERNEL32 read only the system's messages.

`msgtable.py` writes three message tables (RT_MESSAGETABLE 1) for the
program: English (409h) with ids 1 to 3 and 100, French (40Ch) with 1
to 3 and 200, German (407h) with 1 and 300. Id 2 is a Unicode entry,
id 3 has no line end. `fmtmod.rc` puts them in the program in their
languages.

`fmtmod.c` calls FormatMessageA with FORMAT_MESSAGE_FROM_HMODULE and an
array of two inserts ("pilot" and 42), for each table's language, for
languages no table has (UK English, Canadian French, Japanese) and the
primary languages alone, for 0, 400h and 800h, for ids that one table,
or none, has, with NULL, KERNEL32 and USER32 as the module, with
FORMAT_MESSAGE_FROM_SYSTEM, IGNORE_INSERTS, the width mask and
FROM_STRING added, into an 8-byte buffer and with ALLOCATE_BUFFER. Each
line gives the result, the last error (1234 is the value the probe set
before the call) and the text, with \r, \n and bytes above 7Eh escaped.
The log is `C:\PRB\FMTMOD.TXT`.

`build.cmd` builds `FMTMOD.EXE` with Visual Studio 2019's compiler
(14.29) and resource compiler in an x86 developer command prompt,
without the C runtime, and sets its subsystem version to 4.0 with
`../probe-kernel32-win98/subsys.py`. The build that ran had the
XXH3-128 de41cedc049ed2402ef65e4ae5ef8160.

## The run

`results-win98se-86box.txt`: Windows 98 SE (KERNEL32 4.10.2222), US
English, in 86Box on the standard machine:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fmtmod.exe='C:\PRB\FMTMOD.EXE' --run 'C:\PRB\FMTMOD.EXE' \
    --log 'C:\PRB\FMTMOD.TXT' --done done \
    --out fixtures/probe-format-message-module/results-win98se-86box.txt
```

## Results

- The message comes from the module's table in the language asked for,
  inserts formatted, a Unicode entry turned into ANSI (é as E9h), the
  text up to its zero (id 3 has no line end and gets none).
- The table's language is found as FindResourceExA finds a resource's:
  0, 400h and 800h find the English table (409h); a language no table
  has, the primary language alone (9h, 7h) included, finds none. The
  machine's user and system languages are both 409h, which is also US
  English, so the run doesn't tell which of them 0, 400h and 800h
  follow. A table that lacks the id gives no message, even when
  another language's table has it, with 0 too.
- Every call that finds no message returns 0 with
  ERROR_MR_MID_NOT_FOUND (317), the missing language and the missing
  table included.
- NULL as the module is the program. KERNEL32's handle gives the
  system's messages for the ids asked here
  ([probe-system-messages](../probe-system-messages/README.md) has those
  it lacks); USER32, with no table, fails.
- With FORMAT_MESSAGE_FROM_SYSTEM too, the module's message comes
  first, the system's when the module has none. FROM_STRING wins over
  FROM_HMODULE.
- The buffer too small: 0, ERROR_INSUFFICIENT_BUFFER (122).

The built-in Windows on main (b2bd8c6ae) read no module's table. With
FROM_HMODULE alone and the program's handle it failed with 317, and
with NULL it gave the system's message 1 or 2. With FROM_SYSTEM added
it gave the system's message, so id 1 came out as "Incorrect
function." where the program's table has it. With #3649's fix its log
was the 86Box log line for line. Since #4397 the system's messages are in
rust-dos's own words, so the lines that show one differ in their text.

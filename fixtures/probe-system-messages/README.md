# The system's messages on Windows 98 SE and 95

This probe is for #4397. Metal Gear Solid's setup asks `FormatMessageA`
for message 31 when `ShellExecuteExA` can't open its readme, and uses
the buffer that the call should have allocated without checking what it
returned. The built-in table had 49 messages, without that one, so the
setup read through a pointer that was never set and crashed.

`sysmsg.c` calls `FormatMessageA` with FORMAT_MESSAGE_FROM_SYSTEM and
FORMAT_MESSAGE_IGNORE_INSERTS, language 0, for every id of 26 ranges of 64K
ids: the Win32 errors (0 to FFFFh), and the HRESULTs whose high word is
8000h to 800Fh, 8010h, 0003h, 0004h, 0007h, 0008h, 4000h, A007h, C000h or
C007h. `C:\PRB\SYSMSG.TXT` has a line for each message there is: its id,
its length and the FNV-1a hash of its bytes. A second line follows for
one that has inserts (bit 0 for %1 and so on) or line ends before its
last. Each range ends with its count. After those come single calls: an
id without a message, into a buffer and with
FORMAT_MESSAGE_ALLOCATE_BUFFER; two messages in all 65536 languages;
KERNEL32's handle with FORMAT_MESSAGE_FROM_HMODULE, for every id of the
ranges too; messages with inserts, without and with arguments; a buffer
that a message just fits in; and FORMAT_MESSAGE_MAX_WIDTH_MASK and other
widths. Run as `SYSTEXT.EXE` it writes the texts to
`C:\PRB\TEXT.TXT` instead.

The probe doesn't ask for any other id.

Build it with `build.cmd` in an x86 Visual Studio developer prompt; it
has no C runtime. It ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md):

```
rust-dos-lock shared --name guest-probe-sysmsg -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put sysmsg.exe='C:\PRB\SYSMSG.EXE' \
    --run 'C:\PRB\SYSMSG.EXE' --log 'C:\PRB\SYSMSG.TXT' --done done \
    --out fixtures/probe-system-messages/results-win98se-86box.txt
```

The Windows in the image is US English. `results-win95-86box.txt` is from
a US English Windows 95 OSR2.5, with a Voodoo 3 (`--set
Video.gfxcard=voodoo3_3k_pci`), and is the same byte for byte.

## What Windows does

- 658 ids of 0 to FFFFh have a message, the highest 6118. The HRESULT of
  each (8007xxxxh) has the same text, and 260 more ids have one: in
  8000h to 8004h, 8008h, 0003h and 0004h. The other ranges that the
  probe asked for have none.
- Each text ends with a line end (CRLF), and the longer ones have more
  inside, where the message's lines break. None has a byte over 7Eh, and
  23 take inserts (%1 to %3).
- An id without a message returns 0 with the last error 317
  (ERROR_MR_MID_NOT_FOUND). The buffer stays as it was, and so does the
  pointer of FORMAT_MESSAGE_ALLOCATE_BUFFER.
- The messages are there in 409h, in the neutral primary language with
  any sublanguage (0, 400h, 800h, C00h and so on) and in FFFFh. Any other
  language finds none, with 317. The last error stays as it was when a
  message is found. The machine's Windows is US English, with 409h as
  its user's and its system's language (as `probe-format-message-module`
  logs), so the run doesn't show which languages a Windows in another
  language has its messages in.
- KERNEL32's handle gives the same messages, in the same languages, but
  for the HRESULTs of Win32 errors. It has only 80070005h, 80070006h,
  8007000Eh and 80070057h of those, with texts that aren't the errors'
  own. For the other 654 it finds nothing, with 317.
- With FORMAT_MESSAGE_FROM_SYSTEM and FORMAT_MESSAGE_FROM_HMODULE both
  set, the HRESULT of a Win32 error that the module lacks isn't found in
  the system either: the program's handle and KERNEL32's find no
  80070002h, and USER32's no 80070005h.
- Without arguments, the inserts are copied as they are.
- A message needs a buffer of its length and 1 for its zero. A smaller
  one gets nothing, with 0 and the error 122.
- FORMAT_MESSAGE_MAX_WIDTH_MASK makes a space of each line end, the last
  one too. A width of 20 breaks message 31 once, after its 20th character,
  and keeps the line end at its end. Widths of 30 and 60 make a space of
  that one. The built-in Windows doesn't break at widths (#4425).

`src/win32/kernel32/system_messages.rs` has a message for the same ids,
with the same inserts. Its texts are written for rust-dos in our own
words, so their lengths and hashes differ from the log's, and many are
longer. They have no line ends but the last.
`the_system_messages_have_windows_98_se_ids` in
`src/win32/kernel32/message.rs` compares the ids with the log, range by
range, and `the_system_messages_take_windows_98_se_inserts` and
`the_system_messages_have_one_language` the inserts and the languages.
`the_system_messages_fit_where_windows_98_se_ones_do` checks that a text
fits in each buffer of 64, 80, 100, 128, 200 or 256 bytes that Windows'
message fits in, and that one with inserts is no longer than Windows'.

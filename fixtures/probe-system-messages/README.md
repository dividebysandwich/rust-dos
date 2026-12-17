# The system's messages on Windows 98 SE and 95

This probe is for #4397. Metal Gear Solid's setup asks `FormatMessageA`
for message 31 when `ShellExecuteExA` can't open its readme, and uses
the buffer that the call should have allocated without checking what it
returned. The built-in table had 49 messages, without that one, so the
setup read through a pointer that was never set and crashed.

`sysmsg.c` calls `FormatMessageA` with FORMAT_MESSAGE_FROM_SYSTEM and
FORMAT_MESSAGE_IGNORE_INSERTS, language 0, for every id of 23 ranges of 64K
ids: the Win32 errors (0 to FFFFh), and the HRESULTs whose high word is
8000h to 800Fh, 8010h, 0003h, 0004h, 0008h, 4000h or C000h.
`C:\PRB\SYSMSG.TXT` has a line for each message there is: its id, its length
and the FNV-1a hash of its bytes, then each range's count. After those come
single calls: an id without a message, into a buffer and with
FORMAT_MESSAGE_ALLOCATE_BUFFER, and message 31 in eight languages. Run as
`SYSTEXT.EXE` it writes the texts to `C:\PRB\TEXT.TXT` instead.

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

Windows 95 OSR2.5, with a Voodoo 3 (`--set
Video.gfxcard=voodoo3_3k_pci`), gave the same log, byte for byte.

## What Windows does

- 658 ids of 0 to FFFFh have a message, the highest 6118. The HRESULT of
  each (8007xxxxh) has the same text, and 260 more ids have one: in
  8000h to 8004h, 8008h, 0003h and 0004h. The other ranges that the
  probe asked for have none.
- Each text ends with a line end (CRLF), and the longer ones have more
  inside, where the message's lines break. None has a byte over 7Eh.
- An id without a message returns 0 with the last error 317
  (ERROR_MR_MID_NOT_FOUND). The buffer stays as it was, and so does the
  pointer of FORMAT_MESSAGE_ALLOCATE_BUFFER.
- The messages are there in languages 0, 400h, 800h and 409h. 809h, 9,
  407h and 7Fh find none, with 317. The last error stays as it was when
  a message is found. The machine's Windows is US English, with 409h as
  its user's and its system's language (as `probe-format-message-module`
  logs), so the run doesn't show which languages a Windows in another
  language has its messages in.
- 23 messages take inserts (%1 to %3), which only the texts show.

`src/win32/kernel32/system_messages.rs` has a message for the same ids,
with the same inserts. Its texts are written for rust-dos in our own
words, so their lengths and hashes differ from the log's.
`the_system_messages_have_windows_98_se_ids` in
`src/win32/kernel32/message.rs` compares the ids with the log, range by
range, and `the_system_messages_take_windows_98_se_inserts` and
`the_system_messages_have_one_language` the inserts and the languages.
`the_system_messages_fit_where_windows_98_se_ones_do` checks that a text
fits in each buffer of 64, 80, 100, 128, 200 or 256 bytes that Windows'
message fits in.

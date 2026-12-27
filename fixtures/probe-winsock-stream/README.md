# Unconnected Winsock streams on Windows 98 SE

Space Empires IV Gold 1.60 creates two TCP sockets before showing its
menu. It stores the handles in words, so a valid handle above 65535
still prevents startup. This check covers the local setup used before
the player picks a game mode. It sends nothing and connects nowhere.

Build from an empty output folder in a Visual Studio 2019 x86 developer
prompt. Run this folder's `build.cmd` there once per library, keeping
the two executables separate. The default links WSOCK32. Set
`SE4_WS2=1` for WS2_32. Both use Winsock 1.1.

From the repo root, for each executable, run this with a fresh work
directory and output file. Use the standard Windows 98 SE machine in
[guest-probes.md](../../docs/guest-probes.md), with no network card.

```sh
rust-dos-lock shared --name stream-98 -- python tools/guest_probe.py \
    --kind windows --image IMAGE --86box BOX \
    --put 'OUTPUT/prb.exe=C:\PRB.EXE' --run 'C:\PRB.EXE' \
    --log 'C:\PRB.TXT' --done 'done 1' --work WORK --out FILE
```

For built-in Windows, replace `--image IMAGE --86box BOX` with
`--no-86box --rust-dos EXE --windows-version 98se` and use
`--rust-dos-out FILE` in place of `--out FILE`.

Both runs on Windows 98 SE under 86Box 6.0 produced the same
`results-98se.txt`. Explicit TCP and protocol zero gave distinct
handles in 1..65534. The probe checks that range for these opens only.
SO_TYPE gave 1 in four bytes. The game's option level 0xff7f with name
0x80 gave 10022 (WSAEINVAL). WSAAsyncSelect with mask 0x3f succeeded.
PeekMessage found no notification after the short wait. Switching to
blocking mode failed with 10022 until cancellation. After closing one
socket and calling WSACleanup once, the second socket remained usable.

On the idle stream, a two-byte SO_TYPE request with an allocated int
returned 10014 and left the value and length alone. The following
queries returned SO_ERROR 0 and SO_KEEPALIVE 0. Enabling keepalive
succeeded and the next query returned 8. Setting the same option to
zero with a four-byte int succeeded and the next query returned 0.
FIONREAD replaced 42 with zero. Setting FIONBIO to 1 succeeded.

The shared limit of 1024 sockets across processes is emulator resource
policy. The probe makes no claim about exhaustion on Windows 98.

For final cleanup, see Microsoft Learn,
[WSACleanup, Remarks](https://learn.microsoft.com/en-us/windows/win32/api/winsock2/nf-winsock2-wsacleanup).
Only the last matching cleanup releases the process's remaining
sockets. This probe closes its two sockets explicitly. It does not
exercise binding, listening, connected data or multiplayer.

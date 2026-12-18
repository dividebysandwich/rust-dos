# WSAEventSelect in Windows 98 SE's WS2_32

This probe is for #4584. Black & White's multiplayer library
(`LHMultiplayerR.dll`) makes a UDP socket at startup, binds it, makes
it nonblocking, makes an auto-reset event with `CreateEventA` and calls
`WSAEventSelect` with it. The probe asks Windows 98 SE's WS2_32 what
`WSAEventSelect` and `WSAEnumNetworkEvents` do for UDP sockets, so
that the built-in Windows does the same.

`wsevsel.c` uses WS2_32 (`WSAStartup(0x0202)`) and sends only over
loopback, so it needs no other machine. It logs return values and
`WSAGetLastError` codes (set to 0 before each call), and whether the
event is set, by a wait of 0 ms or of the time the line gives (a wait
that finds an auto-reset event set resets it). Before each
`WSAEnumNetworkEvents` it fills the structure with CCh, and logs
`lNetworkEvents` and each error code that was written. Each section
runs in a thread of its own, given up after a time limit. It writes
`C:\PRB\PRB.TXT`, ending with `done`.

`build.cmd` builds `WSEVSEL.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime, and
sets its subsystem version to 4.0.

## The machine

The machine of `fixtures/probe-winsock-udp/`: Windows 98 SE (GetVersion
C0000A04) in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), with a Realtek RTL8029AS
on 86Box's SLiRP network and TCP/IP installed. The run, under the run
lock taken shared:

```
rust-dos-lock shared --name guest-probe-wsevsel -- \
    python tools/guest_probe.py --kind windows --image w98se-net.img \
    --set Network.net_01_card=ne2kpci --set Network.net_01_net_type=slirp \
    --set Network.net_01_link=0 --set 'Realtek RTL8029AS #1.mac=3c:c6:61' \
    --put fixtures/probe-winsock-eventselect/wsevsel.exe='C:\PRB\WSEVSEL.EXE' \
    --run 'C:\PRB\WSEVSEL.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --timeout 600 --out fixtures/probe-winsock-eventselect/results-win98se-86box.txt
```

The log is `results-win98se-86box.txt`, with CRLF turned into LF.
Sections 1 to 6 ran five times, section 7 four times, section 8 three
times (its part 8f twice) and section 9 once, as they were added; each
section gave the same lines in every run.

## Results

- Before `WSAStartup`, both calls fail with WSANOTINITIALISED (10093).
  A socket that isn't one gives WSAENOTSOCK (10038).
- `WSAEventSelect` with events other than 0 fails with WSAEINVAL
  (10022) for an event handle of 0, a handle that isn't one (0x1234) and
  a mutex, and for the bits 400h and 80000000h. FD_ACCEPT, FD_CONNECT,
  FD_CLOSE and FD_OOB are taken on a UDP socket. Events 0 takes any
  handle: with a handle of 0, 0x1234 or a mutex it returns 0 and leaves
  the last error at 6 (ERROR_INVALID_HANDLE) (1h, 8e).
- After it, the socket is nonblocking: FIONBIO 0 fails with WSAEINVAL
  until events 0 is selected, and then works. A recv with nothing
  queued fails with WSAEWOULDBLOCK (3f).
- `WSAEnumNetworkEvents` with a NULL structure fails with WSAEINVAL;
  with a handle that isn't an event (0x1234, a mutex) it returns 0 and
  leaves the last error at 6. It writes `lNetworkEvents` and, for each
  event it gives, that event's error code as 0; the other codes are
  left as they were. It clears the record and resets the event it is
  given.
- FD_WRITE is given at the first `WSAEventSelect` that asks for it,
  bound or not (2a, 2e, 4e, 7c), and not again at a later one: not at
  a second select, after the enum, after a `sendto` (2b to 2d) or after
  events 0 (8c).
- FD_READ with an auto-reset event and no enum, which is Black &
  White's case (3): a datagram sets the event; a second one, with no
  recv since, doesn't; a recv that leaves a datagram queued sets it
  again, and one that leaves none doesn't; after the queue was emptied,
  the next datagram sets it. A datagram that comes after an enum sets
  it, with no recv since (3i).
- Datagrams already queued at a `WSAEventSelect` (4, 7): the select
  gives FD_READ for those that no FD_READ was given for: at the
  socket's first select (4a), at the first select with FD_READ after
  ones without (7c), and at a select after events 0, for a datagram
  that came while none were selected (7d). It doesn't for a datagram
  that already had its FD_READ, even after the enum cleared the record
  (4e). A second select before the enum keeps the record (4d).
- Neither `WSAEventSelect` nor events 0 resets the event (7a, 7b).
- A datagram that comes while events 0 is selected sets nothing, and
  isn't recorded (5b). A select with another event leaves the first one
  alone (5c). `closesocket` doesn't set the event (5d).
- `WSAEventSelect` and `WSAAsyncSelect` take each other's place: after
  the event select, a datagram sets the event and posts no message,
  and after the async select it posts one message and sets nothing
  (6).
- Switching (8, 9): FD_WRITE that a `WSAEventSelect` gave is never
  posted by a `WSAAsyncSelect` after it, with or without events 0
  between (8b, 9f), while an event select gives FD_WRITE after an async
  select posted it (9c). A second `WSAAsyncSelect` posts two messages
  again, with a datagram queued and FD_READ and FD_WRITE asked for
  (8f). A `WSAAsyncSelect` of no events on a new socket leaves FD_WRITE
  and FD_READ for the `WSAEventSelect` after it, which gives both for a
  queued datagram (8a). A `WSAEventSelect` after a `WSAAsyncSelect`
  gives FD_READ for a datagram whose message the async select had
  posted (8f, 9i), while a `WSAAsyncSelect` after a `WSAEventSelect`
  posts nothing for a datagram that had its FD_READ (9b).
- The record: what a `WSAAsyncSelect` posts is recorded, and the enum
  gives it (9d). A `WSAAsyncSelect` keeps FD_READ in the record while
  it asks for FD_READ and a datagram is queued (8f), and drops it with
  no events asked for (8d) or with the queue empty (9d). A
  `WSAEventSelect` after an async select starts a new record (8f),
  events 0 clears it (9g), and a second `WSAEventSelect` keeps it (4d).
- An async-selected socket posts FD_READ for a datagram that comes
  after the enum, with no recv since (9h), as the event select gives it
  (3i). A `WSAEventSelect` gives FD_READ for a datagram that came while
  events 0 was selected, though one before it had its FD_READ (9a).
- `WSAAsyncSelect` with window 0 and no events fails with WSAEINVAL
  (9i). `WSAEventSelect` with a handle of 0 and events 0 cancels the
  selection: a datagram sets nothing and FIONBIO 0 works (9g). After
  events 0 the socket stays nonblocking: a recv with nothing queued
  fails with WSAEWOULDBLOCK (9m).
- The bits 40h, 80h, 100h and 200h are each taken (9j). A `connect`
  on a UDP socket with FD_CONNECT selected gives nothing (9k).
- `WSAEnumNetworkEvents` with a NULL structure leaves the record and
  the event as they were; with a handle that isn't an event it still
  writes and clears the record, and leaves the event set (9l).
- Not probed: a structure pointer that isn't NULL and can't be
  written, and whether Windows 98 SE writes more of WSANETWORKEVENTS
  than `lNetworkEvents` and the codes of the events given.

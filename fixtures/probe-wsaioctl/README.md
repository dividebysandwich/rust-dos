# WSAIoctl in Windows 98 SE's WS2_32

This probe is for #3399. Need for Speed Underground 2 imports `WSAIoctl`
and doesn't start without it. The probe asks Windows 98 SE's WS2_32 what
the call does, so that the built-in Windows does the same.

`wsaioctl.c` starts Winsock 2.2 and sends only over loopback. It logs
return values, `WSAGetLastError` (set to 0 before each call) and the
count, which starts as ABABABABh, as does the output buffer. `*n` after a
value in a row of output says that it repeats n times. Each section runs
in a thread of its own, given up after 60 seconds. It writes
`C:\PRB\PRB.TXT`, ending with `done`. Its sections:

| Lines | What they ask |
| --- | --- |
| 0 | The call before `WSAStartup` |
| 1 | Each code of `winsock2.h`, `mstcpip.h` and older headers, and unknown ones, on a UDP socket that isn't bound, a bound one, a TCP socket and no socket, with 1024 bytes of buffers and with none |
| 2 | FIONBIO and FIONREAD: sizes, values, null pointers, queued datagrams, selected events |
| 3 | The order of the checks |
| 4 | The lists of interfaces and addresses, and the route to an address, with buffers of several sizes |
| 5 | An `OVERLAPPED`, with an event and with a completion routine |
| 6 | Bad sockets, and `ioctlsocket`'s SIOCATMARK |
| 7 | A call without an `OVERLAPPED` that waits for a change, whose socket becomes nonblocking and is then closed |
| 8 | `WSAGetOverlappedResult`, and what ends a call that is under way: its thread's end and `WSACleanup`. WSAEventSelect's FD_ADDRESS_LIST_CHANGE before a change |
| 9 | `WSAGetOverlappedResult` that waits |

A call that waits for a change of the addresses without an `OVERLAPPED`,
and that nothing ends, didn't return within the 20 seconds, and the
machine couldn't be used after it. So section 7 closes its socket. Two
more cases stopped the machine, and aren't in the source: `WSACleanup`
while another thread waited in `WSAGetOverlappedResult`, and releasing
the address with `winipcfg` while a call waited.

`build.cmd` builds `wsaioctl.exe` with Open Watcom 2.

## The machine

Windows 98 SE (GetVersion C0000A04) in 86Box 6.0 on the standard machine
of [guest-probes.md](../../docs/guest-probes.md), with TCP/IP installed
and a Realtek RTL8029AS on 86Box's SLiRP network, which gives it the
address 10.0.2.15. The run, under the run lock taken shared:

```
rust-dos-lock shared --name guest-probe-wsaioctl -- \
    python tools/guest_probe.py --kind windows --image w98se-net.img \
    --set Network.net_01_card=ne2kpci --set Network.net_01_net_type=slirp \
    --set Network.net_01_link=0 --set 'Realtek RTL8029AS #1.mac=3c:c6:61' \
    --put fixtures/probe-wsaioctl/wsaioctl.exe='C:\PRB\WSAIOCTL.EXE' \
    --run 'C:\PRB\WSAIOCTL.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --timeout 900 --out fixtures/probe-wsaioctl/results-win98se-86box.txt
```

`results-win98se-86box-nocard.txt` is the same without the network card
(`--set Network.net_01_card=none`), from a source without sections 7
to 9.

## What it shows

- A bad socket comes first, then a null pointer with a size, or a null
  count pointer. Neither touches the count. Every later error sets the
  count to 0, but for SIO_ADDRESS_LIST_QUERY with too little room, which
  sets it to the size needed.
- A code that Windows 98 SE doesn't know gives WSAEINVAL. Those of the
  quality of service give WSAEOPNOTSUPP.
- SIO_GET_INTERFACE_LIST gives the network card, the dial-up adapter
  without an address, and the loopback, as many whole entries as fit.
  Without a card the other two are there.
- SIO_ADDRESS_LIST_QUERY puts the addresses at the end of the buffer.
- SIO_ROUTING_INTERFACE_QUERY gives 127.0.0.1 for the machine's own
  address, 0.0.0.0 for the limited broadcast and the card's address for
  all others. Without a card they give WSAENETUNREACH.
- SIO_ADDRESS_LIST_CHANGE and SIO_ROUTING_INTERFACE_CHANGE stay under way
  with an `OVERLAPPED`, several at once. `closesocket` ends them with the
  status 3E3h, or the error 995 for a completion routine.
- Without an `OVERLAPPED`, SIO_ADDRESS_LIST_CHANGE waits in the call. It
  goes on waiting when another thread makes its socket nonblocking, and
  `closesocket` ends it with WSAENOTSOCK.
- Its thread's end ends an overlapped call as `closesocket` does, and so
  does the last `WSACleanup`, which doesn't run a completion routine.
- `WSAGetOverlappedResult` goes by the OVERLAPPED's status alone. Error
  996 is for 103h, also after a call that failed. Every other status
  counts as done, with no error, that of a cancelled call too.
- When it waits for a call that is under way, it waits for the
  OVERLAPPED's event, and counts the call as done also when the program
  set the event itself. Without an event, or with a handle that isn't one,
  it gives error 6. `closesocket` ends the wait as done. The events here
  are manual-reset ones, and no call was done before the wait.
- A call that is done at once with an OVERLAPPED that has no event and no
  routine succeeds and leaves the last error 6.
- The other codes are done in the call also with an `OVERLAPPED`, whose
  status is then 0 and whose event is set. A call that fails leaves the
  status at 103h and the event alone.

Two things aren't shown: what ends a wait for a change when the addresses
do change, and the limited answers of a machine with several cards.

# UDP datagram sockets in Windows 98 SE's Winsock

This probe was for #3507, LAN play over UDP. It asks Windows 98 SE's
Winsock what it does for UDP datagram sockets, so that the built-in
Windows can do the same: startup data, host, service and protocol
lookups, binding, socket options, `ioctlsocket`, loopback and broadcast
traffic, datagram sizes, connected UDP, `shutdown`, `select`, blocking
and asynchronous receives, and closed sockets. Section 18 follows up on
some of the answers of sections 1 to 17. Section 19 is for a machine
whose network cable is unplugged, which is what leaving a LAN room is
for rust-dos.

`wsudp.c` uses WSOCK32 (Winsock 1.1, `WSAStartup(0x0101)`), and WS2_32
only where a line says so. It needs no other machine: it sends over
loopback, to the machine's own address, to broadcasts, and to .77 on its
subnet, where no host is. It logs return values and `WSAGetLastError`
codes (set to 0 before each call), and logs ports that change from run
to run as "nonzero", except in section 18b, which logs the numbers, and
pointers only as equal or not. The machine's
name is logged as `<own name>`. Each of its sections runs in a thread of
its own, which is given up after a time limit, so a call that hangs
costs only its section. It writes `C:\PRB\PRB.TXT`, ending with `done`.

`build.cmd` builds `WSUDP.EXE` with Visual Studio 2019's compiler (14.29)
in an x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0.

## The machine

Windows 98 SE (GetVersion C0000A04) in 86Box 6.0 on the standard machine
of [guest-probes.md](../../docs/guest-probes.md), with a network card
added: a Realtek RTL8029AS (PCI NE2000, `ne2kpci`) on 86Box's SLiRP
network. Windows got 10.0.2.15, mask 255.255.255.0, by DHCP from SLiRP.

The disk image is the standard Windows 98 SE image with the network
installed once: the card was added, Windows found it at the next start
and installed its driver (`NETRT.INF`) and TCP/IP from the Windows 98 SE
CD's files, and it was restarted and shut down from the Start menu.

The run, under the run lock taken shared:

```
rust-dos-lock shared --name guest-probe-wsudp -- \
    python tools/guest_probe.py --kind windows --image w98se-net.img \
    --set Network.net_01_card=ne2kpci --set Network.net_01_net_type=slirp \
    --set Network.net_01_link=0 --set 'Realtek RTL8029AS #1.mac=3c:c6:61' \
    --put fixtures/probe-winsock-udp/wsudp.exe='C:\PRB\WSUDP.EXE' \
    --run 'C:\PRB\WSUDP.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --timeout 900 --out fixtures/probe-winsock-udp/results-win98se-86box.txt
```

Sections 1 to 17 ran four times, section 18 once, in the last run. The
log is `results-win98se-86box.txt`, from the last run, with CRLF turned
into LF. Between runs only times changed: each section's time, the
total, the times of the asynchronous messages in sections 5 and 16
(within a few milliseconds), the longest `sendto` in section 12 (within
microseconds), and a millisecond here and there in sections 12 and 15.
Everything else was the same in all runs. Sections 10 and 15 gained
lines after the first run. The port numbers in 18b depend on how many
sockets were made before them since Windows started.

Section 19 runs only when the command line has `/linkdown` (`--run
'C:\PRB\WSUDP.EXE /linkdown'`), as it waits up to 10 minutes for the
link to go down. It ran in two more runs, with the whole probe and a
build from before that switch, which ran it always, and its lines are in
`results-win98se-86box-link-down.txt`: first the whole log of a run with
the link down from power-on, then section 19 of a run that started with
the link up, where the link was pulled from 86Box's Media menu (NIC 1,
Connected) while 19u waited. 19u sends a DNS query to SLiRP's 10.0.2.3
every 2 s and goes on after two go unanswered. In 86Box 6.0 the link is
down when `net_01_link` has bit 1 set (`NET_LINK_DOWN` is `1 << 1` in
`src/include/86box/network.h`, and the DP8390 core that the NE2000 cards
use neither sends nor receives frames then), so the first of those runs
used `--set Network.net_01_link=2`; 1 sets no known bit and leaves the
link up. 19u's log shows it: no DNS answer in that run, answers until
the link was pulled in the other. The NE2000 has no link status
register, and 86Box's NE2000 doesn't tell the driver about the link, so
in these runs Windows never knew that the cable was out.

## Results

- `WSAStartup` through WSOCK32 gives `wHighVersion` 0202 and the version
  asked for, up to 2.2, `szDescription` "Microsoft wsock32.dll, ver2.2,
  32bit of Apr 22 1999, at 20:29:32.", `szSystemStatus` "On Win95.",
  `iMaxSockets` 32767 and `iMaxUdpDg` 65467; 3.3 fails with
  WSAVERNOTSUPPORTED (10092). WS2_32 gives "WinSock 2.0" and "Running",
  and for 2.2 `iMaxSockets` and `iMaxUdpDg` 0.
- `gethostbyname` of the own name and of "" give the own name and
  address; "localhost" gives the own name as `h_name` and 127.0.0.1;
  "127.0.0.1" gives itself as `h_name`. `gethostname` into 3 bytes fails
  with WSAEFAULT.
- `gethostbyname`, `getservbyname` and `getprotobyname` each have their
  own buffer, so one doesn't change another's result. `inet_ntoa` has
  one buffer of its own, which each call overwrites.
- The protocol table has ip to rvd with the upper case name as the one
  alias, and no "raw" or 255. The service table has no http; tftp is
  only udp, ftp only tcp; a NULL protocol gives the first entry, tcp
  where there are both. Names are matched in any case.
- The rest of the service table, read from the image's
  `C:\WINDOWS\SERVICES` (no probe run): echo, discard, daytime,
  chargen, time and domain for tcp and udp; tftp, ntp and nbname (137)
  only for udp; ftp, telnet and smtp only for tcp. Their aliases:
  discard "sink" and "null", chargen "ttytst" and "source", time
  "timserver", domain "nameserver", ntp "ntpd" and "ntp", smtp "mail".
- `WSACancelAsyncRequest` on a lookup that has been asked for fails with
  WSAEINVAL even before any message is pumped, and the message comes
  anyway: the lookup is done by then. Cancelling 0 returns 0. A buffer
  too small gives the message with WSAENOBUFS (10055) and the length
  needed.
- Binding twice fails with WSAEINVAL. A second socket on a bound port
  fails with WSAEADDRINUSE without SO_REUSEADDR, and works with it on
  the second socket alone. With it on both, the socket bound last got
  all three datagrams sent to the port. 127.0.0.1 can be bound on a
  port bound to 0.0.0.0. An address that isn't the machine's fails with
  WSAEADDRNOTAVAIL; any 127.x.x.x works.
- SO_RCVBUF and SO_SNDBUF are 8192, SO_SNDTIMEO and SO_RCVTIMEO
  FFFFFFFF, IP_TTL 32, IP_MULTICAST_TTL and IP_MULTICAST_LOOP 1. Options
  that don't apply to UDP fail with WSAENOPROTOOPT (10042), SO_LINGER
  included; a bad level fails with WSAEINVAL. Set to 1, SO_DEBUG,
  SO_REUSEADDR and SO_DONTROUTE read back as 2, 20h and 4. An optlen
  under 4 fails with WSAEFAULT. SO_RCVBUF is capped at FF00h.
- FIONREAD gives the size of the first datagram queued, not the sum
  (600 with 600 and 5 queued). SIOCATMARK and unknown commands fail
  with WSAEINVAL.
- A socket bound to 127.0.0.1 gets only what is sent to 127.0.0.1, and
  one bound to the own address only what is sent there. The source
  address seen is the address the datagram was sent to: 127.0.0.1 or
  the own address. A datagram bigger than the buffer gives WSAEMSGSIZE
  with the buffer filled, and the rest is lost. MSG_OOB fails with
  WSAEOPNOTSUPP on both sides. A 0-byte datagram is received as 0 bytes.
- Loopback and own-address datagrams of up to 12280 bytes arrive (18a),
  those of 12281 and more don't, whatever SO_RCVBUF is, while
  broadcasts of up to 65508 bytes arrive. `sendto` takes up to 65527
  bytes and fails with WSAEINVAL above. With the default SO_RCVBUF, 9
  datagrams of 1024 bytes of a burst of 32 were kept.
- Broadcasts to 255.255.255.255 and to the subnet reach sockets bound to
  0.0.0.0 and to the own address, the sender's own included, with the
  own address as source; not those bound to 127.0.0.1. Without
  SO_BROADCAST, 255.255.255.255 fails with WSAEACCES, but the subnet
  broadcast is sent.
- Sends to the subnet address with no host all succeed at once, blocking
  or not, and later loopback and broadcast datagrams aren't held up.
- Connected UDP: `sendto` with an address fails with WSAEISCONN, with a
  NULL one it sends to the peer; only datagrams from the peer's address
  and port are received. Connecting to 0.0.0.0:0 disconnects. `send`
  unconnected fails with WSAENOTCONN.
- After `shutdown` SD_SEND, `sendto` fails with WSAESHUTDOWN; after
  SD_RECEIVE, datagrams are still queued and readable but `recv` fails
  with WSAESHUTDOWN.
- `select` with no sockets fails with WSAEINVAL, a bad socket with
  WSAENOTSOCK. A UDP socket is always writable. Timeouts of a second or
  more waited half a second longer than asked; a negative `tv_sec`
  waited for longer than the section's limit.
- `WSAAsyncSelect` posts FD_WRITE at once, FD_READ for the first
  datagram, none for a second until a `recv`, which posts another for
  the one left. FIONBIO off after it fails with WSAEINVAL.
- After `WSACleanup`, calls fail with WSANOTINITIALISED (10093).
- 18b: ports for sockets bound to 0.0.0.0:0, and for an unbound
  socket's first `sendto`, are handed out one after another (1061 to
  1067 here), and a closed socket's port isn't given out again at once.
- 18c: WS2_32 answers 0303 with 0 and wVersion 0202, and 0201 with
  wVersion 0101. For 2.x (0303, 0002) it gives `iMaxSockets` and
  `iMaxUdpDg` 0, for 1.x 32767 and 65467.
- 18d: SO_SNDBUF takes 0 and 1000000 and reads them back as they are;
  a `sendto` with SO_SNDBUF 0 works. SO_RCVTIMEO 0 means no time limit:
  `recv` waited until another thread closed the socket (WSAENOTSOCK).
  0xFFFFFFFF reads back as FFFFFFFF for both time-outs.
- 18e: a socket bound to a specific address takes the datagrams sent to
  that address, and one on 0.0.0.0 the rest, in whichever order they
  were bound, with or without SO_REUSEADDR. Binding the own address on
  a port bound to 0.0.0.0 works without SO_REUSEADDR.
- 18f: 127.255.255.255 and the subnet broadcast are sent and received
  with or without SO_BROADCAST.
- 18g: `gethostbyaddr` of an address with no name fails with
  WSANO_DATA (11004), after about 4.5 s, and at once with length 3 or
  type 0.
- 18h: WSOCK32 gives SO_MAX_MSG_SIZE 65527 when started at 1.1 too.
- 18i: SO_PROTOCOL_INFOA needs 372 bytes and sets the length to 372.
  With 100 it fails with WSAEFAULT and sets the length to 372; with
  1024 it leaves the length at 1024. The provider is
  {FF017DE0-CAE9-11CF-8A99-00AA0062C609}, with a chain of length 1 whose
  entries are all 0.
- 18j: on a connected socket, `sendto` with a NULL address and length
  16 sends to the peer; any address with length 0 fails with WSAEFAULT.
- 18k: after the last `WSACleanup`, `gethostbyname`, `getservbyname`
  and `getprotobyname` fail with WSANOTINITIALISED, while `inet_addr`
  and `inet_ntoa` still work.
- 19, link down, from power-on or pulled while running: Winsock behaves
  as with the link up. Windows keeps 10.0.2.15 (from power-on, it kept
  the address its DHCP lease gave it before), and `WSAStartup`,
  `gethostname` and `gethostbyname` of the own name and "localhost"
  give what they give with the link up. Binding 0.0.0.0:0 and the own
  address works. Every `sendto` succeeds at once with the full length:
  to the host that isn't there, to the gateway 10.0.2.2, to both
  broadcasts, to the own address and to 127.0.0.1, and 50 in a row to
  the gateway, blocking or not, with no WSAEWOULDBLOCK. Both broadcasts
  and the own-address datagram still reach a socket bound to 0.0.0.0 on
  the machine, with the own address as source, and the loopback one
  with 127.0.0.1. Nothing comes back from the gateway.
- With the link down from power-on, `gethostbyaddr` waits for the DNS
  server that can't be reached: of an address with no name (18g) it
  fails with WSANO_DATA after about 21.5 s, against 4.5 s with the link
  up, and of the own address (section 2) it took longer than the
  section's 20 s limit, where it answers at once with the link up.

## No network card

`results-win98se-86box-no-card.txt` is a run of sections 1 to 18 on the
same disk image in 86Box with no network card, so TCP/IP is installed
but has no adapter. This is the machine the built-in Windows is when it
has never been in a LAN room. The command is the one above without the
four `--set` options of the network:

- Sockets are made and bound as with the card. The machine has no
  address: the probe finds no own address and logs 0.0.0.0, and
  `gethostbyname` of its own name and of "" gives 127.0.0.1.
- The probe works out the subnet broadcast and the missing host (.77)
  from the own address, so with none they are 0.0.0.0 too. Its lines
  for the own address, "dead(.77)" and "subnet-bcast" are all of
  0.0.0.0 in this run, and no other host's address was tried (#3927).
- 0.0.0.0 and 127.0.0.2 bind (6).
- Each `sendto` that passes the argument checks sends the full length.
  Only what goes to 127.0.0.0/8 arrives, 127.255.255.255 included.
  Nothing sent to 0.0.0.0 or to 255.255.255.255 arrives on the machine
  (9 to 13). Section 10 ran out of time in its sends to 0.0.0.0 with a
  receive buffer of FF00h.
- `gethostbyname("127.0.0.1")` fails with WSAHOST_NOT_FOUND, and
  `gethostbyaddr` of 127.0.0.1 and of any other address fails with
  WSANO_DATA at once (2, 18g).

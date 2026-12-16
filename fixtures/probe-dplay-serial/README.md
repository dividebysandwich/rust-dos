# DirectPlay Serial on Windows 98 SE

Compile both C probes as 32-bit Windows GUI programs with Open Watcom
and link to OLE32. The reference probe uses the stock DirectPlay COM
class and enumerates its own provider addresses. Its results are from
the clean Windows 98 SE reference image in 86Box. Pass the argument
`explicit` to open a host session with the COM1/57600
compound address. Without an argument the probe cancels the default
dialog.

On the reference image, Serial initializes without taking COM1.
An explicit COM1/57600 Open(CREATE) succeeds and makes COM1 exclusive.
Without COM settings, Open shows a Serial Connection dialog. Its
defaults are COM1, 57600 baud, one stop bit, no parity, and RTS/DTR.
Cancel returns 88770118 and leaves COM1 free. The registered Modem
provider returns 887700FA on this image, which has no installed modem.

The round-trip probe takes the argument `host` or `join`. Run each role
in a separate rust-dos instance with its own C: and COM1 connected to
the other through the null-modem backend. Join the same room on a relay
explicitly bound to 127.0.0.1. The host opens an explicit COM1 connection,
the joiner discovers that host and joins, and each reads the other
instance's application message. Both write SERIAL.TXT and should end
with `done=1`. No physical modem, public relay or Windows peer is used.

The equivalent run of the probe with EnumSessions in place of
Open showed the same bare-address dialog and Cancel result.

On main at c089430eab251d4586f99391cd877ff05a02ff43, the Serial
probe stops at InitializeConnection with 887700FA. As a control, the
same program's 	cp-host and 	cp-join roles ran through discovery,
join, application message and reply, and Close, with done=1 on both
guests.

The native reference also covers `EnumSessions` with its `discover`
argument. The Win98 dialog appears, and Cancel returns 88770118.

Use `roundtrip.ps1` from Windows to manage the two private guests and
relay. Supply a freshly compiled probe and trusted emulator/relay
executables.

```sh
rust-dos-lock shared --name dplay-serial -- powershell.exe -NoProfile \
  -File fixtures/probe-dplay-serial/roundtrip.ps1 -Provider serial \
  -Emulator RUST_DOS -Relay RUST_DOS_RELAY -Probe ROUNDTRIP_EXE \
  -Work NEW_OUTPUT_DIRECTORY
```

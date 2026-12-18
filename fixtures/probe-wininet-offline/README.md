# WININET on a PC with no network

`inetprb.c` is a Win32 program that calls the WININET functions that
Cyberswine's player imports (#3743). It logs each call's result and
the last error after it (`57005` is the `0xDEAD` the probe sets before
a call, so that number means the call left the error as it was). It:

- opens sessions with InternetOpenA as MFC's CInternetSession does
  (the program's name, the registry's settings, no proxy), and with the
  other access types and flags;
- asks a session for its options with InternetQueryOptionA, with
  buffers that fit and buffers that don't;
- sets a status callback twice, and on a null and a bad handle;
- calls the file functions on a session, a null handle and a bad one;
- opens URLs of each scheme with InternetOpenUrlA, logging the status
  callbacks it gets;
- closes the handles twice.

`urlprb.c` gives InternetCanonicalizeUrlA and InternetCrackUrlA 33
URLs and file paths, the player's `D:\CSWINECD\EPISODE1.TXT` among
them, with each flag, and cracks each URL with buffers, with pointers
into the URL, and as MFC's AfxParseURL does: canonicalized in browser
mode, with buffers for the server and the path only. The unit tests in
`src/win32/wininet/url.rs` check its results.

`build.sh` builds `INETPRB.EXE` and `URLPRB.EXE` with MinGW-w64's i686
compiler. `tools/guest_probe.py` ran them on Windows 98 SE in 86Box,
`INETPRB.EXE` as `C:\INETPRB\INETPRB.EXE`. They write their logs to
`C:\INETPRB\INETPRB.TXT` and `C:\INETPRB\URLPRB.TXT`. The 86Box machine
has no network adapter. `results-win98se-86box.txt` and
`results-win98se-86box-urls.txt` are Windows 98 SE's logs (WININET
5.00.2614.3500).

What Windows 98 SE does:

- **A session needs no network.** InternetOpenA gives handles from
  `00CC0004` up, 4 apart, and sets the last error to 0. Only an access
  type it doesn't know fails, with ERROR_INVALID_PARAMETER.
- **A session's options:** its handle type is 1, its context 0, the
  timeouts 300000 ms and the connect retries 5, the version 1.2 and the
  state connected. Its user agent comes back without its 0; a buffer
  without room for the 0 fails with ERROR_INSUFFICIENT_BUFFER and the
  size with it. A session that takes the registry's settings has direct
  access. One that asked for a proxy has its proxy, and a bypass list
  of the proxy, a space and the list it gave. The options of URL
  handles fail with ERROR_INTERNET_INCORRECT_HANDLE_TYPE, and those it
  doesn't know with ERROR_INVALID_PARAMETER. Failures set the size to 0.
- **No URL opens but a file's.** A named server's fails with
  ERROR_INTERNET_NAME_NOT_RESOLVED (12007), an address with
  ERROR_INTERNET_CANNOT_CONNECT (12029), and a URL with no scheme it
  knows, or no server, with ERROR_INTERNET_UNRECOGNIZED_SCHEME (12006).
  A `file:` URL opens the file.
- **The status callback** is called as a URL is tried, with the
  context the call gave.
- **The file functions** fail on a session and on a handle that isn't
  one, and InternetSetFilePointer returns `FFFFFFFF` with the last
  error as it was.

`results-rust-dos-branch.txt` and `results-rust-dos-branch-urls.txt`
are the logs of the same programs on rust-dos's built-in Windows 98 SE
at 0ebaa27fe (`guest_probe.py --no-86box --rust-dos`). The URL log is
the same as Windows 98 SE's. The session log differs only where the
branch doesn't open `file:` URLs or call the status callback (#3744),
and in InternetGetConnectedState's result, which this change leaves
alone (#3378). The URL that the `file:` line opens on Windows takes a
handle, so its later handles are 4 above the branch's.

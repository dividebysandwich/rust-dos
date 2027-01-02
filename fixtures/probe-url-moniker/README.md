# URL monikers

`urlmk.c` asks URLMON.DLL what the Shockwave Flash control asks of it, and
what goes with that: CreateURLMoniker and the names of monikers,
RegisterBindStatusCallback, CreateAsyncBindCtx, BindToStorage of local
files with each call of the callback, the methods of the moniker, the
binding and the stream, the MIME types of files, and
HlinkSimpleNavigateToMoniker. It writes `C:\PRB\URLMK.TXT`. Each section
runs in a child process, as some calls fault.

`urlmk2.c`, which includes the first, asks for the rest: GetBindResult
after each kind of failure, the IStorage of a compound file,
ReleaseStgMedium in the callback, contexts with an enumerator of formats,
callbacks with more interfaces, a BINDINFO with data to send, the stream's
position, size and times, servers and other kinds of addresses, and the
extensions that the registry has with and without a type. It writes
`C:\PRB\URLMK2.TXT`.

Build them with MinGW-w64:

```sh
i686-w64-mingw32-gcc -O1 -Wall -mwindows -o urlmk.exe urlmk.c -lole32 -luuid
i686-w64-mingw32-gcc -O1 -Wall -mwindows -o urlmk2.exe urlmk2.c -lole32 -luuid
```

- `results-win98se-86box.txt` and `results2-win98se-86box.txt`: Windows
  98 SE in 86Box (`tools/guest_probe.py`).
- `results-rust-dos.txt` and `results2-rust-dos.txt`: the built-in
  Windows.

The unit tests of `src/win32/urlmon/name.rs` and `mime.rs` read the
Windows logs for the monikers' names and the MIME types.

What Windows 98 SE does with a local file:

- BindToStorage calls the callback for everything before it returns,
  whatever GetBindInfo's flags and the file's size: GetBindInfo,
  OnStartBinding, OnProgress with the codes 11, 13 (the MIME type), 4, 14
  (the path) and 6, OnDataAvailable once with the whole file, and
  OnStopBinding. Only GetBindInfo's and OnStartBinding's errors stop it.
- A missing file gives 800C0005 and a folder 800C0015, also through
  OnStopBinding. An address without a known scheme gives 800C000D before
  OnStartBinding.
- IUnknown instead of IStream gives a file's path (TYMED_FILE), and
  IStorage the storage of a compound file.
- GetBindResult gives zeros while all goes well, and from just before
  OnStopBinding on the protocol's class and its error, such as 2 for a
  file that isn't there. Where OnStartBinding refuses, the class stays
  zero and the error is what it gave.
- However the binding ends, also where GetBindInfo fails, its data to send
  is freed as ReleaseStgMedium does (a stream is released, also if it has an
  owner) and pUnk is released. szExtraInfo and szCustomVerb stay.
- A stream's Clone starts at the file's start. Its size is the file's at
  the moment of the call.

Where the built-in Windows differs:

- An address on a server, `mailto:` and other addresses end while
  BindToStorage runs. Windows returns MK_S_ASYNCHRONOUS to an asynchronous
  callback, and the end comes from the message loop. For HTTP Windows also
  asks the callback for IHttpNegotiate, and in the first bindings of a
  process to a server, and for `mailto:`, for IInternetBindInfo.
- The callback's IInternetProtocol and the one that its IServiceProvider
  has aren't used. Windows binds through the first and asks for the
  second.
- A `javascript:` address runs no script, `res:` finds no resource, and
  `mailto:` starts no mail program.
- BindToObject gives E_NOTIMPL.
- Of the extensions in the registry only .txt has a type. URLMON knows the
  types of all that are in Windows' log.
- The moniker has no IMarshal and IROTData, the binding no IServiceProvider
  and IInternetBindInfo, and the callback's holder no IServiceProvider,
  IHttpNegotiate and IAuthenticate.
- In OnDataAvailable the medium's owner is the binding, and another object
  on Windows, where the binding has more references.
- CreateAsyncBindCtxEx and CreateFormatEnumerator aren't there.
- ComposeWith another kind of moniker gives E_NOTIMPL, where Windows makes
  a generic composite.
- DllCanUnloadNow always gives S_OK. Windows' gives S_FALSE once the
  process has made an object.
- Hash gives other values, and RelativePathTo always the other moniker.
- HlinkSimpleNavigateToMoniker opens the address or the file with the
  program the registry has for it, without a place in it. Windows opens
  Internet Explorer, also for a text. The object's site isn't asked for
  anything.

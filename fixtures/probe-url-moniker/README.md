# URL monikers

`urlmk.c` asks URLMON.DLL what the Shockwave Flash control asks of it, and
what goes with that: CreateURLMoniker and the names of monikers,
RegisterBindStatusCallback, CreateAsyncBindCtx, BindToStorage of local
files with each call of the callback, the methods of the moniker, the
binding and the stream, the MIME types of files, and
HlinkSimpleNavigateToMoniker. It writes `C:\PRB\URLMK.TXT`. Each section
runs in a child process, as some calls fault.

Build it with MinGW-w64:

```sh
i686-w64-mingw32-gcc -O1 -Wall -mwindows -o urlmk.exe urlmk.c -lole32 -luuid
```

- `results-win98se-86box.txt`: Windows 98 SE in 86Box
  (`tools/guest_probe.py`).
- `results-rust-dos.txt`: the built-in Windows.

The unit tests of `src/win32/urlmon/name.rs` and `mime.rs` read the
Windows log for the monikers' names and the MIME types.

What Windows 98 SE does with a local file:

- BindToStorage calls the callback for everything before it returns,
  whatever GetBindInfo's flags and the file's size: GetBindInfo,
  OnStartBinding, OnProgress with the codes 11, 13 (the MIME type), 4, 14
  (the path) and 6, OnDataAvailable once with the whole file, and
  OnStopBinding. Only GetBindInfo's and OnStartBinding's errors stop it.
- A missing file gives 800C0005 and a folder 800C0015, also through
  OnStopBinding. An address without a known scheme gives 800C000D before
  OnStartBinding.
- IUnknown instead of IStream gives a file's path (TYMED_FILE).

Where the built-in Windows differs:

- An address on a server and `mailto:` fail while BindToStorage runs.
  Windows returns MK_S_ASYNCHRONOUS to an asynchronous callback, and the
  end comes from the message loop. For HTTP Windows also asks the callback
  for IInternetBindInfo and IHttpNegotiate.
- BindToObject gives E_NOTIMPL.
- The moniker has no IMarshal and IROTData, the binding no IServiceProvider
  and IInternetBindInfo, and the callback's holder no IServiceProvider,
  IHttpNegotiate and IAuthenticate.
- The medium's owner in OnDataAvailable is the stream itself, which then
  has one reference more than Windows' has. There it is another object.
- CreateAsyncBindCtxEx isn't there.
- Hash gives other values, and RelativePathTo always the other moniker.
- HlinkSimpleNavigateToMoniker opens the address with the program the
  registry has for it, which the built-in Windows hasn't got.

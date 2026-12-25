# The bind context, and OLE's IRunnableObject helpers

LEGO Creator: Knights' Kingdom shows its films with Windows Media Player
6.4's control, which calls OleLockRunning as it is activated, and opens a
`file://` address through URLMON when a game starts, which makes a bind
context. `bindctx.c` shows what Windows 98 SE's OLE32 does in
CreateBindCtx, IBindCtx, OleRun, OleLockRunning, OleIsRunning and
OleSetContainedObject.

The program has objects of its own, A, B and C, that log each call they
get. A has IRunnableObject in the last cases, and its methods answer
S_OK, S_FALSE or E_FAIL. Null arguments, which can crash the program, are
each passed in a process of its own, which logs a fault.

## What Windows 98 SE does

`results-win98se-86box.txt` is the log from Windows 98 SE in 86Box, on
the standard machine of `docs/guest-probes.md`.

- **CreateBindCtx** works before OleInitialize. A reserved argument other
  than 0 gives E_INVALIDARG and leaves the output as it was. The object
  has IUnknown and IBindCtx, and not IMarshal or IPersist.
- **Options:** a new context has a BIND_OPTS2 of 32 bytes: no flags,
  STGM_READWRITE, no deadline, CLSCTX_SERVER, locale 409 and no server.
  SetBindOptions copies as many bytes as the caller's cbStruct says over
  the context's options, cbStruct included. More than 32 gives E_INVALIDARG
  and changes nothing. GetBindOptions
  copies the smaller of the two sizes and puts it in the caller's
  cbStruct. After 8 bytes are set, only 8 come back. Whether the locale
  is the user's isn't known: this Windows has English alone, and
  SetThreadLocale takes no other there.
- **Parameters:** names are told apart by case, and the empty name is
  one. Registering a name again releases its old object first and then
  takes a reference to the new one. A name that isn't there gives E_FAIL
  and a null object. EnumObjectParam gives E_NOTIMPL. A null name faults
  in RegisterObjectParam and gives E_FAIL in the other two.
- **Bound objects:** an object can be registered more than once, and
  RevokeObjectBound takes its newest registration back. An object that
  isn't bound gives MK_E_NOTBOUND. ReleaseBoundObjects releases the
  newest first.
- **The last Release** releases the bound objects, the newest first, and
  then the parameters. Their order isn't that of their registration: the
  log fits one by the names' lengths and then their letters.
- **The helpers** query the object for IRunnableObject, call its method
  with their arguments as they are, release the interface and give the
  method's answer. OleRun passes no bind context. Without the interface,
  whatever error QueryInterface gives, OleRun, OleLockRunning and
  OleSetContainedObject give S_OK and OleIsRunning gives 1. Without an
  object they give E_INVALIDARG, and OleIsRunning 0.

## What rust-dos does

`results-rust-dos.txt` is from the built-in Windows with these
functions. It differs from Windows 98 SE's log in the order in which the
last Release lets go of the parameters, which is that of their
registration, and in SetThreadLocale, which takes a locale that isn't
installed.

## Running it

`build.cmd` builds it from this directory in an x86 Visual Studio tools
prompt. From the repository's root:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-bind-context/bindctx.exe='C:\PRB\BINDCTX.EXE' \
    --run 'C:\PRB\BINDCTX.EXE' --log 'C:\PRB\BINDCTX.TXT' --done done \
    --out fixtures/probe-bind-context/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-bind-context/results-rust-dos.txt
```

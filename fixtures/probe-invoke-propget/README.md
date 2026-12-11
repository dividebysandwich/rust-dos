# ITypeInfo::Invoke: a property get given arguments

This probe is for #3880. Demise: Rise of the Ku'tan's InstallShield 6
setup stopped with "Setup failed to run installation: (0x8002000e)":
the engine's script reads the property `Errors` with an argument,
`Errors(i)`, through ITypeInfo::Invoke, and the property takes none.
rust-dos answered DISP_E_BADPARAMCOUNT (8002000E).

`propget.c` makes a type library with CreateTypeLib2,
`C:\PRB\P.TLB`, for IOuter, an IUnknown-based interface with three
property gets that take no arguments: `Errors` (memid 1) returns a
VARIANT holding an object, `Obj` (memid 2) an IDispatch*, `Num`
(memid 3) a long; and a method `Item` (memid 4) that takes a long.
The object behind `Errors` and `Obj` has an IDispatch whose Invoke
logs what it gets and returns VT_I4 100 plus its first argument. Each
property is invoked with 0, 1 and 2 arguments (VT_I4 5, then 6) and
with DISPATCH_PROPERTYGET, DISPATCH_METHOD|DISPATCH_PROPERTYGET and
DISPATCH_METHOD, twice with no result VARIANT, and `Item` with 1 and 2
arguments. The log is `C:\PRB\PROPGET.TXT`. It writes the type library
there too, as hex in `tlb:` lines, since rust-dos has no CreateTypeLib2:
when `C:\PRB\P.TLB` is there already, the probe loads it instead.
`build.sh` builds `PROPGET.EXE` with Open Watcom (`WATCOM` set to its
folder).

## The runs

`tools/guest_probe.py` ran it on Windows 98 SE in 86Box:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put fixtures/probe-invoke-propget/PROPGET.EXE='C:\PRB\PROPGET.EXE' \
        --run 'C:\PRB\PROPGET.EXE' --log 'C:\PRB\PROPGET.TXT' \
        --done done --work WORK --out LOG

`results-win98se-86box.txt` is that log without its `tlb:` lines. The
library those lines hold, made into `P.TLB`, went in with
`--put P.TLB='C:\PRB\P.TLB'` for the runs on rust-dos (`--no-86box
--rust-dos`): `results-rust-dos-main.txt` on main e40e9acec and
`results-rust-dos-branch.txt` on the pull request's build. It is also
`tests/win32/data/propget-win98se.tlb`, which the pull request's test
loads. From the first call on, the branch's log is the same as
Windows'. Before it, Windows' log says how the library was made and
rust-dos's that it was there. SetFuncAndParamNames fails on Windows
(8002802B) and the probe goes on without names, as Invoke looks up
members by MEMBERID.

## Results

- **A property get with no parameters, given arguments, is applied to
  what it returns** when that is an object. That holds for a VARIANT
  holding a VT_DISPATCH and for an IDispatch*, with
  DISPATCH_PROPERTYGET alone or with DISPATCH_METHOD. Invoke gets the
  property with no arguments. It then calls the object's
  IDispatch::Invoke with DISPID_VALUE, IID_NULL, the user's locale
  (0409 on this US machine), the same flags and DISPPARAMS, and the
  caller's EXCEPINFO and argerr. The result VARIANT is the caller's,
  or one of Invoke's own when the caller passed NULL. The object's
  result and HRESULT are the call's: VT_I4 105 for `Errors(5)` and
  `Errors(5, 6)`. Main answered DISP_E_BADPARAMCOUNT for all of these.
- **A property that isn't an object** (`Num`, a long) is got, and the
  call returns DISP_E_NOTACOLLECT (80020011) with no result.
- **DISPATCH_METHOD alone** doesn't find a property get:
  DISP_E_MEMBERNOTFOUND (80020003). **A method given more arguments
  than it takes** gives DISP_E_BADPARAMCOUNT. Main did both already.

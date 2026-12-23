# SafeArrays, VARIANTs and IRecordInfo on Windows 98 SE

This probe was for #3995. It logs what Windows 98 SE's OLEAUT32 2.40
does in the calls that pull request adds or changes, where Wine's
`safearray.c` (`fixtures/probe-safearray-win98`) doesn't look: arrays
and VARIANTs of records, descriptors from SafeArrayAllocDescriptorEx,
which types VariantClear, VariantCopy and VariantChangeType take,
changes of arrays, SafeArrayCopyData and SafeArrayCopy, and the
IRecordInfo of a type library's record.

`recprobe.c` runs with no C library, so it needs nothing but the system.
It writes its log to `C:\PRB\RI.TXT`, flushed after each line. Its
sections:

- **dummy:** an IRecordInfo of the probe's own, which logs each call
  made to it, under arrays of records (SafeArrayCreateEx, Put and
  GetElement, Copy, CopyData, Redim, DestroyData, Destroy,
  SetRecordInfo, a FADF_STATIC array) and VARIANTs of VT_RECORD
  (VariantCopy, VariantClear, VariantCopyInd). A malloc spy
  (CoRegisterMallocSpy, found with GetProcAddress) says whether
  VariantClear frees the record's block.
- **desc:** SafeArrayAllocDescriptorEx's features, element size and
  VARTYPE for each type, SafeArrayCreate of the types Wine's file
  checks, and arrays from SafeArrayAllocDescriptorEx with data, whose
  elements are interfaces, BSTRs or VARIANTs.
- **vt:** VariantClear, VariantCopy and VariantChangeType, to and from
  each of a list of types.
- **chg:** VariantChangeType of arrays: a BSTR and an array of VT_UI1
  each way, an array of VT_I4 to other types and to its own, in place
  and not, an empty array, a 2x2 array and one behind
  VT_BYREF|VT_VARIANT.
- **cpd, cpy, poi:** SafeArrayCopyData between arrays of other types,
  bounds and sizes, of interfaces, and of descriptors with no data;
  SafeArrayCopy's features; SafeArrayPtrOfIndex with no indices. The
  calls that fault on Windows run in a child process each, which logs
  the exception.
- **tlb:** a type library with a record `Rec` of the field kinds a
  record has (I4, BSTR, VARIANT, SAFEARRAY, IUnknown, a record, C arrays
  of I4 and of BSTRs, a pointer to an interface), an alias of it, two
  records with no GUID, an enum and an interface. It logs what
  GetRecordInfoFromTypeInfo and GetRecordInfoFromGuids give and what
  each IRecordInfo method does with a filled `Rec`, by the reference
  counts of the objects in it.

`r-win98se.tlb` is that library as Windows 98 SE's CreateTypeLib2 wrote
it, from the probe's own description of it in `make_tlb`. When
`C:\PRB\R.TLB` is there, the probe loads it rather than making it, so
the built-in Windows, which has no CreateTypeLib2, runs the same
section.

`build.sh` builds `RECPROBE.EXE` with MinGW:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-safearray-records/build.sh
```

It ran with `tools/guest_probe.py` on its Windows 98 SE image in 86Box,
OLEAUT32 2.40 (`OaBuildVersion` 002810B3), and on rust-dos in the same
way, from the repository's root:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-safearray-records/RECPROBE.EXE=C:\PRB\RECPROBE.EXE' \
    --put 'fixtures/probe-safearray-records/r-win98se.tlb=C:\PRB\R.TLB' \
    --run 'C:\PRB\RECPROBE.EXE' --log 'C:\PRB\RI.TXT' --done done \
    --rust-dos RUST-DOS --work WORK --out win98.txt --rust-dos-out rd.txt
```

## Results

`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-branch.txt` the built-in Windows' on #3995's branch.
They differ only where these say:

- The malloc spy: the built-in OLE32 has no CoRegisterMallocSpy, so its
  log says "unknown" where Windows says "freed".
- The calls that fault on Windows 98 SE: SafeArrayCopyData into or from
  a descriptor with no data, and SafeArrayCopy of one of VT_I4 with no
  data, end the child with C0000005. The built-in one returns
  E_INVALIDARG for the first two and an empty copy for the last.
  SafeArrayCopy of a descriptor of records with no data calls RecordCopy
  from address 0 on Windows; the built-in one makes no RecordCopy.
- What #4028 lists: GetField and GetFieldNoCopy of a record field and of
  a C array field, GetRecordInfoFromGuids with a library GUID that isn't
  registered, and PutField keeping a field's BSTR and SAFEARRAY.

What the logs show, among the rest:

- Arrays of records: SafeArrayCreateEx calls GetSize, then AddRef. Put
  and GetElement make AddRef, RecordCopy and Release, with no
  RecordClear. SafeArrayCopyData makes RecordCopy alone. Redim makes
  RecordClear of the records that go. DestroyData makes RecordClear of
  each record while pvData still points to them. SetRecordInfo releases
  the old IRecordInfo before it AddRefs the new one.
- SafeArrayAllocDescriptorEx leaves the element size 0 for every type.
  An array goes by its FADF flags alone: one of VT_UNKNOWN from it has
  FADF_HAVEIID and no FADF_UNKNOWN, and its elements get no AddRef or
  Release; one of VT_BSTR or VT_VARIANT has FADF_HAVEVARTYPE alone, and
  its elements are copied as bytes.
- VariantCopy of VT_RECORD calls GetSize, RecordCopy into a new block
  of the task allocator and AddRef; VariantClear calls RecordClear,
  frees the block, and Releases. A VT_BYREF record is copied as it is.
  A record with no IRecordInfo can't be copied (E_INVALIDARG).
- VT_I8 and VT_UI8 aren't types a VARIANT can have (DISP_E_BADVARTYPE).
  VariantCopy copies VT_VARIANT. Nothing changes to a VT_BYREF type or
  to VT_VARIANT (DISP_E_TYPEMISMATCH), and nothing to or from VT_CLSID
  (DISP_E_BADVARTYPE).
- VariantChangeType of an array of VT_I4 to its own type is
  DISP_E_TYPEMISMATCH. A one-dimensional array of VT_UI1, an empty one
  and one behind VT_BYREF|VT_VARIANT included, becomes a BSTR of its
  bytes.
- GetRecordInfoFromTypeInfo gives the same IRecordInfo for the same
  ITypeInfo, and refuses an alias and a record with no GUID. RecordCopy
  copies the BSTRs of a C array and AddRefs an interface a field points
  to. PutField takes only INVOKE_PROPERTYPUT, alone. An unknown field is
  TYPE_E_FIELDNOTFOUND.

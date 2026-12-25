# OLE's helpers for data and registered classes

Windows Media Player 6.4's control, DirectAnimation and the PAKMgr.ocx of
LEGO Creator: Knights' Kingdom import these from OLE32. `oledata.c` logs
what they do on Windows 98 SE:

- `CreateDataAdviseHolder`: references and interfaces; Advise with each
  of the ADVF_ flags, the calls that the data object and the sink then
  get, and those of SendOnDataChange with four sets of flags, with none
  when the data object has no data, and with two flags together; more sinks,
  their cookies and Unadvise, and which of them share the data; a medium
  with an owner; a target device; EnumAdvise and its enumerator, also
  while the holder changes; sinks that change the holder in OnDataChange.
- `OleRegGetUserType` and `OleRegEnumVerbs`: a class that isn't
  registered, one with only a name (also with a character over 7Fh) or
  without one, with AuxUserType keys, with a ProgID, with an empty Verb
  key, with six verbs and with one that has no value, and the verbs'
  enumerator.
- `OleDuplicateData`: four formats of global memory with four sets of
  flags and the display formats (CF_DSPTEXT and so on), a bitmap and a DIB
  section with their pixels, a palette, a metafile picture with its
  metafile, with none and with a deleted one, an enhanced metafile, no
  handle and one that isn't a handle.
- `WriteFmtUserTypeStg` and `ReadFmtUserTypeStg`: the bytes of the stream
  that the first writes, for seven storages, one of them with a name that
  the ANSI code page can't hold, and what the second reads back, also from
  streams that the program wrote itself: cut short, with a Macintosh
  format, and with long names.
- `DoDragDrop` without a data object, a source, a place for the effect or
  OleInitialize, and with all of them.
- A sink that leaves its holder while SendOnDataChange gets the data.
- Null pointers, each in a process of its own.

## Results

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

- Advise asks each sink that is already there for IProxyManager, then
  takes a reference of the new one. Its cookies count up, and a freed
  slot is used again. With ADVF_PRIMEFIRST the sink first gets the data,
  if the data object has it, and with ADVF_ONLYONCE too it isn't kept and
  its cookie is 0, which Unadvise accepts.
- SendOnDataChange asks for the data once for each FORMATETC, not for a
  sink with ADVF_NODATA, gives it to all sinks with that FORMATETC, and
  frees it after the last sink. When GetData fails the sinks are still
  called, with a medium of TYMED_NULL. A sink with ADVF_DATAONSTOP is
  called only for a change sent with it, and the others only for one
  without. A sink with ADVF_NODATA too is called for both, and gets the
  data for a change sent with ADVF_DATAONSTOP.
- The enumerator holds the holder and reads its sinks as they are at each
  Next. The FORMATETC's target device is a copy each time.
- OleRegGetUserType gives the class's own name for every form but 2 and
  3, for which alone the probe made AuxUserType keys, and for those when the
  key isn't there or is empty. A class
  without a name gives REGDB_E_INVALIDVALUE, but with an AuxUserType key
  that is so for form 1 alone, and the others give an empty string.
- The verbs come in the order of their numbers. A verb without flags has
  0, and one without attributes has 2. One without a value has an empty
  name. A new enumerator has two references, and its clone one.
- OleDuplicateData's copy is a moveable block, or a fixed one with flags
  40h. The log's `flags 2` is the lock count, since the program locks the
  copy twice before it asks for them. A metafile picture's copy has a
  metafile of its own, or none if the metafile is gone. The copy of a DIB
  section is a bitmap.
- A name that the ANSI code page can't hold is in the stream's Unicode
  part alone, and ReadFmtUserTypeStg gives no name for it. An accented
  letter that the page lacks (U+0100) is written as its bare letter. Other
  characters that have one near to them weren't probed.
- ReadFmtUserTypeStg gives STG_E_READFAULT for a stream that ends before
  its format, and DV_E_CLIPFORMAT for a format's name of 399 characters or
  more. One of 40 is fine.
- DoDragDrop gives E_INVALIDARG when an argument is missing, and leaves the
  effect as it was, and then CO_E_NOTINITIALIZED without OleInitialize.
  With all of them it asks the data object for its formats and doesn't
  return: the probe ends that process (exit code 99h).
- A sink that left while GetData ran isn't called.

## What rust-dos does

`results-rust-dos.txt` is from the built-in Windows with these
functions. It differs from Windows 98 SE's log in these things:

- With ADVF_NODATA most lines of Windows 98 SE's log show a handle in the
  medium, whose type is TYMED_NULL. rust-dos has 0 there.
- The copies of a 21-byte block have a GlobalSize of 24 or 32 on Windows
  98 SE and of 21 in rust-dos, whose GlobalSize doesn't round up (#5071).
- A DIB section's copy has 0 in the bits past the bitmap's width.
- For a Verb key that has a subkey without a number, Windows 98 SE gives
  the last verb twice. rust-dos gives that subkey as verb 0, so the clone's
  next verb differs too.
- DoDragDrop drags nothing: with all its arguments it gives
  DRAGDROP_S_CANCEL at once.

## Running it

`build.cmd` builds `OLEDATA.EXE` in an x86 Visual Studio developer
prompt. Run it with `tools/guest_probe.py` as in `docs/guest-probes.md`:
put it at `C:\PRB\OLEDATA.EXE`, read `C:\PRB\OLEDATA.TXT` and wait for
`done`.

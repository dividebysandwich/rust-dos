# OLE's helpers for data and registered classes

Windows Media Player 6.4's control, DirectAnimation and the PAKMgr.ocx of
LEGO Creator: Knights' Kingdom import these from OLE32. `oledata.c` logs
what they do on Windows 98 SE:

- `CreateDataAdviseHolder`: references and interfaces; Advise with each
  of the ADVF_ flags, the calls that the data object and the sink then
  get, and those of SendOnDataChange with four sets of flags, also when
  the data object has no data; two sinks, their cookies and Unadvise;
  EnumAdvise and its enumerator.
- `OleRegGetUserType` and `OleRegEnumVerbs`: a class that isn't
  registered, one with only a name (also with a character over 7Fh), with
  AuxUserType keys, with a ProgID,
  with an empty Verb key and with six verbs, and the verbs' enumerator.
- `OleDuplicateData`: four formats of global memory with four sets of
  flags, a bitmap, a palette, a metafile picture with and without its
  metafile, an enhanced metafile and no handle.
- `WriteFmtUserTypeStg` and `ReadFmtUserTypeStg`: the bytes of the stream
  that the first writes, for six storages, one of them with a name that
  the ANSI code page can't hold, and what the second reads back.
- `DoDragDrop` without a data object, a source or a place for the effect,
  and with all of them.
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
- SendOnDataChange asks for the data once for each sink, not for one with
  ADVF_NODATA. When GetData fails the sink is still called, with a medium
  of TYMED_NULL. A sink with ADVF_DATAONSTOP is called only for a change
  sent with it, and the others only for one without.
- OleRegGetUserType gives the class's own name for every form but 2 and
  3, and for those when AuxUserType hasn't the key.
- The verbs come in the order of their numbers. A verb without flags has
  0, and one without attributes has 2. A new enumerator has two
  references, and its clone one.
- OleDuplicateData's copy is a moveable block, or a fixed one with flags
  40h. The log's `flags 2` is the lock count, since the program locks the
  copy twice before it asks for them. A metafile picture's copy has a
  metafile of its own.
- A name that the ANSI code page can't hold is in the stream's Unicode
  part alone, and ReadFmtUserTypeStg gives no name for it.
- DoDragDrop gives E_INVALIDARG when an argument is missing, and leaves the
  effect as it was. With all of them it asks the data object for its
  formats and waits, for the mouse as it seems: the probe ends that
  process (exit code 99h).
- A sink that left while GetData ran isn't called.

## What rust-dos does

`results-rust-dos.txt` is from the built-in Windows with these
functions. It differs from Windows 98 SE's log in three things:

- With ADVF_NODATA Windows 98 SE's log shows a handle in the medium,
  whose type is TYMED_NULL. It is what the memory held before, and
  rust-dos has 0 there.
- The copies of a 21-byte block have a GlobalSize of 24 on Windows 98 SE
  and of 21 in rust-dos, whose GlobalSize doesn't round up (#5071).
- DoDragDrop drags nothing: with all its arguments it gives
  DRAGDROP_S_CANCEL at once.

## Running it

`build.cmd` builds `OLEDATA.EXE` in an x86 Visual Studio developer
prompt. Run it with `tools/guest_probe.py` as in `docs/guest-probes.md`:
put it at `C:\PRB\OLEDATA.EXE`, read `C:\PRB\OLEDATA.TXT` and wait for
`done`.

# What AllocSelector gives for a segment of more than 64 KB, on Windows 98 SE

This probe was for Dark Seed II (Cyberdreams, 1995), which ended with a
general protection fault when a new game started on the built-in Windows
(#5333). The game sets the limit of a spare selector to more than FFFFh,
copies it with AllocSelector, and reads through the selectors after the
one it gets, `__AHINCR` apart.

`allocsel.c` is a Win16 program. It allocates a block of 400,000 bytes
and copies three kinds of selector with AllocSelector: the block's first
and second, a spare one with limits from 0 to 7FFFFFFFh, and a code alias.
For each it writes the base (less the block's), limit and access byte of
the selectors it got, or "none" for one that LAR refuses, and what
FreeSelector of the first leaves. It also asks:

- how far apart two such calls in a row are;
- what AllocDStoCSAlias and PrestoChangoSelector give for the same source;
- what FreeSelector leaves for the second of a run, and for a first one
  whose limit was changed;
- what AllocSelector(0) gives, and which of AllocSelectorArray's selectors
  FreeSelector of the first one frees;
- what SelectorAccessRights sets and gives, what it leaves in the
  descriptor (DPMI's function 000Bh), and what it changes for FreeSelector
  and for AllocSelector(0)'s selector;
- what AllocSelector gives for a selector marked as not present (000Ch);
- what is left of a block of 200,000 bytes when FreeSelector frees its
  first or second selector.

It logs to `C:\PRB\ALLOCSEL.TXT`. `build.sh` builds `ALLOCSEL.EXE` with
Open Watcom.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from an installed disk
image, by `tools/guest_probe.py`. Its log is `results-win98se-86box.txt`,
main's is `results-rust-dos-main.txt` and the branch's is
`results-rust-dos-branch.txt`. All have CRLF turned into LF.

- AllocSelector gives one selector for each 64 KB of the source, as its
  limit has it: one up to FFFFh, two from 10000h. They follow each other,
  8 apart. Each base is 64 KB after the one before and each limit 64 KB
  less, and all have the source's access byte, a code segment's too.
- It gives 0 for a source whose run doesn't fit the table (7FFFFFFFh).
- FreeSelector frees the selector it gets and the ones after it, as many
  as the present limit of that selector covers. The second of a run takes
  the rest with it and leaves the first. It doesn't look whose they are:
  the first of AllocSelectorArray's four takes the second along once its
  limit is 10000h, and two of them at 20000h.
- AllocDStoCSAlias gives one selector with the source's whole limit: a
  second call gives the selector beside it. PrestoChangoSelector sets the
  one it is given and leaves the next as it was.
- AllocSelector(0) gives a selector whose descriptor is no segment's: LAR
  refuses it. SetSelectorBase sets its base, and it stays refused. This
  probe doesn't make it a segment. The loader in
  [probe-win16-self-loading](../probe-win16-self-loading/README.md) does,
  with PrestoChangoSelector, and on Windows 98 SE reads its code from the
  file through it.
- Of AllocSelectorArray's three, each given a limit of FFFh, FreeSelector
  of the first frees that one alone.
- SelectorAccessRights sets bits 1 to 4 of the access byte (the type and
  the S bit) and the G, D and AVL flags, and gives the same bits. It leaves
  the present bit and the privilege level as they are: rights of 72h don't
  take a selector away, and F2h doesn't make AllocSelector(0)'s one. A
  present descriptor has its accessed bit set afterwards, whatever the
  rights say.
- A selector marked as not present keeps its limit for GetSelectorLimit,
  and AllocSelector gives a run of such ones for it.
- DPMI's function 0006h gives the base of AllocSelector(0)'s selector.
- FreeSelector of a block's first selector takes the whole block's. The
  handle is no block's afterwards: GlobalSize and GlobalFlags give 0. That
  of its second leaves the first, and GlobalSize gives the whole size.
  GlobalFree gives 0 for both.

Earlier versions of the probe also freed the first of four selectors with
a limit of FFFFFFFFh, and one marked as not present. Their logs, which
aren't kept, end before those calls: the program didn't come back from
either.

The branch does the same but for two things, and for which free selector a
new one gets ("the next is 3 on" for AllocDStoCSAlias, "the next 7 on" for
the row of four). AllocSelector(0)'s descriptor is all zeros on rust-dos. On
Windows it isn't, and what SelectorAccessRights gives for it was 2, 4 and 6
in three runs, of which only the last one's log is kept; rust-dos gives 0.
SelectorAccessRights also left other bits in the byte with the flags there
(2Fh), which it doesn't here. On rust-dos a block stays one after
FreeSelector took its first selector, so GlobalSize still gives its size
(#5344).

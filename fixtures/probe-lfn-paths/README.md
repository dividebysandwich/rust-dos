# INT 21h's long name calls and odd paths

What the long name calls answer in a DOS box on Windows 98 SE for paths
with `...`, `..`, wildcards and characters that no name has.
KERNEL32's answers for such paths are in
`tests/win32/data/win98-path-wildcards.md`. This probe shows where DOS's
differ, since both take a path apart with the same code in rust-dos.

`lfnp.c` makes `C:\WP\DIR` with `SUB` and `F.TXT` in it. For each path it
asks for the attributes (7143h), the first match (714Eh) and the full, the
short and the long name (7160h, CL 0 to 2), opens and creates the file
(716Ch), makes and removes the directory (7139h and 713Ah), and changes to
it from `C:\WP\DIR\SUB` (713Bh, then 7147h). It deletes the path (7141h
with SI 0 and 1) and, but for the folders and the paths with `...`,
renames it to `N` and `F.TXT` to it (7156h). Then it renames a file, one that
isn't there and one in a folder that isn't there to odd names, and calls
7143h with BL 1, 2, 4 and 6. It logs the error, or -1 for a call that worked.
The program's first lines say how to build it.

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put lfnp.exe='C:\LFNP.EXE' --run 'C:\LFNP.EXE' \
    --log 'C:\PRB\LFNP.TXT' --done done --settle 40 --timeout 400
```

## What Windows 98 SE does

`results-win98se-86box.txt`:

- `...` is two folders up and `....` three, in every call. Going up past
  the root gives error 3, with `..` too. A folder that `..` or `...` takes
  out needn't be there.
- A wildcard in a folder's name gives an error even where `..` takes it
  out, unlike in KERNEL32: 3 from 7139h, 713Ah, 713Bh, 714Eh and 7141h with
  SI 1, and 2 from the others. 7160h with CL 0 takes one in the last part.
- A wildcard in the last part gives 2, but 3 from 7139h, 713Ah and 713Bh.
  714Eh finds what it matches, and 7141h with SI 1 deletes it.
- `|`, `<` and `>` in the last part give 2, but 3 from 7139h, 713Ah and
  713Bh. In a folder's name `|` and `<` give 3 from every call.
- 7160h with CL 1 or 2 gives 3 for a name that isn't there, also when its
  folder is.
- 713Bh gives 3 for every path that it refuses.
- A drive that isn't there gives 3, but 5 as the new name of a rename. With
  a wildcard in the path, 2 where that is its error above.
- An empty name gives 3, and 2 from 716Ch.
- A name on the network gives 5, but 18 from 714Eh, 53 from 7160h and 3 from
  713Bh.
- 7156h checks both names for these errors before it looks for the file. A
  new name that is a folder, `...` included, gives 5.
- 716Ch gives 5 for a folder, and 3 for a file in a folder that isn't there.

The unit test in `src/interrupts/lfn.rs` makes the same calls in rust-dos
and compares every answer. The probe has no 71A9h.

# What a view of a file writes back

Which pages of a file's view Windows 98 SE writes to the file, and when:
with FlushViewOfFile, UnmapViewOfFile and the end of the process. Vampire:
The Masquerade - Redemption's patch 1.1 maps its 180 MB file again for each
of its thousands of changes, so writing more than the changed pages takes
hours.

## The probe

`viewback.c` maps a file of eight pages (the last one half a page), reads
each page, and changes some through the view and some with WriteFile. A page
that the view only read and WriteFile changed since shows whether the view's
page is written over it. `sh build.sh` builds `VIEWBACK.EXE` with MinGW,
without the C library. It logs to `C:\VIEWBACK\OUT.TXT`, and starts itself
again for the end of a process:

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
    --put 'VIEWBACK.EXE=C:\VIEWBACK\VIEWBACK.EXE' \
    --run 'C:\VIEWBACK\VIEWBACK.EXE' --log 'C:\VIEWBACK\OUT.TXT' \
    --done done --out results-win98se-86box.txt
```

`results-win98se-86box.txt` is Windows 98 SE's log in 86Box. It names the
bytes of the file that differ from the start: `1010=W` is one written by
WriteFile, `3010=V` one written by the view.

## Results

- **Only the pages that the view changed are written.** The one it only read
  keeps what WriteFile wrote there. This is so for FlushViewOfFile,
  UnmapViewOfFile, ExitProcess and TerminateProcess.
- **A page is written whole.** What WriteFile wrote to a page that the view
  changed too, before or after, is lost.
- **FlushViewOfFile writes each page that the range touches.** The other
  changed pages wait. A range that goes past the file fails and writes
  nothing. Its last error isn't in the log, and rust-dos sets
  ERROR_INVALID_ADDRESS, as for an address outside a view.
- **With a size of 0** it counts the pages in the bytes from the address to
  the file's end, and starts at the address's page: from 5800h of 7800h
  bytes that is two pages, 5000h and 6000h, so 7000h waits. It goes to the
  end of the mapping, also from a view of only its first pages.
- **A page that was flushed counts as unchanged** until the view changes it
  again.
- **With two views, unmapping one writes the pages** of the whole mapping.
- **The view and the file aren't the same memory:** a page that a view has
  read doesn't show what WriteFile writes there after, also in a view that
  the same mapping's handle gives later. A page that this later view changes
  is written as it has it.
- **A page changed and then made PAGE_READONLY or PAGE_NOACCESS** is still
  written.
- A handle that reads the file sees the pages at once after
  UnmapViewOfFile. Nothing here shows when they reach the disk itself.

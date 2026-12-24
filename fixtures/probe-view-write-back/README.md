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
- **FlushViewOfFile writes the pages of the range it is given**, and with a
  size of 0 those to the view's end. The other changed pages wait.
- **A page that was flushed counts as unchanged** until the view changes it
  again.
- **The view and the file aren't the same memory:** a page the view has read
  doesn't show what WriteFile writes there after.
- A handle that reads the file sees the pages at once after
  UnmapViewOfFile. Nothing here shows when they reach the disk itself.

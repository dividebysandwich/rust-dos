# Win16 resource lifetime

This probe writes to a loaded resource, loads it a second time, releases
both references and loads it again. It checks which bytes survive and
reports the block's size and flags before and after release. It covers
discardable and non-discardable resource entries, including the NE
flags `0x0c30` used for NFL Football's bitmap resources.

Build with `WATCOM=/path/to/openwatcom bash build.sh`. From the repository
root, run on the Windows 98 SE 86Box machine with an installed image.

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put fixtures/probe-win16-resource-lifetime/RESFREE.EXE='C:\RESFREE.EXE' \
  --run 'C:\RESFREE.EXE' --log 'C:\PROBE.TXT' --done done
```

The first release returns the handle because another reference still
exists. The final release returns zero. A non-discardable block goes
away, including when locked, and reloading reads the original bytes. A
discardable block stays cached with its modified bytes. Passing an
ordinary global block to FreeResource frees it.

`heap.c` (`RESHEAP.EXE`, output in `results-win98se-heap-86box.txt`)
checks heap state immediately after LoadResource, plus GlobalLock,
GlobalWire, GlobalFix, GlobalDiscard and GlobalReAlloc. A fresh
discardable resource starts discarded (flags `0x4100`, size 0,
GlobalLock returns NULL) until LockResource reads it in; discarding it
later lets LockResource reload the original bytes. On a non-discardable
resource, GlobalLock leaves the lock count at 0 while GlobalWire and
GlobalFix increment it to 1.

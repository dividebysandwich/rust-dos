# GetInputState on Windows 98 SE

The program captures the mouse, moves it, then adds a key and a button.
It asks twice before reading the queue status and once after. The high
word shows the queued categories. The low word shows changes that the
two calls left unread.

Build with Open Watcom from this directory and run from the repo root
with the Windows 98 SE machine in docs/guest-probes.md.

```
wcl386 -q -bt=nt -l=nt_win -fe=input.exe input.c
```

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/input.exe=C:\INPUT.EXE' \
  --run 'C:\INPUT.EXE' --log 'C:\INPUT.TXT' --done done
```

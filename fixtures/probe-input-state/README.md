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

Leave the mouse and keyboard alone during both runs. Build and run the
second probe as follows and compare with edge-win98se-86box.txt.

```
wcl386 -q -bt=nt -l=nt_win -fe=edge.exe edge.c
```

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/edge.exe=C:\EDGE.EXE' \
  --run 'C:\EDGE.EXE' --log 'C:\EDGE.TXT' --done done
```

The second probe reads GetInputState once per sample. Taking a posted
message or missing the filter leaves a key fresh. Peeking at the key
counts as seeing it even if a hook rejects it or the key stays queued.
Reading a key leaves a new mouse button press fresh. The queue column
also records Windows' status bits after a filtered peek and destruction
of the target window, independently of the GetInputState return value.

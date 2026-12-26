# Empty DirectDraw color-key request

This probe uses its own two 32×32 RGB565 surfaces. It sets a source
key, calls `SetColorKey(0, NULL)`, reads the key back, and performs a
source-keyed blit. It does this for system and video surfaces.

Build with MinGW and run the executable in a Windows 98 SE guest:

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows probe.c -o KEYPROBE.EXE \
    -lddraw -lkernel32 -luser32
```

`win98se.txt` records the synthetic output on Windows 98 SE with its
S3 Trio driver and DirectDraw. Both empty requests succeed and the
existing key remains in use. The destination keeps its blue pixel
where the source was magenta, and receives green next to it.

# Offscreen popup painting probe

Run PAINTPRB.EXE in Windows 98 SE. The program writes C:\PAINTPRB.TXT
and shows the same results in a message box. Each trial posts a
private message before calling UpdateWindow without pumping the
queue. The fully offscreen windows have no update to paint, even
after an explicit InvalidateRect. The partly visible window reports
only the portion on screen. Visible updates paint synchronously
before a posted message is dispatched.

Build with a 32-bit MinGW compiler:

```sh
i686-w64-mingw32-gcc -march=i386 -mno-sse -fno-builtin -Os -nostdlib \
    -Wl,--entry,_entry paintprb.c -luser32 -lkernel32 -o PAINTPRB.EXE
```

/* Logs the selector limit (LSL) and GlobalSize of blocks from
   GlobalDOSAlloc and GlobalAlloc (GMEM_FIXED and GMEM_MOVEABLE, locked)
   for a few sizes, to C:\PRB\PRB.TXT, then exits. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

DWORD FAR PASCAL GlobalDOSAlloc(DWORD);
UINT FAR PASCAL GlobalDOSFree(UINT);

static HFILE out;

static void say(const char *s)
{
    _lwrite(out, (LPCSTR)s, strlen(s));
}

static unsigned long limit(unsigned short sel);
#pragma aux limit = \
    ".386" \
    "lsl eax, ax" \
    "jz ok" \
    "xor eax, eax" \
    "dec eax" \
    "ok:" \
    "mov edx, eax" \
    "shr edx, 16" \
    parm [ax] value [dx ax];

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const unsigned long sizes[] = {1, 13, 16, 17, 24, 26, 31, 32, 33, 100, 0x800, 0x1000};
    char line[160];
    int i;
    OFSTRUCT of;
    out = OpenFile("C:\\PRB\\PRB.TXT", &of, OF_CREATE | OF_WRITE);
    sprintf(line, "version %08lX\r\n", GetVersion());
    say(line);
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        unsigned long n = sizes[i];
        DWORD d = GlobalDOSAlloc(n);
        unsigned short sel = LOWORD(d);
        HGLOBAL f = GlobalAlloc(GMEM_FIXED, n);
        HGLOBAL m = GlobalAlloc(GMEM_MOVEABLE, n);
        void FAR *mp = GlobalLock(m);
        unsigned short msel = SELECTOROF(mp);
        sprintf(line, "size %4lX: dosalloc %s limit %4lX gsize %4lX | fixed limit %4lX gsize %4lX | moveable limit %4lX gsize %4lX\r\n",
                n, d ? "ok" : "fail", d ? limit(sel) : 0UL, d ? GlobalSize((HGLOBAL)sel) : 0UL,
                f ? limit((unsigned short)f) : 0UL, f ? GlobalSize(f) : 0UL,
                m ? limit(msel) : 0UL, m ? GlobalSize(m) : 0UL);
        say(line);
        if (d)
            GlobalDOSFree(sel);
        if (f)
            GlobalFree(f);
        if (m) {
            GlobalUnlock(m);
            GlobalFree(m);
        }
    }
    say("done\r\n");
    _lclose(out);
    return 0;
}

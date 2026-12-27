/* DPMI's memory blocks (INT 31h, functions 0501h to 0503h) for a Win16
   program: what a resize gives back, where the block is then and what it
   holds. README.md says how to run it. */
#include <windows.h>
#include <dos.h>

#define LOG "C:\\PRB\\RESIZE.TXT"
#define KB 1024L

static char line[400];
static WORD sel;
/* The bytes the block last made or resized has. */
static DWORD now;

typedef struct { int cf; WORD ax; DWORD bxcx, sidi; } Reply;

static void put(void) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
    line[0] = 0;
}

static Reply call(WORD ax, DWORD bxcx, DWORD sidi) {
    union REGS r;
    Reply a;
    r.w.ax = ax;
    r.w.bx = HIWORD(bxcx);
    r.w.cx = LOWORD(bxcx);
    r.w.si = HIWORD(sidi);
    r.w.di = LOWORD(sidi);
    r.w.dx = 0;
    int86(0x31, &r, &r);
    a.cf = r.w.cflag & 1;
    a.ax = r.w.ax;
    a.bxcx = MAKELONG(r.w.cx, r.w.bx);
    a.sidi = MAKELONG(r.w.di, r.w.si);
    return a;
}

/* The byte at a linear address. */
static BYTE FAR *at(DWORD linear) {
    SetSelectorBase(sel, linear & ~15L);
    SetSelectorLimit(sel, 0xFFFF);
    return MAKELP(sel, (WORD)(linear & 15));
}

/* Mark each page of a block, or count those that hold what they held and
   those of 0 from there on. */
static void mark(DWORD base, DWORD size, BYTE seed) {
    DWORD i;
    for (i = 0; i < size; i += 4096) {
        *at(base + i) = (BYTE)(seed + i / 4096);
        *at(base + i + 4095) = (BYTE)(seed + i / 4096);
    }
}

static void look(DWORD base, DWORD size, DWORD kept, BYTE seed) {
    DWORD i;
    int same = 0, other = 0, zero = 0, full = 0, before = 0;
    for (i = 0; i < size; i += 4096) {
        if (seed && i >= kept && *at(base + i) == (BYTE)(seed + i / 4096) && *at(base + i + 4095) == (BYTE)(seed + i / 4096))
            before++;
        if (i < kept) {
            if (*at(base + i) == (BYTE)(seed + i / 4096) && *at(base + i + 4095) == (BYTE)(seed + i / 4096))
                same++;
            else
                other++;
        } else if (*at(base + i) == 0 && *at(base + i + 4095) == 0)
            zero++;
        else
            full++;
    }
    wsprintf(line + lstrlen(line), "; pages kept %d, changed %d, new of 0 %d, new not 0 %d, new with the mark of their place %d", same, other, zero, full, before);
}

static Reply make(DWORD size) {
    Reply a = call(0x0501, size, 0x12345678L);
    wsprintf(line, "0501 %lu bytes: CF %d", size, a.cf);
    if (a.cf)
        wsprintf(line + lstrlen(line), " AX %04X BX:CX %08lX SI:DI %08lX", a.ax, a.bxcx, a.sidi);
    else
        wsprintf(line + lstrlen(line), " AX %04X, address on a page %d, handle is the address %d", a.ax,
                 (a.bxcx & 4095) == 0, a.sidi == a.bxcx);
    put();
    now = size;
    return a;
}

/* Resize `b` of `now` bytes, whose pages are marked, to `size`. A `seed`
   of 0 is for a block that isn't there, which Windows 98 SE faults on. */
static Reply resize(LPCSTR what, Reply b, DWORD size, BYTE seed) {
    Reply a = call(0x0503, size, b.sidi);
    DWORD old = now, oldup = (old + 4095) & ~4095L, up = (size + 4095) & ~4095L;
    wsprintf(line, "0503 %s, %lu to %lu: CF %d AX %04X", what, old, size, a.cf, a.ax);
    if (a.cf) {
        wsprintf(line + lstrlen(line), ", BX:CX as given %d, SI:DI as given %d, still there:", a.bxcx == size,
                 a.sidi == b.sidi);
        if (seed)
            look(b.bxcx, oldup, oldup, seed);
        put();
        return b;
    }
    wsprintf(line + lstrlen(line), ", same address %d, same handle %d, handle is the address %d", a.bxcx == b.bxcx,
             a.sidi == b.sidi, a.sidi == a.bxcx);
    look(a.bxcx, up, oldup < up ? oldup : up, seed);
    put();
    now = size;
    return a;
}

static void release(LPCSTR what, DWORD handle) {
    Reply a = call(0x0502, 0, handle);
    wsprintf(line, "0502 %s: CF %d AX %04X, SI:DI as given %d", what, a.cf, a.ax, a.sidi == handle);
    put();
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    Reply a, b, c;
    DWORD first, size;
    int i, moved;
    _lclose(_lcreat(LOG, 0));
    sel = AllocSelector(HIWORD((LPVOID)line));

    a = call(0x0400, 0, 0);
    wsprintf(line, "0400: CF %d, version %04X", a.cf, a.ax);
    put();
    a = call(0x0006, 0x00030000L, 0);
    wsprintf(line, "0006 of the selector 3: CF %d AX %04X", a.cf, a.ax);
    put();
    a = make(0);
    a = make(1);
    if (!a.cf) release("of it", a.sidi);
    a = make(4 * KB);
    look(a.bxcx, 4 * KB, 0, 0);
    put();
    mark(a.bxcx, 4 * KB, 0x41);
    a = resize("within its page", a, 100, 0x41);
    a = resize("back", a, 4 * KB, 0x41);
    a = resize("a page more", a, 4097, 0x41);
    mark(a.bxcx, (now + 4095) & ~4095L, 0x41);
    a = resize("to the same size", a, 8 * KB, 0x41);
    a = resize("to 0", a, 0, 0x41);
    a = resize("far too large", a, 0x7FFF0000L, 0x41);
    a = resize("beyond 4 GB", a, 0xFFFFFFFFL, 0x41);
    a = resize("ten times", a, 80 * KB, 0x41);
    mark(a.bxcx, (now + 4095) & ~4095L, 0x41);
    a = resize("smaller", a, 20 * KB, 0x41);
    a = resize("larger again", a, 80 * KB, 0x41);
    release("of it", a.sidi);
    release("again", a.sidi);
    a = resize("of what was freed", a, 8 * KB, 0);

    /* Blocks side by side, so that one has another after it. */
    a = make(128 * KB);
    b = make(128 * KB);
    c = make(128 * KB);
    wsprintf(line, "three of 128 KB: the second %ld KB after the first, the third %ld KB after the second",
             (LONG)(b.bxcx - a.bxcx) / 1024, (LONG)(c.bxcx - b.bxcx) / 1024);
    put();
    mark(a.bxcx, 128 * KB, 1);
    mark(b.bxcx, 128 * KB, 2);
    mark(c.bxcx, 128 * KB, 3);
    first = b.sidi;
    now = 128 * KB;
    b = resize("between two others", b, 164 * KB, 2);
    if (b.sidi != first) {
        release("of the handle before the resize", first);
        wsprintf(line, "0503 with it: CF %d", (c = call(0x0503, 4 * KB, first)).cf);
        put();
    }
    line[0] = 0;
    look(a.bxcx, 128 * KB, 128 * KB, 1);
    put();
    a = make(4 * KB);
    release("of the second", b.sidi);

    /* A heap that grows as Watcom's does. */
    b = make(128 * KB);
    mark(b.bxcx, 128 * KB, 9);
    moved = 0;
    size = 128 * KB;
    for (i = 0; i < 12; i++) {
        c = call(0x0503, size + 64 * KB, b.sidi);
        if (c.cf) break;
        if (c.bxcx != b.bxcx) moved++;
        size += 64 * KB;
        b = c;
    }
    wsprintf(line, "grown by 64 KB %d times, moved %d times", i, moved);
    look(b.bxcx, size, 128 * KB, 9);
    put();
    mark(b.bxcx, size, 9);
    now = size;
    b = resize("to 6 MB", b, 6144 * KB, 9);
    release("of it", b.sidi);
    a.sidi = 0x12345678L;
    release("of no handle", a.sidi);
    a.sidi = 0;
    release("of 0", a.sidi);
    c = call(0x0503, 8 * KB, 0x12345678L);
    wsprintf(line, "0503 of no handle: CF %d AX %04X BX:CX %08lX SI:DI %08lX", c.cf, c.ax, c.bxcx, c.sidi);
    put();
    FreeSelector(sel);
    lstrcpy(line, "done");
    put();
    return 0;
}

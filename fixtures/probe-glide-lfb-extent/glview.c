/* GLVIEW.EXE: how much of a Voodoo3's or Banshee's memory the pointer of
   3dfx's grLfbLock reaches, and where writes behind the locked buffer
   land. For Glide 2 and 3, 640x480 and 800x600, with and without an
   auxiliary buffer: the first page behind the pointer that can't be read
   or written, and marks written at the first row, the last row and
   the rows behind it. Then the aperture is searched for the marks, and for
   those of two textures. Then where the buffers are after each swap, and
   marks through the other kinds of lock. Writes C:\GLVIEW.TXT. For Windows
   98, which lets a program use ports. */
#include <windows.h>
#include <setjmp.h>

typedef void(__stdcall *V0)(void);
typedef int(__stdcall *I1)(DWORD);
typedef DWORD(__stdcall *D1)(DWORD);
typedef DWORD(__stdcall *OPEN)(DWORD, int, int, int, int, int, int);
typedef int(__stdcall *LOCK)(DWORD, DWORD, DWORD, DWORD, DWORD, void *);
typedef int(__stdcall *UNLOCK)(DWORD, DWORD);

typedef struct {
    DWORD size;
    BYTE *ptr;
    DWORD stride, mode, origin;
} INFO;

#define MB (1024u * 1024u)
#define MEMORY (16 * MB)
#define PAGE 4096u

static HANDLE out;
static DWORD io, bar1;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(out, line, n, &w, 0);
    FlushFileBuffers(out);
}

static void outd(WORD port, DWORD v) { __asm__ volatile("outl %0,%1" : : "a"(v), "Nd"(port)); }
static DWORD ind(WORD port)
{
    DWORD v;
    __asm__ volatile("inl %1,%0" : "=a"(v) : "Nd"(port));
    return v;
}
static DWORD pci(DWORD bus, DWORD dev, DWORD reg)
{
    outd(0xCF8, 0x80000000u | bus << 16 | dev << 11 | reg);
    return ind(0xCFC);
}

static void find_card(void)
{
    DWORD bus, dev, id;
    for (bus = 0; bus < 3; bus++)
        for (dev = 0; dev < 32; dev++) {
            id = pci(bus, dev, 0);
            if ((id & 0xFFFF) == 0x121A) {
                bar1 = pci(bus, dev, 0x14) & ~0xFu;
                io = pci(bus, dev, 0x18) & 0xFF00;
                put("card %04X:%04X, BAR1 %08X, I/O %04X\r\n", id & 0xFFFF, id >> 16, bar1, io);
                return;
            }
        }
    put("no 3dfx card\r\n");
}

/* The first page from p's on that can't be read (or written), within
   64 MB, as bytes from p. */
static DWORD reach(BYTE *p, int write)
{
    BYTE *q = (BYTE *)((DWORD)p & ~(PAGE - 1));
    while (q < p + 64 * MB && !(write ? IsBadWritePtr(q, 4) : IsBadReadPtr(q, 4)))
        q += PAGE;
    return q - p;
}

#define MARKS 64
static struct {
    DWORD value;
    int buffer, row, col;
    const char *how; /* the lock's kind, or 0 for a plain one */
} mark[MARKS];
static int marks;
static DWORD next_value = 0x5A3C0101;

static void write_mark(INFO *f, int buffer, int row, int col)
{
    DWORD *at = (DWORD *)(f->ptr + row * f->stride + col * 2);
    if (IsBadWritePtr(at, 4)) {
        put("    row %d column %d: can't be written\r\n", row, col);
        return;
    }
    next_value = next_value * 69069u + 12345u;
    *at = next_value;
    mark[marks].value = next_value;
    mark[marks].buffer = buffer;
    mark[marks].row = row;
    mark[marks].col = col;
    mark[marks].how = 0;
    marks++;
    if (*at != next_value)
        put("    row %d column %d reads back %08X, not %08X\r\n", row, col, *at, next_value);
}

/* Say where each mark is, in the aperture as the driver left it: in the
   linear part by the address in the card's memory, and in the tiled part by
   row and column from the part's start, `rows` rows of `width` pixels. */
static void search(BYTE *base, DWORD tiled, DWORD stride, int rows, int width)
{
    static char line[MARKS][160];
    static int times[MARKS];
    DWORD at, v;
    int i, row, col;
    ZeroMemory(times, sizeof(times));
    ZeroMemory(line, sizeof(line));
    for (at = 0; at < tiled; at += 4) {
        v = *(volatile DWORD *)(base + at);
        if (!v)
            continue;
        for (i = 0; i < marks; i++)
            if (v == mark[i].value && times[i]++ < 3)
                wsprintfA(line[i] + lstrlenA(line[i]), ", address %06X", at);
    }
    for (row = 0; row < rows; row++)
        for (col = 0; col < width; col += 2) {
            v = *(volatile DWORD *)(base + tiled + row * stride + col * 2);
            if (!v)
                continue;
            for (i = 0; i < marks; i++)
                if (v == mark[i].value && times[i]++ < 3)
                    wsprintfA(line[i] + lstrlenA(line[i]), ", tiled row %d column %d", row, col);
        }
    for (i = 0; i < marks; i++)
        if (mark[i].buffer < 0)
            put("    texture %d at %06X%s\r\n", -mark[i].buffer - 1, mark[i].row,
                times[i] ? line[i] : ", not found");
        else
            put("    written to buffer %d%s row %d column %d%s\r\n", mark[i].buffer,
                mark[i].how ? mark[i].how : "", mark[i].row, mark[i].col,
                times[i] ? line[i] : ", not found");
}

/* Download a 256x256 texture to `start` of unit `tmu`, whose first and
   last dwords are marks. */
static void texture(FARPROC down, int three, int tmu, DWORD start)
{
    static DWORD data[256 * 128];
    DWORD info[5];
    int i;
    info[0] = info[1] = three ? 8 : 0;
    info[2] = three ? 0 : 3;
    info[3] = 0xA;
    info[4] = (DWORD)data;
    for (i = 0; i < 2; i++) {
        next_value = next_value * 69069u + 12345u;
        data[i ? 256 * 128 - 1 : 0] = next_value;
        mark[marks].value = next_value;
        mark[marks].buffer = -1 - tmu;
        mark[marks++].row = start + (i ? 0x1FFFC : 0);
    }
    ((int(__stdcall *)(DWORD, DWORD, DWORD, void *))down)(tmu, start, 3, info);
}

static const char *const lib2[] = {"_grGlideInit@0", "_grSstSelect@4", "_grSstWinOpen@28",
    "_grLfbLock@24", "_grLfbUnlock@8", "_grSstWinClose@0", "_grGlideShutdown@0",
    "_grTexMinAddress@4", "_grTexMaxAddress@4", "_grTexDownloadMipMap@16"};
static const char *const lib3[] = {"_grGlideInit@0", "_grSstSelect@4", "_grSstWinOpen@28",
    "_grLfbLock@24", "_grLfbUnlock@8", "_grSstWinClose@4", "_grGlideShutdown@0",
    "_grTexMinAddress@4", "_grTexMaxAddress@4", "_grTexDownloadMipMap@16"};

static HWND win;

/* Where the card's window is mapped, and its tiled part in it. */
static BYTE *window;

static void mode(FARPROC *g, int three, int res, int w, int h, int colors, int aux)
{
    static const int past[] = {0, 1, 31, 32, 119, 200};
    INFO f;
    BYTE *base = 0, *buffer_at[3];
    int b, i, ok;
    DWORD opened, tiled, stride = 0;
    ((I1)g[1])(0);
    opened = ((OPEN)g[2])((DWORD)win, res, 0, 0, 0, colors, aux);
    put("Glide %d, %dx%d, %d color, %d auxiliary: opened %d\r\n", three ? 3 : 2, w, h, colors, aux,
        opened != 0);
    if (!opened)
        return;
    put("  lfbMemoryConfig %08X, textures %06X to %06X, %06X to %06X\r\n",
        ind(io + 0x0C), ((D1)g[7])(0), ((D1)g[8])(0), ((D1)g[7])(1),
        ((D1)g[8])(1));
    marks = 0;
    for (b = 0; b < 2 + aux; b++) {
        ZeroMemory(&f, sizeof(f));
        f.size = sizeof(f);
        ok = ((LOCK)g[3])(0, b, 0xFF, 0, 0, &f);
        put("  read lock of buffer %d: %d, pointer %08X, stride %X\r\n", b, ok, (DWORD)f.ptr,
            f.stride);
        if (ok) {
            put("    readable up to +%X\r\n", reach(f.ptr, 0));
            ((UNLOCK)g[4])(0, b);
            buffer_at[b] = f.ptr;
            stride = f.stride;
            if (!base || f.ptr < base)
                base = f.ptr;
        }
        ZeroMemory(&f, sizeof(f));
        f.size = sizeof(f);
        ok = ((LOCK)g[3])(1, b, b == 2 ? 0xF : 0, 0, 0, &f);
        put("  write lock of buffer %d: %d, pointer %08X, stride %X\r\n", b, ok, (DWORD)f.ptr,
            f.stride);
        if (!ok)
            continue;
        put("    readable up to +%X, writable up to +%X\r\n", reach(f.ptr, 0), reach(f.ptr, 1));
        write_mark(&f, b, 0, 0);
        write_mark(&f, b, 0, w + 60);
        write_mark(&f, b, h - 1, 0);
        for (i = 0; i < 6; i++)
            write_mark(&f, b, h + past[i], 0);
        ((UNLOCK)g[4])(1, b);
    }
    /* The tiled part starts at the page in lfbMemoryConfig's low 13 bits,
       where the lowest buffer is. */
    tiled = (ind(io + 0x0C) & 0x1FFF) << 12;
    /* The window stays where it is. With three colour buffers the lowest may
       be the one that can't be locked, so the first display, of two, tells. */
    if (!window)
        window = base - tiled;
    base = window;
    put("  the aperture starts at %08X, tiled from +%X, readable up to +%X\r\n", (DWORD)base, tiled,
        (DWORD)(buffer_at[0] + reach(buffer_at[0], 0) - base));
    for (b = 0; b < 2 + aux; b++)
        put("  buffer %d is at +%X, tiled row %d column %d\r\n", b, (DWORD)(buffer_at[b] - base),
            (DWORD)(buffer_at[b] - base - tiled) / stride,
            (DWORD)(buffer_at[b] - base - tiled) % stride / 2);
    texture(g[9], three, 0, ((D1)g[7])(0));
    texture(g[9], three, 0, (((D1)g[8])(0) & ~0xFFFFu) - 0x20000);
    Sleep(200);
    /* No further than the window's 32 MB. */
    i = (0x2000000 - tiled) / stride;
    search(base, tiled, stride, i < 4 * h + 200 ? i : 4 * h + 200, (w + 63) & ~63);
    /* The 3D engine's own linear frame buffer: other formats, and through
       the pixel pipeline. */
    for (i = 0; i < 2; i++) {
        ZeroMemory(&f, sizeof(f));
        f.size = sizeof(f);
        ok = ((LOCK)g[3])(1, 1, i ? 5 : 0, 0, !i, &f);
        put("  write lock of buffer 1, %s: %d, pointer %08X, stride %X\r\n",
            i ? "8888" : "565 through the pipeline", ok, (DWORD)f.ptr, f.stride);
        if (ok) {
            put("    readable up to +%X\r\n", reach(f.ptr, 0));
            ((UNLOCK)g[4])(1, 1);
        }
    }
    if (three)
        ((I1)g[5])(opened);
    else
        ((V0)g[5])();
    Sleep(500);
}

/* Two pixels of full and empty channels, which no conversion or dithering
   changes: as 565, and as 8888. */
static const WORD plain565[] = {0xF800, 0x07E0, 0x001F, 0xFFE0, 0xF81F, 0x07FF};
static const DWORD plain8888[] = {0xFFFF0000, 0xFF00FF00, 0xFF0000FF,
                                  0xFFFFFF00, 0xFFFF00FF, 0xFF00FFFF};

/* Marks through another lock of the back buffer. */
static void other_lock(FARPROC *g, const char *how, int format, int origin, int pipe, int h,
                       int col, int *pair)
{
    const int rows[] = {0, 100, h, h + 120, 2100};
    INFO f;
    int i, a, b;
    ZeroMemory(&f, sizeof(f));
    f.size = sizeof(f);
    if (!((LOCK)g[3])(1, 1, format, origin, pipe, &f)) {
        put("  write lock%s: none\r\n", how);
        return;
    }
    put("  write lock%s: pointer window+%X, stride %X, writable up to +%X", how,
        (DWORD)(f.ptr - window), f.stride, reach(f.ptr, 1));
    /* The pointer is 16 MB behind the registers' start, and the 3D engine's
       registers are 2 MB behind it. */
    put(", lfbMode %08X\r\n", *(volatile DWORD *)(f.ptr - 16 * MB + 2 * MB + 0x114));
    for (i = 0; i < 5; i++) {
        BYTE *at = f.ptr + rows[i] * f.stride + col * (format ? 4 : 2);
        if (IsBadWritePtr(at, 8)) {
            put("    row %d: can't be written\r\n", rows[i]);
            continue;
        }
        a = *pair / 5;
        b = *pair % 5;
        b += b >= a;
        ++*pair;
        if (format) {
            ((volatile DWORD *)at)[0] = plain8888[a];
            ((volatile DWORD *)at)[1] = plain8888[b];
        } else
            *(volatile DWORD *)at = plain565[a] | (DWORD)plain565[b] << 16;
        mark[marks].value = plain565[a] | (DWORD)plain565[b] << 16;
        mark[marks].buffer = 1;
        mark[marks].row = rows[i];
        mark[marks].col = col;
        mark[marks++].how = how;
        /* Past the 3D engine's frame buffer the pixels stay as written. */
        if (format && rows[i] == 2100) {
            mark[marks] = mark[marks - 1];
            mark[marks].value = plain8888[a];
            mark[marks++].how = " (8888, raw)";
        }
    }
    ((UNLOCK)g[4])(1, 1);
}

/* Where each buffer is, at first and after each of four swaps. Then marks
   in the last row, at the picture's end and right of it, and marks through the locks that go
   another way than the plain one. */
static void order(FARPROC *g, HMODULE m, int three, int w, int h, int colors, int aux)
{
    typedef void(__stdcall * SWAP)(int);
    SWAP swap = (SWAP)GetProcAddress(m, "_grBufferSwap@4");
    INFO f;
    BYTE *at[3], *low;
    DWORD opened, tiled, stride = 0;
    int i, b, row, col, rows, pair = 0;
    ((I1)g[1])(0);
    opened = ((OPEN)g[2])((DWORD)win, 7, 0, 0, 0, colors, aux);
    put("Glide %d, %dx%d, %d color, %d auxiliary, order: opened %d\r\n", three ? 3 : 2, w, h,
        colors, aux, opened != 0);
    if (!opened)
        return;
    tiled = (ind(io + 0x0C) & 0x1FFF) << 12;
    for (i = 0; i < 5; i++) {
        put("  after %d swaps:", i);
        for (b = 0; b < 2 + aux; b++) {
            ZeroMemory(&f, sizeof(f));
            f.size = sizeof(f);
            at[b] = 0;
            if (((LOCK)g[3])(0, b, 0xFF, 0, 0, &f)) {
                at[b] = f.ptr;
                stride = f.stride;
                ((UNLOCK)g[4])(0, b);
                put(" buffer %d tiled row %d column %d;", b,
                    (DWORD)(at[b] - window - tiled) / stride,
                    (DWORD)(at[b] - window - tiled) % stride / 2);
            } else
                put(" buffer %d can't be locked;", b);
        }
        put("\r\n");
        if (i < 4) {
            swap(1);
            Sleep(200);
        }
    }
    if (three) {
        typedef DWORD(__stdcall * GET)(DWORD, DWORD, DWORD *);
        GET get = (GET)GetProcAddress(m, "_grGet@12");
        static const struct { DWORD name; const char *text; } what[] = {
            {0x0C, "FB"}, {0x0D, "TMU"}, {0x0E, "UMA"}};
        for (i = 0; i < 3; i++) {
            DWORD v[4] = {0, 0, 0, 0}, n = get(what[i].name, 4, v);
            put("  grGet(GR_MEMORY_%s): %d bytes, %X\r\n", what[i].text, n, v[0]);
        }
    } else {
        typedef DWORD(__stdcall * ALLOC)(DWORD, DWORD, int, int, DWORD, DWORD, DWORD, DWORD, DWORD,
                                         DWORD, DWORD, DWORD, DWORD, float, DWORD);
        D1 avail = (D1)GetProcAddress(m, "_guTexMemQueryAvail@4");
        ALLOC alloc = (ALLOC)GetProcAddress(m, "_guTexAllocateMemory@60");
        for (b = 0; b < 2; b++) {
            put("  unit %d: guTexMemQueryAvail %X", b, avail(b));
            for (i = 0; i < 200; i++)
                if (alloc(b, 3, 256, 256, 0xA, 0, 0, 0, 3, 0, 0, 0, 0, 0.0f, 0) == 0xFFFFFFFF)
                    break;
            put(", then %d textures of 128 KB fit and %X is left\r\n", i, avail(b));
        }
        ((V0)GetProcAddress(m, "_guTexMemReset@0"))();
    }
    /* Empty the buffers and what follows, so that only marks are found. */
    low = at[0] < at[1] ? at[0] : at[1];
    for (row = 0; row < 4 * h; row++)
        for (col = 0; col < ((w + 63) & ~63); col += 2)
            *(volatile DWORD *)(low + row * stride + col * 2) = 0;
    marks = 0;
    for (b = 0; b < 2 + aux; b++) {
        if (!at[b])
            continue;
        ZeroMemory(&f, sizeof(f));
        f.ptr = at[b];
        f.stride = stride;
        write_mark(&f, b, h - 1, w - 2);
        write_mark(&f, b, h - 1, w + 60);
    }
    other_lock(g, " (565, lower left)", 0, 1, 0, h, 0, &pair);
    other_lock(g, " (8888)", 5, 0, 0, h, 8, &pair);
    other_lock(g, " (565, pipeline)", 0, 0, 1, h, 16, &pair);
    Sleep(200);
    rows = (0x2000000 - tiled) / stride;
    search(window, tiled, stride, rows < 4 * h + 200 ? rows : 4 * h + 200, (w + 63) & ~63);
    if (three)
        ((I1)g[5])(opened);
    else
        ((V0)g[5])();
    Sleep(500);
}

/* A call that may fault: what grTexMaxAddress says with no display open. */
static jmp_buf back;
static void again(void) { longjmp(back, 1); }
static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    put(" faults at %08X\r\n", e->ContextRecord->Eip);
    e->ContextRecord->Eip = (DWORD)again;
    e->ContextRecord->Esp = (e->ContextRecord->Esp & ~15u) - 4;
    return EXCEPTION_CONTINUE_EXECUTION;
}
static void closed(FARPROC *g, HMODULE m, int three, const char *when)
{
    typedef DWORD(__stdcall * GET)(DWORD, DWORD, DWORD *);
    static int i;
    for (i = 0; i < 2; i++) {
        put("Glide %d, %s: grTexMaxAddress(%d)", three ? 3 : 2, when, i);
        if (!setjmp(back))
            put(" %X\r\n", ((D1)g[8])(i));
    }
    for (i = 0x0C; three && i < 0x0F; i++) {
        DWORD v = 0xEEEEEEEE, n;
        put("Glide 3, %s: grGet(%02X)", when, i);
        if (!setjmp(back)) {
            n = ((GET)GetProcAddress(m, "_grGet@12"))(i, 4, &v);
            put(" %d bytes, %X\r\n", n, v);
        }
    }
}

/* Where each buffer is, in pages of 4 KB from the lowest one: a page is 32
   rows of 128 bytes in the tiled window. */
static void places(FARPROC *g, int aux)
{
    DWORD at[3], low = 0xFFFFFFFF, tiles = (ind(io + 0x0C) >> 16) & 0x7F;
    DWORD stride = 0, d;
    int b;
    INFO f;
    for (b = 0; b < 2 + aux; b++) {
        ZeroMemory(&f, sizeof(f));
        f.size = sizeof(f);
        at[b] = 0;
        if (((LOCK)g[3])(0, b, 0xFF, 0, 0, &f)) {
            at[b] = (DWORD)f.ptr;
            stride = f.stride;
            ((UNLOCK)g[4])(0, b);
        }
        if (at[b] && at[b] < low)
            low = at[b];
    }
    put(", pages");
    for (b = 0; b < 2 + aux; b++) {
        d = at[b] - low;
        if (at[b])
            put(" %X", d / stride / 32 * tiles + d % stride / 128);
        else
            put(" none");
    }
}

/* What texture memory each display leaves: lfbMemoryConfig and the texture
   addresses of both units. */
static void memory(FARPROC *g, int three)
{
    static const int size[][3] = {{1, 320, 240}, {3, 512, 384}, {6, 640, 400}, {7, 640, 480},
                                  {8, 800, 600}, {9, 960, 720}, {12, 1024, 768},
                                  {13, 1280, 1024}, {14, 1600, 1200}};
    int i, colors, aux;
    DWORD opened;
    put("Glide %d, desktop %dx%d\r\n", three ? 3 : 2, GetSystemMetrics(0), GetSystemMetrics(1));
    for (i = 0; i < 9; i++)
        for (colors = 2; colors < 4; colors++)
            for (aux = 0; aux < 2; aux++) {
                ((I1)g[1])(0);
                opened = ((OPEN)g[2])((DWORD)win, size[i][0], 0, 0, 0, colors, aux);
                put("  %dx%d, %d color, %d auxiliary: opened %d", size[i][1], size[i][2], colors,
                    aux, opened != 0);
                if (opened) {
                    put(", lfbMemoryConfig %08X, textures %06X to %06X, %06X to %06X",
                        ind(io + 0x0C), ((D1)g[7])(0), ((D1)g[8])(0), ((D1)g[7])(1),
                        ((D1)g[8])(1));
                    places(g, aux);
                    if (three)
                        ((I1)g[5])(opened);
                    else
                        ((V0)g[5])();
                }
                put("\r\n");
            }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static FARPROC g[10];
    static DEVMODEA d;
    int three, i;
    out = CreateFileA("C:\\GLVIEW.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    SetUnhandledExceptionFilter(fault);
    find_card();
    win = CreateWindowExA(0, "STATIC", "glview", WS_POPUP | WS_VISIBLE, 0, 0, 300, 200, 0, 0, inst,
                          0);
    SetForegroundWindow(win);
    for (three = 0; io && three < 2; three++) {
        HMODULE m = LoadLibraryA(three ? "glide3x.dll" : "glide2x.dll");
        for (i = 0; i < 10; i++)
            if (!(g[i] = GetProcAddress(m, (three ? lib3 : lib2)[i])))
                break;
        if (i < 10) {
            put("no %s\r\n", (three ? lib3 : lib2)[i]);
            continue;
        }
        ((V0)g[0])();
        ((I1)g[1])(0);
        closed(g, m, three, "before the first display");
        memory(g, three);
        ZeroMemory(&d, sizeof(d));
        d.dmSize = sizeof(d);
        d.dmPelsWidth = 1024;
        d.dmPelsHeight = 768;
        d.dmBitsPerPel = 16;
        d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        put("desktop change: %d\r\n", (int)ChangeDisplaySettingsA(&d, 0));
        memory(g, three);
        ChangeDisplaySettingsA(0, 0);
        /* Resolutions: 7 is 640x480, 8 is 800x600. */
        mode(g, three, 7, 640, 480, 2, 0);
        mode(g, three, 7, 640, 480, 2, 1);
        mode(g, three, 7, 640, 480, 3, 1);
        mode(g, three, 8, 800, 600, 2, 0);
        mode(g, three, 8, 800, 600, 2, 1);
        for (i = 0; i < 4; i++)
            order(g, m, three, 640, 480, 2 + i / 2, i % 2);
        ((I1)g[1])(0);
        closed(g, m, three, "after a display was closed");
        ((V0)g[6])();
        ((V0)g[0])();
        ((I1)g[1])(0);
        closed(g, m, three, "after a shutdown");
        ((V0)g[6])();
        FreeLibrary(m);
    }
    put("done\r\n");
    CloseHandle(out);
    return 0;
}

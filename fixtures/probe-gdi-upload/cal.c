/* Times GDI uploads of synthetic DIBs into a bitmap compatible with
   the screen, for the RLE8 timing model: SetDIBits of RLE8 streams that
   vary one property at a time (packet count, packet kind, coverage,
   colour table, the DC's palette, the colour usage, the scan range, the
   bitmap's size), and the calls that convert the same data another way
   (CreateDIBitmap, uncompressed and RLE4 SetDIBits, SetDIBitsToDevice,
   StretchDIBits). Each case runs twice, as many calls as fill about
   half a second, after the system has settled. Built for Win16 and
   Win32 from this one source. */
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>

#ifdef _WIN32
#define HUGEP
#define ALLOC_FLAGS GMEM_FIXED
#else
#define HUGEP __huge
#define ALLOC_FLAGS GMEM_MOVEABLE
#endif

typedef BYTE HUGEP *HPB;

#define W 416
#define H 158
#define TARGET_MS 500
#define SETTLE_MS 30000L
#define MAX_STREAM 270000L

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;
static HPB bits;
static HFILE log_file;
static HWND window;
static HPALETTE game_palette, other_palette;
/* Whether a call may flip the first run's colour (byte 1 of the
   stream), so that no two calls in a row upload the same picture. */
static int toggle = 1;
#ifdef TABLES
/* The DIB section's table: its entries (0 for none), and how it goes
   with the DIB's: another, the same colours in the same places, those
   with one other, or in the opposite order. */
enum { OTHER, SAME, ONE_OFF, REVERSED };
static unsigned section_used, dib_used;
static int section_alike;
#endif

/* Win16 closes the log after each line, so that it keeps what came
   before a call that ends the program. */
static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
#ifndef _WIN32
    _lclose(log_file);
    log_file = _lopen("C:\\CAL.LOG", OF_WRITE);
    _llseek(log_file, 0, 2);
#endif
}

/* The colour table: a ramp unlike the system palette, black at 0 and
   white at 1. */
static void make_table(unsigned used)
{
    unsigned i;
    for (i = 0; i < 256; ++i) {
        dib.colors[i].rgbRed = (BYTE)i;
        dib.colors[i].rgbGreen = (BYTE)(i ^ 0x31);
        dib.colors[i].rgbBlue = (BYTE)(255 - i);
        dib.colors[i].rgbReserved = 0;
    }
    memset(&dib.colors[0], 0, sizeof(RGBQUAD));
    dib.colors[1].rgbRed = dib.colors[1].rgbGreen = dib.colors[1].rgbBlue = 255;
    dib.header.biClrUsed = used == 256 ? 0 : used;
}

static void header(unsigned width, unsigned height, unsigned bpp, DWORD compression)
{
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = width;
    dib.header.biHeight = height;
    dib.header.biPlanes = 1;
    dib.header.biBitCount = bpp;
    dib.header.biCompression = compression;
    dib.header.biXPelsPerMeter = dib.header.biYPelsPerMeter = 0;
    dib.header.biClrImportant = 0;
}

/* Stream kinds for one RLE8 row of `width` pixels. */
enum {
    ENCODED,   /* `n` encoded runs that cover the row */
    LITERAL,   /* absolute packets of `n` pixels each (even, >= 3) */
    HALF_EOL,  /* one encoded run over the first half, then end of line */
    HALF_DELTA /* runs of a quarter, a delta over a quarter, a run, a delta */
};

static DWORD rle8(unsigned width, unsigned rows, unsigned height, int kind, unsigned n,
                  unsigned colors)
{
    HPB out = bits;
    unsigned row, part, left, take, k;
    for (row = 0; row < rows; ++row) {
        switch (kind) {
        case ENCODED:
            for (part = 0; part < n; ++part) {
                *out++ = (BYTE)(width / n + (part < width % n));
                *out++ = (BYTE)((row + part * 7) % colors);
            }
            break;
        case LITERAL:
            for (left = width; left; left -= take) {
                take = left < n ? left : n;
                if (take < 3) {
                    *out++ = (BYTE)take;
                    *out++ = (BYTE)(row % colors);
                    continue;
                }
                *out++ = 0;
                *out++ = (BYTE)take;
                for (k = 0; k < take; ++k)
                    *out++ = (BYTE)((row + k) % colors);
                if (take & 1)
                    *out++ = 0;
            }
            break;
        case HALF_EOL:
            *out++ = (BYTE)(width / 2);
            *out++ = (BYTE)(row % colors);
            break;
        case HALF_DELTA:
            for (part = 0; part < 2; ++part) {
                *out++ = (BYTE)(width / 4);
                *out++ = (BYTE)((row + part) % colors);
                if (part == 0) {
                    *out++ = 0;
                    *out++ = 2;
                    *out++ = (BYTE)(width / 4);
                    *out++ = 0;
                }
            }
            break;
        }
        *out++ = 0;
        *out++ = 0;
    }
    *out++ = 0;
    *out++ = 1;
    (void)height;
    return (DWORD)(out - bits);
}

/* RLE4: `n` encoded runs a row, each of two alternating colours. */
static DWORD rle4(unsigned width, unsigned height, unsigned n)
{
    HPB out = bits;
    unsigned row, part;
    for (row = 0; row < height; ++row) {
        for (part = 0; part < n; ++part) {
            *out++ = (BYTE)(width / n + (part < width % n));
            *out++ = (BYTE)(((row + part) & 15) << 4 | ((row + part + 3) & 15));
        }
        *out++ = 0;
        *out++ = 0;
    }
    *out++ = 0;
    *out++ = 1;
    return (DWORD)(out - bits);
}

#ifdef EXTRA
/* RLE4 rows of `kind`, as rle8 makes them: two colours to a byte, and
   an absolute packet's pixels packed two to a byte. */
static DWORD rle4k(unsigned width, unsigned rows, unsigned height, int kind, unsigned n)
{
    HPB out = bits;
    unsigned row, part, left, take, k;
    for (row = 0; row < rows; ++row) {
        switch (kind) {
        case ENCODED:
            for (part = 0; part < n; ++part) {
                *out++ = (BYTE)(width / n + (part < width % n));
                *out++ = (BYTE)(((row + part) & 15) << 4 | ((row + part + 3) & 15));
            }
            break;
        case LITERAL:
            for (left = width; left; left -= take) {
                take = left < n ? left : n;
                if (take < 3) {
                    *out++ = (BYTE)take;
                    *out++ = (BYTE)(row & 15) * 17;
                    continue;
                }
                *out++ = 0;
                *out++ = (BYTE)take;
                for (k = 0; k < (take + 1) / 2; ++k)
                    *out++ = (BYTE)(((row + 2 * k) & 15) << 4 | ((row + 2 * k + 1) & 15));
                if (((take + 1) / 2) & 1)
                    *out++ = 0;
            }
            break;
        }
        *out++ = 0;
        *out++ = 0;
    }
    *out++ = 0;
    *out++ = 1;
    (void)height;
    return (DWORD)(out - bits);
}
#endif

/* Uncompressed rows of `bpp` bits a pixel. */
static DWORD raw(unsigned width, unsigned height, unsigned bpp)
{
    DWORD stride = ((DWORD)width * bpp + 31) / 32 * 4, i, size = stride * height;
    for (i = 0; i < size; ++i)
        bits[i] = (BYTE)(i % 7 + (i / stride) % 3 + (i % 251));
    return size;
}

enum {
    SET,          /* SetDIBits into the bitmap */
    CREATE_INIT,  /* CreateDIBitmap(CBM_INIT), then DeleteObject */
    CREATE_EMPTY, /* CreateDIBitmap without CBM_INIT, then DeleteObject */
    TO_DEVICE,    /* SetDIBitsToDevice into a memory DC holding the bitmap */
    STRETCH,      /* StretchDIBits 1:1 into that memory DC */
    TO_WINDOW,    /* SetDIBitsToDevice into the window's DC */
    STRETCH_WINDOW /* StretchDIBits 1:1 into the window's DC */
};

struct run {
    int call;
    HDC dc;          /* the DC SetDIBits and CreateDIBitmap are given */
    UINT usage;
    UINT start, lines;
    unsigned bw, bh; /* the bitmap's size */
    int vary_table;  /* change one colour table entry before each call */
    HBITMAP second;  /* unless 0, each call is followed by a SetDIBits of the
                        same picture, with another colour table, into it */
    int target;      /* 0: compatible bitmap; 1: CreateBitmap of `tbpp`
                        bits a pixel; 2: a DIB section of `tbpp` */
    unsigned tbpp;
};

static int one(const struct run *r, HDC memory, HBITMAP image, unsigned i)
{
    HBITMAP made;
    int result = 0;
    if (r->vary_table && r->usage == DIB_RGB_COLORS)
        dib.colors[dib.header.biClrUsed ? dib.header.biClrUsed - 1 : 200].rgbGreen = (BYTE)i;
    if (toggle && dib.header.biCompression == BI_RLE8)
        bits[1] = (BYTE)(bits[1] ^ 1);
    switch (r->call) {
    case SET:
        result = SetDIBits(r->dc, image, r->start, r->lines, (void HUGEP *)bits,
                           (BITMAPINFO FAR *)&dib, r->usage);
        if (r->second) {
            dib.colors[100].rgbGreen ^= 0x40;
            SetDIBits(r->dc, r->second, r->start, r->lines, (void HUGEP *)bits,
                      (BITMAPINFO FAR *)&dib, r->usage);
            dib.colors[100].rgbGreen ^= 0x40;
        }
        break;
    case CREATE_INIT:
    case CREATE_EMPTY:
        made = CreateDIBitmap(r->dc, &dib.header, r->call == CREATE_INIT ? CBM_INIT : 0,
                              (void HUGEP *)bits, (BITMAPINFO FAR *)&dib, r->usage);
        result = made != 0;
        if (made)
            DeleteObject(made);
        break;
    case TO_DEVICE:
        result = SetDIBitsToDevice(memory, 0, 0, (UINT)dib.header.biWidth,
                                   (UINT)dib.header.biHeight, 0, 0, r->start, r->lines,
                                   (void HUGEP *)bits, (BITMAPINFO FAR *)&dib, r->usage);
        break;
    case TO_WINDOW:
        result = SetDIBitsToDevice(r->dc, 0, 0, (UINT)dib.header.biWidth,
                                   (UINT)dib.header.biHeight, 0, 0, r->start, r->lines,
                                   (void HUGEP *)bits, (BITMAPINFO FAR *)&dib, r->usage);
        break;
    case STRETCH_WINDOW:
        result = StretchDIBits(r->dc, 0, 0, (int)dib.header.biWidth,
                               (int)dib.header.biHeight, 0, 0, (int)dib.header.biWidth,
                               (int)dib.header.biHeight, (void HUGEP *)bits,
                               (BITMAPINFO FAR *)&dib, r->usage, SRCCOPY);
        break;
    case STRETCH:
        result = StretchDIBits(memory, 0, 0, (int)dib.header.biWidth,
                               (int)dib.header.biHeight, 0, 0, (int)dib.header.biWidth,
                               (int)dib.header.biHeight, (void HUGEP *)bits,
                               (BITMAPINFO FAR *)&dib, r->usage, SRCCOPY);
        break;
    }
    return result;
}

static void pump(void)
{
    MSG msg;
    while (PeekMessage(&msg, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
}

static void timed(const char *name, const struct run *r)
{
    HDC memory;
    HBITMAP image, old = 0;
    DWORD start, elapsed;
    unsigned long calls;
    unsigned rep;
    int result = 0;
    char line[200];
    COLORREF pixel = 0;

    switch (r->target) {
    case 1:
        image = CreateBitmap(r->bw, r->bh, 1, r->tbpp, NULL);
        break;
    case 2: {
        static struct {
            BITMAPINFOHEADER header;
            RGBQUAD colors[256];
        } section;
        void FAR *pixels;
        unsigned k;
        memset(&section, 0, sizeof(section));
        section.header.biSize = sizeof(section.header);
        section.header.biWidth = r->bw;
        section.header.biHeight = r->bh;
        section.header.biPlanes = 1;
        section.header.biBitCount = (WORD)r->tbpp;
        for (k = 0; k < 256; ++k) {
            section.colors[k].rgbRed = (BYTE)k;
            section.colors[k].rgbGreen = (BYTE)(255 - k);
            section.colors[k].rgbBlue = (BYTE)(k * 5);
        }
#ifdef TABLES
        section.header.biClrUsed = section_used;
        for (k = 0; section_alike != OTHER && k < section_used; ++k) {
            unsigned from = section_alike == REVERSED ? section_used - 1 - k : k;
            /* Past the DIB's table, the section's own colours stay. */
            if (from < dib_used)
                section.colors[k] = dib.colors[from];
        }
        if (section_alike == ONE_OFF)
            section.colors[section_used / 2].rgbGreen ^= 0x40;
#endif
#ifdef _WIN32
        image = CreateDIBSection(r->dc, (BITMAPINFO *)&section, DIB_RGB_COLORS, &pixels, NULL, 0);
#else
        {
            /* Windows 95's GDI has it, Windows 3.1's import library not. */
            typedef HBITMAP(FAR PASCAL * MAKE)(HDC, BITMAPINFO FAR *, UINT, void FAR *FAR *,
                                               DWORD, DWORD);
            MAKE make = (MAKE)GetProcAddress(GetModuleHandle("GDI"), "CreateDIBSection");
            image = make ? make(r->dc, (BITMAPINFO FAR *)&section, DIB_RGB_COLORS,
                                (void FAR *FAR *)&pixels, 0, 0)
                         : 0;
        }
#endif
        break;
    }
    default:
        image = CreateCompatibleBitmap(r->dc, r->bw, r->bh);
        break;
    }
    memory = CreateCompatibleDC(r->dc);
    if (!image || !memory) {
        sprintf(line, "%s failed to make its bitmap\r\n", name);
        say(line);
        return;
    }
    if (r->call == TO_DEVICE || r->call == STRETCH)
        old = SelectObject(memory, image);
    one(r, memory, image, 0);
    for (rep = 0; rep < 2; ++rep) {
        pump();
        calls = 0;
        start = timeGetTime();
        do {
            unsigned k;
            for (k = 0; k < 4; ++k)
                result = one(r, memory, image, (unsigned)calls++);
            elapsed = timeGetTime() - start;
        } while (elapsed < TARGET_MS && calls < 20000L);
        if (r->call != TO_DEVICE && r->call != STRETCH) {
            old = SelectObject(memory, image);
            pixel = GetPixel(memory, 0, r->bh - 1);
            SelectObject(memory, old);
            old = 0;
        } else {
            pixel = GetPixel(memory, 0, r->bh - 1);
        }
        sprintf(line, "%s rep=%u calls=%lu ms=%lu ns_per_call=%lu returned=%d pixel=%08lx\r\n",
                name, rep, calls, elapsed,
                elapsed * 1000000UL / calls, result, pixel);
        say(line);
    }
    if (old)
        SelectObject(memory, old);
    DeleteDC(memory);
    DeleteObject(image);
}

static struct run base(HDC dc)
{
    struct run r;
    r.call = SET;
    r.dc = dc;
    r.usage = DIB_RGB_COLORS;
    r.start = 0;
    r.lines = H;
    r.bw = W;
    r.bh = H;
    r.vary_table = 0;
    r.second = 0;
    r.target = 0;
    r.tbpp = 0;
    return r;
}

static void encoded(HDC dc, const char *name, unsigned width, unsigned height, unsigned n)
{
    struct run r = base(dc);
    make_table(256);
    header(width, height, 8, BI_RLE8);
    dib.header.biSizeImage = rle8(width, height, height, ENCODED, n, 256);
    r.lines = height;
    r.bw = width;
    r.bh = height;
    timed(name, &r);
}

/* A game-like loop, to compare machines in the terms of rust-dos's
   cycles (instructions a ms): 16.16 fixed-point vertices turned by a
   sine table, a perspective divide, a store, and a float multiply every
   8 vertices (Win32 only: Open Watcom 2.0's beta makes a Win16 program
   that uses floating point import WIN87EM, and neither Windows 98 SE
   nor Windows for Workgroups 3.11 starts it). Passes a ms, each of 64
   vertices. */
static volatile long sink;
#ifdef _WIN32
static volatile float fsink;
#endif
static long sines[256];
static long out_xy[128];
static void bench(void)
{
    long x, y, z, rx, rz, sx;
    unsigned k, a = 0;
    unsigned long passes = 0;
#ifdef _WIN32
    float f = 1.0f;
#endif
    DWORD start, elapsed;
    char line[100];
    for (k = 0; k < 256; ++k)
        sines[k] = (long)((k < 128 ? (long)k * (128 - k) : -(long)(k - 128) * (256 - k)) * 16L);
    start = timeGetTime();
    do {
        for (k = 0; k < 64; ++k) {
            x = (long)k << 12;
            y = (long)(k * 3) << 10;
            z = 0x40000L + ((long)k << 11);
            rx = x + (sines[(a + k) & 255] >> 4);
            rz = z + (sines[(a + k + 64) & 255] >> 4);
            sx = rx / ((rz >> 8) | 1);
            out_xy[(k * 2) & 127] = sx;
            out_xy[(k * 2 + 1) & 127] = y / ((rz >> 8) | 1);
#ifdef _WIN32
            if ((k & 7) == 0)
                f *= 1.0001f;
#endif
        }
        ++a;
        ++passes;
        elapsed = timeGetTime() - start;
    } while (elapsed < 2000);
    sink = out_xy[a & 127];
#ifdef _WIN32
    fsink = f;
#endif
    sprintf(line, "bench passes=%lu ms=%lu\r\n", passes, elapsed);
    say(line);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProc(w, m, wp, lp);
}

#if defined(WIN31_GAPS) || defined(WIN31_MORE)
/* Making a bitmap and deleting it, for half a second, twice: with
   `kind` 0 CreateCompatibleBitmap on `dc`, 1 CreateDIBitmap without
   CBM_INIT of the DIB in `dib` (its header's size), 2
   CreateCompatibleBitmap and SetDIBits of the DIB, as NFL Football
   does each frame, 3 CreateBitmap of 1 bit a pixel. */
static void timed_make(const char *name, HDC dc, unsigned w, unsigned h, int kind)
{
    DWORD start, elapsed;
    unsigned long calls;
    unsigned rep;
    int ok = 0;
    char line[200];
    for (rep = 0; rep < 2; ++rep) {
        pump();
        calls = 0;
        start = timeGetTime();
        do {
            HBITMAP b;
            if (kind == 1)
                b = CreateDIBitmap(dc, &dib.header, 0, NULL, (BITMAPINFO FAR *)&dib,
                                   DIB_RGB_COLORS);
            else if (kind == 3)
                b = CreateBitmap(w, h, 1, 1, NULL);
            else
                b = CreateCompatibleBitmap(dc, w, h);
            ok = b != 0;
            if (b && kind == 2)
                ok = SetDIBits(dc, b, 0, h, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                               DIB_RGB_COLORS);
            if (b)
                DeleteObject(b);
            ++calls;
            elapsed = timeGetTime() - start;
        } while (elapsed < TARGET_MS && calls < 20000L);
        sprintf(line, "%s rep=%u calls=%lu ms=%lu ns_per_call=%lu returned=%d\r\n", name,
                rep, calls, elapsed, elapsed * 1000000UL / calls, ok);
        say(line);
    }
}
#endif

#ifdef WIN31_MORE
/* A SetDIBitsToDevice (`stretch` 0) or StretchDIBits (1) of the DIB in
   `dib` into `dc`, for half a second, twice: `dw` x `dh` pixels drawn
   at 0,0 from the DIB's `sw` x `sh` at `sx`,`sy` (StretchDIBits) or
   from its `sx`,`sy` (SetDIBitsToDevice, whose bits from `offset` hold
   the scan lines `start` to `start + lines`). */
struct draw {
    int stretch;
    int dw, dh, sx, sy, sw, sh;
    UINT start, lines;
    DWORD offset;
};

static void timed_draw(const char *name, HDC dc, const struct draw *d)
{
    DWORD start, elapsed;
    unsigned long calls;
    unsigned rep;
    int result = 0;
    char line[200];
    int flip = toggle && d->offset == 0 && dib.header.biCompression == BI_RLE8;
    for (rep = 0; rep < 2; ++rep) {
        pump();
        calls = 0;
        start = timeGetTime();
        do {
            unsigned k;
            for (k = 0; k < 4; ++k) {
                if (flip)
                    bits[1] = (BYTE)(bits[1] ^ 1);
                if (d->stretch)
                    result = StretchDIBits(dc, 0, 0, d->dw, d->dh, d->sx, d->sy, d->sw, d->sh,
                                           (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                                           DIB_RGB_COLORS, SRCCOPY);
                else
                    result = SetDIBitsToDevice(dc, 0, 0, d->dw, d->dh, d->sx, d->sy, d->start,
                                               d->lines, (void HUGEP *)(bits + d->offset),
                                               (BITMAPINFO FAR *)&dib, DIB_RGB_COLORS);
                ++calls;
            }
            elapsed = timeGetTime() - start;
        } while (elapsed < TARGET_MS && calls < 20000L);
        sprintf(line, "%s rep=%u calls=%lu ms=%lu ns_per_call=%lu returned=%d\r\n", name,
                rep, calls, elapsed, elapsed * 1000000UL / calls, result);
        say(line);
    }
}

/* The whole DIB, 1:1. */
static struct draw whole(int stretch)
{
    struct draw d;
    d.stretch = stretch;
    d.dw = d.sw = (int)dib.header.biWidth;
    d.dh = d.sh = (int)dib.header.biHeight;
    d.sx = d.sy = 0;
    d.start = 0;
    d.lines = (UINT)dib.header.biHeight;
    d.offset = 0;
    return d;
}

/* Fills `dib` and `bits` with a picture of `kind` (0 uncompressed, 1
   RLE8 of 28 runs a line or 1 if narrower, 2 RLE4 the same) of `bpp`
   bits and the colour table of 2, 16 or 256 entries that goes with it. */
static void picture(int kind, unsigned w, unsigned h, unsigned bpp)
{
    unsigned runs = w < 28 ? 1 : 28;
    make_table(kind == 1 ? 256 : kind == 2 ? 16 : 1u << bpp);
    if (kind == 1) {
        header(w, h, 8, BI_RLE8);
        dib.header.biSizeImage = rle8(w, h, h, ENCODED, runs, 256);
    } else if (kind == 2) {
        header(w, h, 4, BI_RLE4);
        dib.header.biSizeImage = rle4(w, h, runs);
    } else {
        header(w, h, bpp, BI_RGB);
        dib.header.biSizeImage = raw(w, h, bpp);
    }
}
#endif

static HPALETTE make_palette(int same)
{
    struct {
        WORD version, count;
        PALETTEENTRY e[256];
    } lp;
    unsigned i;
    lp.version = 0x300;
    lp.count = 256;
    for (i = 0; i < 256; ++i) {
        lp.e[i].peRed = same ? dib.colors[i].rgbRed : (BYTE)(255 - i);
        lp.e[i].peGreen = same ? dib.colors[i].rgbGreen : (BYTE)(i * 3);
        lp.e[i].peBlue = same ? dib.colors[i].rgbBlue : (BYTE)(i ^ 0x5a);
        lp.e[i].peFlags = 0;
    }
    return CreatePalette((LOGPALETTE FAR *)&lp);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HDC screen, wdc;
    HPALETTE oldpal;
    struct run r;
    char line[200];
    DWORD start;
    HGLOBAL mem;
    unsigned i;
    (void)previous;
    (void)cmd;
    (void)show;

    log_file = _lcreat("C:\\CAL.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 4;
    mem = GlobalAlloc(ALLOC_FLAGS, MAX_STREAM);
    bits = mem ? (HPB)GlobalLock(mem) : 0;
    if (!bits)
        return 5;

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "CalProbe";
    RegisterClass(&wc);
    window = CreateWindow("CalProbe", "cal", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0,
                          instance, 0);
    UpdateWindow(window);

    /* Let the system finish starting before anything is timed. */
    start = timeGetTime();
    while (timeGetTime() - start < SETTLE_MS)
        pump();

    screen = GetDC(NULL);
    wdc = GetDC(window);
#ifdef _WIN32
    say("interface=win32\r\n");
#else
    say("interface=win16\r\n");
#endif
    sprintf(line, "desktop=%ux%u bpp=%u rastercaps=%04x sizepalette=%u\r\n",
            GetDeviceCaps(screen, HORZRES), GetDeviceCaps(screen, VERTRES),
            GetDeviceCaps(screen, PLANES) * GetDeviceCaps(screen, BITSPIXEL),
            GetDeviceCaps(screen, RASTERCAPS), GetDeviceCaps(screen, SIZEPALETTE));
    say(line);
    timeBeginPeriod(1);
    bench();

#ifdef FAILS
    /* Calls that fail, and RLE's 0x8000 lines and more: their time. The
       ones of 16-bit lines past 0x7FFF come last, each with the
       checkpoint after it, since rgb8's 0xFFFF lines leave the ViRGE's
       driver failing every call after it. Win16 leaves out uncompressed
       bits' 0xFFFF lines, which end the program. */
    {
        static const char *const kinds[3] = {"rgb8", "rgb24", "rle8"};
        static const char *const ways[6] = {"start_past", "narrower", "shorter", "bitmap16",
                                            "lines8000", "linesffff"};
        unsigned k, way;
        for (way = 0; way < 6; ++way) {
            for (k = 0; k < 3; ++k) {
                char name[60];
                r = base(screen);
                make_table(256);
                if (k < 2) {
                    header(W, H, k ? 24 : 8, BI_RGB);
                    if (k)
                        dib.header.biClrUsed = 0;
                    dib.header.biSizeImage = raw(W, H, k ? 24 : 8);
                } else {
                    header(W, H, 8, BI_RLE8);
                    dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
                }
#ifndef _WIN32
                if (way == 5 && k < 2)
                    continue;
#endif
                switch (way) {
                case 0: r.start = H; break;
                case 1: r.bw = W - 8; break;
                case 2: r.bh = H - 8; break;
                case 3: r.target = 1; r.tbpp = 16; break;
                case 4: r.lines = 0x8000; break;
                default: r.lines = 0xFFFF; break;
                }
                sprintf(name, "fail_%s_%s", kinds[k], ways[way]);
                timed(name, &r);
                if (way >= 4) {
                    sprintf(name, "check_after_%s_%s", kinds[k], ways[way]);
                    encoded(screen, name, W, H, 28);
                }
            }
            if (way == 3)
                encoded(screen, "check_after_sizes", W, H, 28);
        }
    }
#elif defined(PARTIAL)
    /* Calls of fewer lines than the DIB has, and of 0xFFFF RLE lines,
       which set one; a colour table changed before each call, or between
       two, into targets that aren't the display's format; and CBM_INIT
       on a DC that RLE codes into a 1-bit section left making 1-bit
       bitmaps (last, on a DC of its own). */
    {
        static const struct { unsigned start, lines; } ranges[] = {
            {0, H}, {0, H - 1}, {0, H / 2}, {0, 40}, {0, 8}, {0, 1}, {0, 0},
            {H / 2, H / 2}, {H - 1, 1}, {0, 0xFFFF}};
        static const char *const kinds[6] = {"rgb8", "rgb8td", "rgb1", "rgb24", "rle8", "rle4"};
        static const struct { int target; unsigned tbpp; const char *name; } targets[4] = {
            {0, 0, "display"}, {1, 1, "bitmap1"}, {2, 24, "section24"}, {2, 8, "section8"}};
        unsigned k, t, g, z;
        for (t = 0; t < 3; ++t) {
            for (k = 0; k < 6; ++k) {
                for (g = 0; g < sizeof(ranges) / sizeof(ranges[0]); ++g) {
                    int rle = k >= 4;
                    /* Uncompressed bits read past their end there, and
                       RLE codes into 1-bit bitmaps past their start. */
                    if (ranges[g].lines == 0xFFFF && (!rle || t == 1))
                        continue;
                    if (t == 1 && rle && (ranges[g].start || ranges[g].lines % H))
                        continue;
                    if (t && k != 0 && k != 4)
                        continue;
                    r = base(screen);
                    make_table(k == 2 ? 2 : k == 5 ? 16 : 256);
                    header(W, H, k == 2 ? 1 : k == 3 ? 24 : k == 5 ? 4 : 8,
                           k == 4 ? BI_RLE8 : k == 5 ? BI_RLE4 : BI_RGB);
                    if (k == 3)
                        dib.header.biClrUsed = 0;
                    if (k == 1)
                        dib.header.biHeight = -(long)H;
                    dib.header.biSizeImage = k == 4   ? rle8(W, H, H, ENCODED, 28, 256)
                                             : k == 5 ? rle4(W, H, 28)
                                                      : raw(W, H, k == 2 ? 1 : k == 3 ? 24 : 8);
                    r.target = targets[t].target;
                    r.tbpp = targets[t].tbpp;
                    r.start = ranges[g].start;
                    r.lines = ranges[g].lines;
                    sprintf(line, "part_%s_%s_%u+%u", targets[t].name, kinds[k], r.start, r.lines);
                    timed(line, &r);
                }
            }
        }
        /* The colour table, of 1x1 calls. */
        for (t = 0; t < 4; ++t) {
            HBITMAP seconds[3];
            make_table(256);
            header(1, 1, 8, BI_RGB);
            dib.header.biSizeImage = raw(1, 1, 8);
            r = base(screen);
            r.lines = r.bw = r.bh = 1;
            r.target = targets[t].target;
            r.tbpp = targets[t].tbpp;
            sprintf(line, "table_%s_kept", targets[t].name);
            timed(line, &r);
            r.vary_table = 1;
            sprintf(line, "table_%s_changing", targets[t].name);
            timed(line, &r);
            r.vary_table = 0;
            seconds[0] = CreateCompatibleBitmap(screen, 1, 1);
            seconds[1] = CreateBitmap(1, 1, 1, 1, NULL);
            seconds[2] = 0;
#ifdef _WIN32
            {
                static BITMAPINFOHEADER to24 = {sizeof(to24), 1, 1, 1, 24, BI_RGB, 0, 0, 0, 0, 0};
                void *pixels;
                seconds[2] = CreateDIBSection(screen, (BITMAPINFO *)&to24, DIB_RGB_COLORS,
                                              &pixels, NULL, 0);
            }
#endif
            for (z = 0; z < 3; ++z) {
                if (!seconds[z])
                    continue;
                r.second = seconds[z];
                sprintf(line, "table_%s_then_%s", targets[t].name, targets[z].name);
                timed(line, &r);
                DeleteObject(seconds[z]);
            }
        }
#ifdef _WIN32
        {
            static const unsigned sizes[3][2] = {{1, 1}, {192, 96}, {W, H}};
            static const char *const names[3] = {"rgb8", "rgb24", "rle8"};
            static const int calls[3] = {CREATE_INIT, CREATE_EMPTY, SET};
            static const char *const call_names[3] = {"init", "empty", "set"};
            HDC marked = CreateDC("DISPLAY", NULL, NULL, NULL);
            make_table(256);
            header(W, H, 8, BI_RLE8);
            dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
            r = base(marked);
            r.target = 2;
            r.tbpp = 1;
            timed("mark", &r);
            for (z = 0; z < 3; ++z) {
                for (k = 0; k < 3; ++k) {
                    for (g = 0; g < 3; ++g) {
                        unsigned w = sizes[z][0], h = sizes[z][1];
                        make_table(256);
                        header(w, h, k == 1 ? 24 : 8, k == 2 ? BI_RLE8 : BI_RGB);
                        if (k == 1)
                            dib.header.biClrUsed = 0;
                        dib.header.biSizeImage = k == 2 ? rle8(w, h, h, ENCODED, z ? 28 : 1, 256)
                                                        : raw(w, h, k == 1 ? 24 : 8);
                        r = base(marked);
                        r.call = calls[g];
                        r.lines = r.bh = h;
                        r.bw = w;
                        r.target = 1;
                        r.tbpp = 1;
                        sprintf(line, "marked_%s_%s_%ux%u", call_names[g], names[k], w, h);
                        timed(line, &r);
                    }
                }
            }
            DeleteDC(marked);
        }
#endif
    }
#elif defined(PARTIAL_MONO)
    /* RLE codes of fewer lines than the DIB has into a monochrome bitmap:
       Windows reads stray memory there (#4365), which ended the probe on
       the 486 and as a Win16 program. */
    {
        unsigned g;
        static const struct { unsigned start, lines; } ranges[] = {
            {0, H}, {0, H - 1}, {0, H / 2}, {0, 40}, {0, 8}, {0, 1}, {0, 0}};
        for (g = 0; g < 7; ++g) {
            r = base(screen);
            make_table(256);
            header(W, H, 8, BI_RLE8);
            dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
            r.target = 1;
            r.tbpp = 1;
            r.lines = ranges[g].lines;
            sprintf(line, "part_bitmap1_rle8_0+%u", r.lines);
            timed(line, &r);
        }
    }
#elif defined(INIT_MONO)
    /* CreateDIBitmap(CBM_INIT) of a monochrome bitmap, with and without
       CBM_INIT, and SetDIBits into a monochrome bitmap of the same: a
       1-bit DIB of a black and white table on the screen's DC, and 8-bit
       bits and RLE8 codes on no DC. */
    {
        static const unsigned sizes[3][2] = {{1, 1}, {192, 96}, {W, H}};
        static const char *const kinds[3] = {"rgb1", "rgb8_nodc", "rle8_nodc"};
        static const int calls[3] = {CREATE_INIT, CREATE_EMPTY, SET};
        static const char *const call_names[3] = {"init", "empty", "set"};
        unsigned k, z, c;
        for (k = 0; k < 3; ++k) {
            for (z = 0; z < 3; ++z) {
                for (c = 0; c < 3; ++c) {
                    char name[60];
                    r = base(screen);
                    if (k == 0) {
                        make_table(2);
                        header(sizes[z][0], sizes[z][1], 1, BI_RGB);
                        dib.header.biSizeImage = raw(sizes[z][0], sizes[z][1], 1);
                    } else if (k == 1) {
                        make_table(256);
                        header(sizes[z][0], sizes[z][1], 8, BI_RGB);
                        dib.header.biSizeImage = raw(sizes[z][0], sizes[z][1], 8);
                    } else {
                        make_table(256);
                        header(sizes[z][0], sizes[z][1], 8, BI_RLE8);
                        dib.header.biSizeImage = rle8(sizes[z][0], sizes[z][1], sizes[z][1],
                                                      ENCODED, z ? 28 : 1, 256);
                    }
                    r.lines = r.bh = sizes[z][1];
                    r.bw = sizes[z][0];
                    r.call = calls[c];
                    if (c == 2) {
                        r.target = 1;
                        r.tbpp = 1;
                    } else if (k > 0) {
                        r.dc = NULL;
                    }
                    sprintf(name, "mono_%s_%s_%ux%u", call_names[c], kinds[k], sizes[z][0],
                            sizes[z][1]);
                    timed(name, &r);
                }
            }
        }
    }
#elif defined(WIN31_GAPS)
    /* What the default build leaves open about Windows 3.1's costs
       (#4730), on the same RLE8 stream: a palette selected in the
       window's DC and in a memory DC but not realized, then realized;
       CreateDIBitmap on a memory DC that makes monochrome bitmaps; and
       SetDIBitsToDevice and StretchDIBits into a monochrome bitmap and,
       at two sizes, into the window and a bitmap of the screen's
       format; and making bitmaps of several sizes. The palette cases
       come first, before anything realizes a palette. */
    {
        HDC memdc, mono_dc = CreateCompatibleDC(screen);
        HGDIOBJ held;
        static const unsigned sizes[2][2] = {{192, 96}, {W, H}};
        static const char *const pals[2] = {"same", "other"};
        unsigned p, z;
        make_table(256);
        game_palette = make_palette(1);
        other_palette = make_palette(0);
        header(W, H, 8, BI_RLE8);
        dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
        r = base(wdc);
        timed("unrealized_window_default", &r);
        /* A memory DC of the screen's format: one holding a bitmap of
           it, so that CreateCompatibleBitmap on it makes the same. */
        memdc = CreateCompatibleDC(screen);
        held = SelectObject(memdc, CreateCompatibleBitmap(screen, W, H));
        for (p = 0; p < 2; ++p) {
            HPALETTE pal = p ? other_palette : game_palette;
            char name[60];
            oldpal = SelectPalette(wdc, pal, FALSE);
            r = base(wdc);
            sprintf(name, "unrealized_window_%s", pals[p]);
            timed(name, &r);
            r.call = CREATE_INIT;
            sprintf(name, "unrealized_window_%s_create_init", pals[p]);
            timed(name, &r);
            r.call = CREATE_EMPTY;
            sprintf(name, "unrealized_window_%s_create_empty", pals[p]);
            timed(name, &r);
            r.call = TO_WINDOW;
            sprintf(name, "unrealized_window_%s_to_window", pals[p]);
            timed(name, &r);
            SelectPalette(wdc, oldpal, FALSE);
            /* The memory DC with the palette. */
            oldpal = SelectPalette(memdc, pal, FALSE);
            r = base(memdc);
            sprintf(name, "unrealized_memdc_%s", pals[p]);
            timed(name, &r);
            sprintf(line, "realized_memdc=%u\r\n", RealizePalette(memdc));
            say(line);
            sprintf(name, "realized_memdc_%s", pals[p]);
            timed(name, &r);
            SelectPalette(memdc, oldpal, FALSE);
        }
        /* The window's DC with the palette realized, as the default
           build's dc_window_same_palette and dc_window_other_palette,
           for comparison in the same run. */
        for (p = 0; p < 2; ++p) {
            char name[60];
            oldpal = SelectPalette(wdc, p ? other_palette : game_palette, FALSE);
            sprintf(line, "realized=%u\r\n", RealizePalette(wdc));
            say(line);
            r = base(wdc);
            sprintf(name, "realized_window_%s", pals[p]);
            timed(name, &r);
            r.call = CREATE_EMPTY;
            sprintf(name, "realized_window_%s_create_empty", pals[p]);
            timed(name, &r);
            SelectPalette(wdc, oldpal, FALSE);
            RealizePalette(wdc);
        }
        DeleteObject(SelectObject(memdc, held));
        DeleteDC(memdc);

        /* Monochrome: CreateDIBitmap on a memory DC with its 1x1
           monochrome bitmap, and SetDIBitsToDevice and StretchDIBits
           into a memory DC holding a monochrome bitmap. */
        r = base(mono_dc);
        r.call = CREATE_INIT;
        timed("mono_dc_create_init_rle8", &r);
        r.call = CREATE_EMPTY;
        timed("mono_dc_create_empty_rle8", &r);
        r = base(screen);
        r.target = 1;
        r.tbpp = 1;
        r.call = SET;
        timed("mono_set_rle8", &r);
        r.call = TO_DEVICE;
        timed("mono_to_device_rle8", &r);
        r.call = STRETCH;
        timed("mono_stretch_rle8", &r);
        header(W, H, 8, BI_RGB);
        dib.header.biSizeImage = raw(W, H, 8);
        r.call = SET;
        timed("mono_set_rgb8", &r);
        r.call = TO_DEVICE;
        timed("mono_to_device_rgb8", &r);
        r.call = STRETCH;
        timed("mono_stretch_rgb8", &r);
        DeleteDC(mono_dc);

        /* The window and a bitmap of the screen's format, at two
           sizes, for each call's cost a pixel. */
        for (z = 0; z < 2; ++z) {
            char name[60];
            unsigned w = sizes[z][0], h = sizes[z][1];
            header(w, h, 8, BI_RLE8);
            dib.header.biSizeImage = rle8(w, h, h, ENCODED, 28, 256);
            r = base(screen);
            r.bw = w;
            r.bh = r.lines = h;
            sprintf(name, "set_%ux%u", w, h);
            timed(name, &r);
            r.call = STRETCH;
            sprintf(name, "stretch_%ux%u", w, h);
            timed(name, &r);
            r.call = TO_DEVICE;
            sprintf(name, "to_device_%ux%u", w, h);
            timed(name, &r);
            r.dc = wdc;
            r.call = TO_WINDOW;
            sprintf(name, "to_window_%ux%u", w, h);
            timed(name, &r);
            r.call = STRETCH_WINDOW;
            sprintf(name, "stretch_window_%ux%u", w, h);
            timed(name, &r);
        }

        /* Making bitmaps: of 1x1, 192x96, 256x255 (65,280 bytes at 8
           bits), 256x257 (65,792) and 416x158 (65,728), compatible
           with the screen, from a DIB without bits (its table of 256
           and of 2 colours), monochrome, and compatible with SetDIBits
           of RLE8 codes after it. */
        {
            static const unsigned made[5][2] = {
                {1, 1}, {192, 96}, {256, 255}, {256, 257}, {W, H}};
            for (z = 0; z < 5; ++z) {
                char name[60];
                unsigned w = made[z][0], h = made[z][1];
                sprintf(name, "make_compatible_%ux%u", w, h);
                timed_make(name, screen, w, h, 0);
                sprintf(name, "make_mono_%ux%u", w, h);
                timed_make(name, screen, w, h, 3);
                make_table(256);
                header(w, h, 8, BI_RLE8);
                dib.header.biSizeImage = rle8(w, h, h, ENCODED, w < 28 ? 1 : 28, 256);
                sprintf(name, "make_dib_empty_%ux%u", w, h);
                timed_make(name, screen, w, h, 1);
                sprintf(name, "make_compatible_set_%ux%u", w, h);
                timed_make(name, screen, w, h, 2);
                make_table(2);
                header(w, h, 8, BI_RLE8);
                dib.header.biSizeImage = rle8(w, h, h, ENCODED, w < 28 ? 1 : 28, 2);
                sprintf(name, "make_dib_empty_table2_%ux%u", w, h);
                timed_make(name, screen, w, h, 1);
            }
        }
        make_table(256);
        header(W, H, 8, BI_RLE8);
        dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
    }
#elif defined(WIN31_MORE)
    /* What CALW16 left open about Windows 3.1's costs (#4741), each
       call into a bitmap of the screen's format or the window unless
       it says otherwise: SetDIBits of uncompressed bits at several
       sizes; RLE codes from a scan line past 0; RLE8 into new bitmaps
       and used ones; SetDIBitsToDevice and StretchDIBits of
       uncompressed and RLE4 pictures, of parts of a picture and in
       bands; StretchDIBits that scales, and through a palette selected
       in the DC; and SetDIBits into a monochrome bitmap. */
    {
        static const unsigned sizes[6][2] = {{1, 1},  {16, 16},   {192, 96},
                                             {W, H},  {16, 256},  {128, 128}};
        static const unsigned made[5][2] = {{1, 1}, {192, 96}, {256, 255}, {256, 257}, {W, H}};
        static const unsigned depths[3] = {1, 4, 8};
        static const char *const kinds[3] = {"rgb", "rle8", "rle4"};
        static const struct { UINT start, lines; } ranges[5] = {
            {0, H}, {0, H / 2}, {H / 2, H / 2}, {H - 8, 8}, {0, 8}};
        HDC memdc = CreateCompatibleDC(screen);
        HGDIOBJ held = SelectObject(memdc, CreateCompatibleBitmap(screen, W, H));
        struct draw d;
        unsigned z, b, k, g, p;
        char name[60];
        i = 0;
        (void)i;
#ifdef STRETCHES
        {
        /* CALU16: what CALV16's cases raised. Parts of RLE8 and RLE4
           codes of 416x158, 16x16 at three heights and 416x16, by each
           call that draws; and StretchDIBits that scales by other
           factors, each against SetDIBits of its source, and through a
           palette of the table's colours; and uncompressed bits into a
           monochrome bitmap at more sizes. Making a 416x158 bitmap first
           and last shows whether the run took the step (#4731). */
        static const int heights[3] = {0, 64, 142};
        static const unsigned scales[5][4] = {
            {96, 48, 192, 96}, {104, 40, 416, 160}, {W, H, W, H / 2},
            {W / 2, H, W, H}, {W, H / 2, W, H}};
        (void)made;
        (void)ranges;
        (void)other_palette;
        b = 0;
        (void)b;
        timed_make("make_compatible_416x158", screen, W, H, 0);
        for (k = 1; k < 3; ++k) {
            picture((int)k, W, H, 8);
            for (g = 0; g < 4; ++g) {
                static const char *const calls[3] = {"to_window", "stretch_window", "stretch"};
                for (p = 0; p < 3; ++p) {
                    d = whole(p > 0);
                    d.dw = d.sw = g < 3 ? 16 : W;
                    d.dh = d.sh = 16;
                    d.sx = g < 3 ? 200 : 0;
                    d.sy = heights[g < 3 ? g : 1];
                    sprintf(name, "%s_part_%s_%dx16_at_%d", kinds[k], calls[p], d.dw, d.sy);
                    timed_draw(name, p == 2 ? memdc : wdc, &d);
                }
            }
        }
        for (k = 0; k < 2; ++k) {
            const char *kind = k ? "rle8" : "rgb8";
            for (z = 0; z < 5; ++z) {
                unsigned w = scales[z][0], h = scales[z][1];
                picture((int)k, w, h, 8);
                r = base(screen);
                r.bw = w;
                r.bh = r.lines = h;
                sprintf(name, "%s_scale_set_%ux%u", kind, w, h);
                timed(name, &r);
                for (p = 0; p < 2; ++p) {
                    HDC to = p ? memdc : wdc;
                    const char *where = p ? "stretch" : "stretch_window";
                    d = whole(1);
                    sprintf(name, "%s_scale_%s_%ux%u", kind, where, w, h);
                    timed_draw(name, to, &d);
                    d.dw = (int)scales[z][2];
                    d.dh = (int)scales[z][3];
                    sprintf(name, "%s_scale_%s_%ux%u_to_%ux%u", kind, where, w, h, d.dw, d.dh);
                    timed_draw(name, to, &d);
                }
            }
        }
        picture(1, W / 2, H / 2, 8);
        game_palette = make_palette(1);
        oldpal = SelectPalette(wdc, game_palette, FALSE);
        d = whole(1);
        timed_draw("rle8_scale_pal_same_stretch_window_208x79", wdc, &d);
        d.dw = W;
        d.dh = H;
        timed_draw("rle8_scale_pal_same_stretch_window_208x79_to_416x158", wdc, &d);
        SelectPalette(wdc, oldpal, FALSE);
        DeleteObject(game_palette);
        /* Uncompressed bits into a monochrome bitmap at CALV16's other
           sizes. */
        for (k = 0; k < 3; ++k) {
            for (z = 1; z < 6; ++z) {
                unsigned w = sizes[z][0], h = sizes[z][1];
                if (z == 2 || z == 3)
                    continue;
                picture(0, w, h, depths[k]);
                r = base(screen);
                r.target = 1;
                r.tbpp = 1;
                r.bw = w;
                r.bh = r.lines = h;
                sprintf(name, "mono_rgb%u_set_%ux%u", depths[k], w, h);
                timed(name, &r);
            }
        }
        timed_make("make_compatible_416x158_again", screen, W, H, 0);
        }
#else

        /* Uncompressed bits at each size, and RLE8 codes at the sizes
           CALW16's make_compatible_set_ cases have. */
        for (b = 0; b < 3; ++b) {
            for (z = 0; z < 6; ++z) {
                unsigned w = sizes[z][0], h = sizes[z][1];
                picture(0, w, h, depths[b]);
                r = base(screen);
                r.bw = w;
                r.bh = r.lines = h;
                sprintf(name, "rgb%u_set_%ux%u", depths[b], w, h);
                timed(name, &r);
            }
        }
        for (z = 0; z < 5; ++z) {
            unsigned w = made[z][0], h = made[z][1];
            picture(1, w, h, 8);
            r = base(screen);
            r.bw = w;
            r.bh = r.lines = h;
            sprintf(name, "set_%ux%u", w, h);
            timed(name, &r);
            sprintf(name, "make_compatible_%ux%u", w, h);
            timed_make(name, screen, w, h, 0);
            sprintf(name, "make_compatible_set_%ux%u", w, h);
            timed_make(name, screen, w, h, 2);
        }

        /* RLE8 and RLE4 codes of 416x158 from scan lines past 0, into
           the bitmap and to the window. */
        for (k = 1; k < 3; ++k) {
            picture((int)k, W, H, 8);
            for (g = 0; g < 5; ++g) {
                r = base(screen);
                r.start = ranges[g].start;
                r.lines = ranges[g].lines;
                sprintf(name, "%s_set_%u+%u", kinds[k], r.start, r.lines);
                timed(name, &r);
                d = whole(0);
                d.start = ranges[g].start;
                d.lines = ranges[g].lines;
                sprintf(name, "%s_to_window_%u+%u", kinds[k], d.start, d.lines);
                timed_draw(name, wdc, &d);
            }
        }

        /* Each call of uncompressed 4- and 8-bit bits and of RLE4 and
           RLE8 codes at two sizes: SetDIBits, then to the window,
           StretchDIBits into the memory DC's bitmap and to the window. */
        for (k = 0; k < 4; ++k) {
            for (z = 2; z < 4; ++z) {
                unsigned w = sizes[z][0], h = sizes[z][1];
                const char *kind = k == 0 ? "rgb4" : k == 1 ? "rgb8" : kinds[k - 1];
                picture(k < 2 ? 0 : (int)k - 1, w, h, k == 0 ? 4 : 8);
                r = base(screen);
                r.bw = w;
                r.bh = r.lines = h;
                sprintf(name, "%s_draw_set_%ux%u", kind, w, h);
                timed(name, &r);
                d = whole(0);
                sprintf(name, "%s_to_window_%ux%u", kind, w, h);
                timed_draw(name, wdc, &d);
                d = whole(1);
                sprintf(name, "%s_stretch_%ux%u", kind, w, h);
                timed_draw(name, memdc, &d);
                sprintf(name, "%s_stretch_window_%ux%u", kind, w, h);
                timed_draw(name, wdc, &d);
            }
        }

        /* Parts: 16x16 of a 16x256 4-bit DIB, whole, in a band of its
           16 lines and drawn from the whole DIB; the same of 128x128;
           and the 16x16 DIB and the 16x256 one whole. */
        for (b = 4; b <= 8; b += 4) {
            unsigned stride = (16 * b + 31) / 32 * 4;
            for (z = 1; z < 6; ++z) {
                unsigned w = sizes[z][0], h = sizes[z][1];
                if (z == 2 || z == 3)
                    continue;
                picture(0, w, h, b);
                d = whole(0);
                sprintf(name, "rgb%u_part_to_window_whole_%ux%u", b, w, h);
                timed_draw(name, wdc, &d);
                d = whole(1);
                sprintf(name, "rgb%u_part_stretch_window_whole_%ux%u", b, w, h);
                timed_draw(name, wdc, &d);
                sprintf(name, "rgb%u_part_stretch_whole_%ux%u", b, w, h);
                timed_draw(name, memdc, &d);
                if (z == 1)
                    continue;
                d = whole(0);
                d.dw = d.dh = d.sw = d.sh = 16;
                d.sx = w > 16 ? 64 : 0;
                d.sy = h > 128 ? 128 : 64;
                sprintf(name, "rgb%u_part_to_window_16x16_of_%ux%u", b, w, h);
                timed_draw(name, wdc, &d);
                d.stretch = 1;
                sprintf(name, "rgb%u_part_stretch_window_16x16_of_%ux%u", b, w, h);
                timed_draw(name, wdc, &d);
                sprintf(name, "rgb%u_part_stretch_16x16_of_%ux%u", b, w, h);
                timed_draw(name, memdc, &d);
                if (w != 16)
                    continue;
                d = whole(0);
                d.dw = d.dh = 16;
                d.sy = 128;
                d.start = 128;
                d.lines = 16;
                d.offset = (DWORD)stride * 128;
                sprintf(name, "rgb%u_part_to_window_band_16x16_of_%ux%u", b, w, h);
                timed_draw(name, wdc, &d);
            }
        }
        /* A 16x16 part of RLE8 codes of 416x158. */
        picture(1, W, H, 8);
        d = whole(0);
        d.dw = d.dh = 16;
        d.sx = 200;
        d.sy = 64;
        timed_draw("rle8_part_to_window_16x16_of_416x158", wdc, &d);

        /* StretchDIBits that scales: 208x79 to 416x158 and back, of
           RLE8 codes and 8-bit bits, to the window and into the memory
           DC's bitmap, against 1:1 at 208x79. */
        for (k = 0; k < 2; ++k) {
            const char *kind = k ? "rle8" : "rgb8";
            for (z = 0; z < 2; ++z) {
                unsigned w = z ? W : W / 2, h = z ? H : H / 2;
                picture((int)k, w, h, 8);
                r = base(screen);
                r.bw = w;
                r.bh = r.lines = h;
                if (!z) {
                    sprintf(name, "%s_scale_set_%ux%u", kind, w, h);
                    timed(name, &r);
                }
                for (p = 0; p < 2; ++p) {
                    HDC to = p ? memdc : wdc;
                    const char *where = p ? "stretch" : "stretch_window";
                    d = whole(1);
                    if (!z) {
                        sprintf(name, "%s_scale_%s_%ux%u", kind, where, w, h);
                        timed_draw(name, to, &d);
                    }
                    d.dw = z ? W / 2 : W;
                    d.dh = z ? H / 2 : H;
                    sprintf(name, "%s_scale_%s_%ux%u_to_%ux%u", kind, where, w, h, d.dw, d.dh);
                    timed_draw(name, to, &d);
                }
            }
        }

        /* StretchDIBits of RLE8 codes and 8-bit bits of 416x158 through
           a palette of the table's colours and another, selected in the
           window's DC and in the memory DC, against SetDIBits through
           the window's DC. */
        make_table(256);
        game_palette = make_palette(1);
        other_palette = make_palette(0);
        for (k = 0; k < 2; ++k) {
            const char *kind = k ? "rle8" : "rgb8";
            for (p = 0; p < 2; ++p) {
                HPALETTE pal = p ? other_palette : game_palette;
                const char *which = p ? "other" : "same";
                picture((int)k, W, H, 8);
                oldpal = SelectPalette(wdc, pal, FALSE);
                r = base(wdc);
                sprintf(name, "%s_pal_%s_set_window", kind, which);
                timed(name, &r);
                d = whole(1);
                sprintf(name, "%s_pal_%s_stretch_window", kind, which);
                timed_draw(name, wdc, &d);
                d = whole(0);
                sprintf(name, "%s_pal_%s_to_window", kind, which);
                timed_draw(name, wdc, &d);
                SelectPalette(wdc, oldpal, FALSE);
                oldpal = SelectPalette(memdc, pal, FALSE);
                d = whole(1);
                sprintf(name, "%s_pal_%s_stretch", kind, which);
                timed_draw(name, memdc, &d);
                SelectPalette(memdc, oldpal, FALSE);
            }
        }
#endif
        DeleteObject(SelectObject(memdc, held));
        DeleteDC(memdc);
#ifndef STRETCHES

        /* Into a monochrome bitmap: 1-bit bits of 2 colours, 4- and
           8-bit bits, RLE8 and RLE4 codes, at three sizes. */
        for (k = 0; k < 5; ++k) {
            static const char *const mono[5] = {"rgb1", "rgb4", "rgb8", "rle8", "rle4"};
            for (z = 0; z < 4; ++z) {
                unsigned w, h;
                if (z == 1)
                    continue;
                w = sizes[z][0];
                h = sizes[z][1];
                picture(k < 3 ? 0 : (int)k - 2, w, h, k == 0 ? 1 : k == 1 ? 4 : 8);
                r = base(screen);
                r.target = 1;
                r.tbpp = 1;
                r.bw = w;
                r.bh = r.lines = h;
                sprintf(name, "mono_%s_set_%ux%u", mono[k], w, h);
                timed(name, &r);
            }
        }
#endif
        make_table(256);
        header(W, H, 8, BI_RLE8);
        dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
    }
#elif defined(TABLES)
    /* What a DIB section's cost goes by: the entries of the DIB's table
       and of the section's, and how alike the two are. */
    {
        static const struct {
            unsigned tbpp, section_used, bpp;
            DWORD compression;
            unsigned used;
            int alike, big;
        } tables[] = {
            {8, 256, 8, BI_RGB, 256, OTHER, 1},   {8, 256, 8, BI_RGB, 64, OTHER, 0},
            {8, 256, 8, BI_RGB, 16, OTHER, 0},    {8, 256, 8, BI_RGB, 2, OTHER, 0},
            {8, 16, 8, BI_RGB, 256, OTHER, 0},    {8, 16, 8, BI_RGB, 16, OTHER, 0},
            {8, 256, 8, BI_RGB, 256, SAME, 1},    {8, 16, 8, BI_RGB, 16, SAME, 0},
            {8, 256, 8, BI_RGB, 16, SAME, 0},     {8, 16, 8, BI_RGB, 256, SAME, 0},
            {8, 256, 8, BI_RGB, 256, ONE_OFF, 1}, {8, 256, 8, BI_RGB, 256, REVERSED, 1},
            {8, 256, 8, BI_RLE8, 256, OTHER, 1},  {8, 256, 8, BI_RLE8, 64, OTHER, 0},
            {8, 256, 8, BI_RLE8, 16, OTHER, 0},   {8, 256, 8, BI_RLE8, 2, OTHER, 0},
            {8, 16, 8, BI_RLE8, 256, OTHER, 0},   {8, 16, 8, BI_RLE8, 16, OTHER, 0},
            {8, 256, 8, BI_RLE8, 256, SAME, 1},   {8, 16, 8, BI_RLE8, 16, SAME, 0},
            {8, 256, 8, BI_RLE8, 256, ONE_OFF, 1},
            {8, 256, 4, BI_RGB, 16, OTHER, 1},    {8, 256, 4, BI_RGB, 16, SAME, 1},
            {8, 16, 4, BI_RGB, 16, SAME, 1},      {8, 256, 4, BI_RLE4, 16, SAME, 1},
            {4, 16, 8, BI_RGB, 256, OTHER, 1},    {4, 16, 8, BI_RGB, 64, OTHER, 0},
            {4, 16, 8, BI_RGB, 16, OTHER, 0},     {4, 16, 8, BI_RGB, 2, OTHER, 0},
            {4, 16, 8, BI_RGB, 16, SAME, 1},      {4, 16, 8, BI_RLE8, 256, OTHER, 1},
            {4, 16, 8, BI_RLE8, 16, OTHER, 0},    {4, 16, 4, BI_RGB, 16, OTHER, 1},
            {4, 16, 4, BI_RGB, 2, OTHER, 0},      {4, 16, 4, BI_RGB, 16, SAME, 1},
            {4, 16, 4, BI_RGB, 16, ONE_OFF, 1},   {4, 16, 4, BI_RLE4, 16, OTHER, 1},
            {4, 16, 4, BI_RLE4, 16, SAME, 1},     {1, 2, 8, BI_RGB, 256, OTHER, 1},
            {1, 2, 8, BI_RGB, 16, OTHER, 0},      {1, 2, 4, BI_RGB, 16, OTHER, 1},
            {1, 2, 1, BI_RGB, 2, OTHER, 1},       {1, 2, 1, BI_RGB, 2, SAME, 1},
            {1, 2, 1, BI_RGB, 2, REVERSED, 1},    {1, 2, 8, BI_RLE8, 256, OTHER, 1},
            {1, 2, 8, BI_RLE8, 16, OTHER, 0},     {16, 0, 8, BI_RGB, 256, OTHER, 1},
            {16, 0, 8, BI_RGB, 16, OTHER, 0},     {16, 0, 8, BI_RLE8, 16, OTHER, 0},
            {24, 0, 8, BI_RGB, 16, OTHER, 0},     {32, 0, 8, BI_RGB, 16, OTHER, 0},
            {0, 2, 8, BI_RGB, 256, OTHER, 1},     {0, 2, 8, BI_RGB, 16, OTHER, 0},
            {0, 2, 8, BI_RLE8, 256, OTHER, 1},    {0, 2, 8, BI_RLE8, 16, OTHER, 0},
        };
        static const char *const alikes[] = {"other", "same", "one_off", "reversed"};
        unsigned t, z;
        for (t = 0; t < sizeof(tables) / sizeof(tables[0]); ++t) {
            for (z = 0; z <= (unsigned)tables[t].big; ++z) {
                unsigned w = z ? W : 1, h = z ? H : 1, bpp = tables[t].bpp;
                char kind[16];
                make_table(tables[t].used);
                section_used = tables[t].section_used;
                dib_used = tables[t].used;
                section_alike = tables[t].alike;
                header(w, h, bpp, tables[t].compression);
                dib.header.biSizeImage =
                    tables[t].compression == BI_RLE8
                        ? rle8(w, h, h, ENCODED, z ? 28 : 1, tables[t].used)
                    : tables[t].compression == BI_RLE4 ? rle4(w, h, z ? 28 : 1)
                                                       : raw(w, h, bpp);
                r = base(GetDC(NULL));
                r.target = tables[t].tbpp ? 2 : 1;
                r.tbpp = tables[t].tbpp ? tables[t].tbpp : 1;
                r.lines = r.bh = h;
                r.bw = w;
                sprintf(kind, "%s%u", tables[t].tbpp ? "section" : "bitmap", r.tbpp);
                sprintf(line, "tables_%s_of%u_%s_%s%u_of%u_%ux%u", kind, section_used,
                        alikes[section_alike], tables[t].compression == BI_RGB ? "rgb" : "rle",
                        bpp, tables[t].used, w, h);
                timed(line, &r);
                ReleaseDC(NULL, r.dc);
            }
        }
    }
#elif defined(EXTRA)
    {
        static const unsigned runs[5] = {2, 8, 28, 104, 208};
        static const unsigned lits[3] = {4, 16, 208};
        static const unsigned depths[6] = {1, 4, 8, 16, 24, 32};
        static const unsigned sizes[3][2] = {{1, 1}, {192, 96}, {W, H}};
        static const unsigned entries[2] = {2, 16};
        unsigned k, z, t, d;
#ifndef SECTIONS
        /* RLE4. */
        for (k = 0; k < 5; ++k) {
            r = base(screen);
            make_table(16);
            header(W, H, 4, BI_RLE4);
            dib.header.biSizeImage = rle4k(W, H, H, ENCODED, runs[k]);
            sprintf(line, "rle4_enc_runs%u", runs[k]);
            timed(line, &r);
        }
        for (k = 0; k < 3; ++k) {
            r = base(screen);
            make_table(16);
            header(W, H, 4, BI_RLE4);
            dib.header.biSizeImage = rle4k(W, H, H, LITERAL, lits[k]);
            sprintf(line, "rle4_lit_%u", lits[k]);
            timed(line, &r);
        }
        for (z = 0; z < 2; ++z) {
            r = base(screen);
            make_table(16);
            header(sizes[z][0], sizes[z][1], 4, BI_RLE4);
            dib.header.biSizeImage = rle4k(sizes[z][0], sizes[z][1], sizes[z][1], ENCODED,
                                           z ? 8 : 1);
            r.lines = r.bh = sizes[z][1];
            r.bw = sizes[z][0];
            sprintf(line, "rle4_size_%ux%u", sizes[z][0], sizes[z][1]);
            timed(line, &r);
        }
        r = base(screen);
        make_table(16);
        header(W, H, 4, BI_RLE4);
        dib.header.biSizeImage = rle4k(W, H / 2, H, ENCODED, 28);
        timed("rle4_cover_half_rows", &r);
        /* Uncompressed at each size. */
        for (k = 0; k < 6; ++k) {
            for (z = 0; z < 2; ++z) {
                r = base(screen);
                make_table(depths[k] <= 8 ? 1u << depths[k] : 256);
                header(sizes[z][0], sizes[z][1], depths[k], BI_RGB);
                if (depths[k] > 8)
                    dib.header.biClrUsed = 0;
                dib.header.biSizeImage = raw(sizes[z][0], sizes[z][1], depths[k]);
                r.lines = r.bh = sizes[z][1];
                r.bw = sizes[z][0];
                sprintf(line, "rgb%u_size_%ux%u", depths[k], sizes[z][0], sizes[z][1]);
                timed(line, &r);
            }
        }
        /* CreateDIBitmap with and without CBM_INIT at each size. */
        for (z = 0; z < 3; ++z) {
            for (k = 0; k < 3; ++k) {
                static const char *const kinds[3] = {"rle8", "rgb8", "rgb24"};
                r = base(screen);
                make_table(256);
                if (k == 0) {
                    header(sizes[z][0], sizes[z][1], 8, BI_RLE8);
                    dib.header.biSizeImage = rle8(sizes[z][0], sizes[z][1], sizes[z][1], ENCODED,
                                                  z ? 28 : 1, 256);
                } else {
                    header(sizes[z][0], sizes[z][1], k == 1 ? 8 : 24, BI_RGB);
                    if (k == 2)
                        dib.header.biClrUsed = 0;
                    dib.header.biSizeImage = raw(sizes[z][0], sizes[z][1], k == 1 ? 8 : 24);
                }
                r.lines = r.bh = sizes[z][1];
                r.bw = sizes[z][0];
                r.call = CREATE_INIT;
                sprintf(line, "init_%s_%ux%u", kinds[k], sizes[z][0], sizes[z][1]);
                timed(line, &r);
                r.call = CREATE_EMPTY;
                sprintf(line, "empty_%s_%ux%u", kinds[k], sizes[z][0], sizes[z][1]);
                timed(line, &r);
            }
        }
        /* A changing table of fewer entries. */
        for (k = 0; k < 2; ++k) {
            r = base(screen);
            make_table(entries[k]);
            header(1, 1, 8, BI_RLE8);
            dib.header.biSizeImage = rle8(1, 1, 1, ENCODED, 1, entries[k]);
            r.lines = r.bw = r.bh = 1;
            sprintf(line, "table_%u_1x1", entries[k]);
            timed(line, &r);
            r.vary_table = 1;
            sprintf(line, "table_%u_changing_1x1", entries[k]);
            timed(line, &r);
        }
#endif
        /* Every source format into bitmaps that aren't compatible ones:
           CreateBitmap and DIB sections of each depth, full size and 1x1. */
#ifdef SECTION_STATE
        for (t = 2; t <= 2; ++t) {
            for (d = 0; d < 1; ++d) {
#elif defined(SECTIONS)
        /* DIB sections only, each case given a fresh screen DC: RLE into
           a 1-bit section leaves the DC SetDIBits was given making 1-bit
           compatible bitmaps (`state` lines of CALS32). */
        for (t = 2; t <= 2; ++t) {
            for (d = 0; d < 6; ++d) {
#else
        for (t = 1; t <= 2; ++t) {
            for (d = 0; d < 6; ++d) {
#endif
                for (k = 0; k < 8; ++k) {
                    for (z = 0; z < 3; z += 2) {
                        unsigned w = sizes[z][0], h = sizes[z][1];
                        r = base(screen);
                        r.target = (int)t;
                        r.tbpp = depths[d];
                        r.lines = r.bh = h;
                        r.bw = w;
                        if (k < 6) {
                            make_table(depths[k] <= 8 ? 1u << depths[k] : 256);
                            header(w, h, depths[k], BI_RGB);
                            if (depths[k] > 8)
                                dib.header.biClrUsed = 0;
                            dib.header.biSizeImage = raw(w, h, depths[k]);
                            sprintf(line, "to_%s%u_rgb%u_%ux%u", t == 1 ? "bitmap" : "section",
                                    depths[d], depths[k], w, h);
                        } else if (k == 6) {
                            make_table(16);
                            header(w, h, 4, BI_RLE4);
                            dib.header.biSizeImage = rle4k(w, h, h, ENCODED, z ? 28 : 1);
                            sprintf(line, "to_%s%u_rle4_%ux%u", t == 1 ? "bitmap" : "section",
                                    depths[d], w, h);
                        } else {
                            make_table(256);
                            header(w, h, 8, BI_RLE8);
                            dib.header.biSizeImage = rle8(w, h, h, ENCODED, z ? 28 : 1, 256);
                            sprintf(line, "to_%s%u_rle8_%ux%u", t == 1 ? "bitmap" : "section",
                                    depths[d], w, h);
                        }
#ifdef SECTIONS
                        r.dc = GetDC(NULL);
                        timed(line, &r);
                        ReleaseDC(NULL, r.dc);
#else
                        timed(line, &r);
#endif
#ifdef SECTION_STATE
                        {
                            HBITMAP probe = CreateCompatibleBitmap(screen, 8, 8);
                            HDC fresh = GetDC(NULL);
                            HBITMAP probe2 = CreateCompatibleBitmap(fresh, 8, 8);
                            BITMAP info, info2;
                            GetObject(probe, sizeof(info), &info);
                            GetObject(probe2, sizeof(info2), &info2);
                            sprintf(line,
                                    "state screen=%p bits=%d compat=%d fresh=%p "
                                    "compat_fresh=%d\r\n",
                                    (void *)screen, GetDeviceCaps(screen, BITSPIXEL),
                                    info.bmBitsPixel, (void *)fresh, info2.bmBitsPixel);
                            say(line);
                            DeleteObject(probe);
                            DeleteObject(probe2);
                            ReleaseDC(NULL, fresh);
                        }
#endif
                    }
                }
#ifdef CHECKPOINTS
                sprintf(line, "check_after_%s%u", t == 1 ? "bitmap" : "section", depths[d]);
                encoded(screen, line, W, H, 28);
#endif
            }
        }
    }
#else
    /* Packet count at full coverage, 416x158 (65,728 pixels). */
    encoded(screen, "enc_runs2", W, H, 2);
    encoded(screen, "enc_runs8", W, H, 8);
    encoded(screen, "enc_runs28", W, H, 28);
    encoded(screen, "enc_runs104", W, H, 104);
    encoded(screen, "enc_runs208", W, H, 208);
    encoded(screen, "enc_runs416", W, H, 416);

    /* Size at a fixed 8 runs a row. */
    encoded(screen, "size_1x1", 1, 1, 1);
    encoded(screen, "size_32x32", 32, 32, 8);
    encoded(screen, "size_192x96", 192, 96, 8);
    encoded(screen, "size_416x158", W, H, 8);
    encoded(screen, "size_640x158", 640, H, 8);
    encoded(screen, "size_416x316", W, 2 * H, 8);
    encoded(screen, "size_416x1", W, 1, 8);
    encoded(screen, "size_1x158", 1, H, 1);

    /* Literal packets, full coverage. */
    for (i = 0; i < 3; ++i) {
        static const unsigned lit[3] = {4, 16, 208};
        sprintf(line, "lit_%u", lit[i]);
        r = base(screen);
        make_table(256);
        header(W, H, 8, BI_RLE8);
        dib.header.biSizeImage = rle8(W, H, H, LITERAL, lit[i], 256);
        toggle = 0;
        timed(line, &r);
        toggle = 1;
    }

    /* Coverage: half of each row by end of line or by deltas, the lower
       half of the rows by an early end of bitmap, nothing at all. */
    r = base(screen);
    make_table(256);
    header(W, H, 8, BI_RLE8);
    dib.header.biSizeImage = rle8(W, H, H, HALF_EOL, 1, 256);
    timed("cover_half_eol", &r);
    dib.header.biSizeImage = rle8(W, H, H, HALF_DELTA, 1, 256);
    timed("cover_half_delta", &r);
    dib.header.biSizeImage = rle8(W, H / 2, H, ENCODED, 28, 256);
    timed("cover_half_rows", &r);
    bits[0] = 0;
    bits[1] = 1;
    dib.header.biSizeImage = 2;
    toggle = 0;
    timed("cover_empty", &r);
    toggle = 1;

    /* The colour table. */
    for (i = 0; i < 4; ++i) {
        static const unsigned used[4] = {2, 16, 256, 256};
        r = base(screen);
        make_table(used[i]);
        header(W, H, 8, BI_RLE8);
        dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, used[i]);
        r.vary_table = i == 3;
        sprintf(line, "table_%u%s", used[i], i == 3 ? "_changing" : "");
        timed(line, &r);
        header(1, 1, 8, BI_RLE8);
        dib.header.biSizeImage = rle8(1, 1, 1, ENCODED, 1, used[i]);
        r.lines = 1;
        r.bw = r.bh = 1;
        sprintf(line, "table_%u%s_1x1", used[i], i == 3 ? "_changing" : "");
        timed(line, &r);
    }

    /* The window's DC, with its own palette selected and realized: one
       equal to the colour table, one unlike it; then DIB_PAL_COLORS. */
    make_table(256);
    game_palette = make_palette(1);
    other_palette = make_palette(0);
    r = base(wdc);
    header(W, H, 8, BI_RLE8);
    dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
    timed("dc_window_default", &r);
    oldpal = SelectPalette(wdc, game_palette, FALSE);
    sprintf(line, "realized=%u\r\n", RealizePalette(wdc));
    say(line);
    timed("dc_window_same_palette", &r);
    SelectPalette(wdc, other_palette, FALSE);
    sprintf(line, "realized=%u\r\n", RealizePalette(wdc));
    say(line);
    timed("dc_window_other_palette", &r);
    SelectPalette(wdc, game_palette, FALSE);
    RealizePalette(wdc);
    {
        WORD FAR *index = (WORD FAR *)dib.colors;
        for (i = 0; i < 256; ++i)
            index[i] = (WORD)i;
    }
    r.usage = DIB_PAL_COLORS;
    timed("dc_window_pal_colors", &r);
    SelectPalette(wdc, oldpal, FALSE);
    RealizePalette(wdc);

    /* The scan range and the bitmap's size. */
    make_table(256);
    header(W, H, 8, BI_RLE8);
    dib.header.biSizeImage = rle8(W, H, H, ENCODED, 28, 256);
    r = base(screen);
    r.lines = H - 1;
    timed("scan_lines_h-1", &r);
    r.lines = H / 2;
    timed("scan_lines_half", &r);
    r.start = 1;
    r.lines = H - 1;
    timed("scan_start1", &r);
    r.start = 0;
#ifndef NO_OVERRUN
    /* More lines than the DIB has, then a bitmap smaller than the DIB,
       after which Windows for Workgroups 3.11 stopped at 16 and 32 bits
       a pixel and on the Pentium II (CALS16 leaves them out). */
    r.lines = 0xFFFF;
    timed("scan_lines_ffff", &r);
    r.lines = H + 1;
    timed("scan_lines_h+1", &r);
    r = base(screen);
    r.bw = 400;
    r.bh = 150;
    timed("bitmap_smaller", &r);
#else
    r = base(screen);
#endif
    r.bw = 640;
    r.bh = 200;
    timed("bitmap_larger", &r);

    /* Other calls on the same RLE8 stream. */
    r = base(screen);
    r.call = CREATE_INIT;
    timed("call_create_init", &r);
    r.call = CREATE_EMPTY;
    timed("call_create_empty", &r);
    r.call = TO_DEVICE;
    timed("call_to_device", &r);
    r.call = STRETCH;
    timed("call_stretch", &r);
    r = base(wdc);
    r.call = TO_WINDOW;
    timed("call_to_window", &r);
    r.call = STRETCH_WINDOW;
    timed("call_stretch_window", &r);

    /* Uncompressed 8-bit and RLE4 through SetDIBits. */
    {
        static const unsigned depths[6] = {1, 4, 8, 16, 24, 32};
        for (i = 0; i < 6; ++i) {
            r = base(screen);
            make_table(depths[i] <= 8 ? 1u << depths[i] : 256);
            if (depths[i] > 8)
                dib.header.biClrUsed = 0;
            header(W, H, depths[i], BI_RGB);
            dib.header.biSizeImage = raw(W, H, depths[i]);
            sprintf(line, "rgb%u_set", depths[i]);
            timed(line, &r);
        }
    }
    r = base(screen);
    make_table(256);
    header(W, H, 8, BI_RGB);
    dib.header.biSizeImage = raw(W, H, 8);
    r.call = TO_DEVICE;
    timed("rgb8_to_device", &r);
    r.call = CREATE_INIT;
    timed("rgb8_create_init", &r);
    r.call = SET;
    r.vary_table = 1;
    timed("rgb8_set_table_changing", &r);
    r.vary_table = 0;
    dib.header.biHeight = -(long)H;
    timed("rgb8_set_topdown", &r);
    r.lines = H / 2;
    timed("rgb8_set_topdown_half", &r);
    r = base(screen);
    make_table(16);
    header(W, H, 4, BI_RLE4);
    dib.header.biSizeImage = rle4(W, H, 28);
    timed("rle4_runs28", &r);
    dib.header.biSizeImage = rle4(W, H, 104);
    timed("rle4_runs104", &r);

#endif
    /* The first case again, to show the machine's state didn't drift. */
    encoded(screen, "enc_runs28_again", W, H, 28);
    bench();

    timeEndPeriod(1);
    ReleaseDC(window, wdc);
    ReleaseDC(NULL, screen);
    say("done\r\n");
    _lclose(log_file);
    DestroyWindow(window);
    return 0;
}

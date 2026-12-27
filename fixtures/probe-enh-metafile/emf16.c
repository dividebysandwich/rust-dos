/* The limits that Windows 98 SE's 16-bit GDI puts on a 32-bit program's
 * coordinates, past those EMFPRB.EXE found (README, "16 bits"), and how a
 * palette realized in the background maps its colours. Writes
 * EMF16.TXT in C:\EMFPRB. Built without the C library (build.sh). */
#include <windows.h>

void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static HANDLE file;
static HDC dc;
static BYTE *bits;
#define SIDE 256

static void put(const char *fmt, ...)
{
    char line[1024];
    int n;
    DWORD got;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(file, line, n, &got, 0);
    FlushFileBuffers(file);
}

static void clear(void)
{
    GdiFlush();
    memset(bits, 0xFF, SIDE * SIDE * 3);
}

/* The box of the pixels that aren't white, and how many there are. */
static void drawn(const char *what, int ret, DWORD err)
{
    int x, y, l = SIDE, t = SIDE, r = -1, b = -1, n = 0;
    GdiFlush();
    for (y = 0; y < SIDE; y++)
        for (x = 0; x < SIDE; x++) {
            BYTE *p = bits + (y * SIDE + x) * 3;
            if ((p[0] & p[1] & p[2]) != 0xFF) {
                if (x < l) l = x;
                if (y < t) t = y;
                if (x > r) r = x;
                if (y > b) b = y;
                n++;
            }
        }
    if (n)
        put("%s: %d err %lu box %d,%d-%d,%d n %d", what, ret, err, l, t, r, b, n);
    else
        put("%s: %d err %lu nothing", what, ret, err);
}

static void box_of(const char *what, HRGN r)
{
    RECT box;
    int kind = -1;
    memset(&box, 0, sizeof box);
    if (r)
        kind = GetRgnBox(r, &box);
    put("%s: %d kind %d box %ld,%ld-%ld,%ld", what, r != 0, kind, box.left, box.top, box.right,
        box.bottom);
    if (r)
        DeleteObject(r);
}

static void regions(void)
{
    static const LONG sizes[] = {4464, 5000, 8191, 8192, 10000, 12000, 16383, 16384, 16385,
                                 20000, 25000, 32766};
    static const LONG places[] = {1000, 2000, 4000, 4096, 8000, 8192, 10000, 16000, 16384,
                                  20000, 30000, -1000, -8192, -16384, -30000};
    static const LONG cuts[] = {98314, 131082, -65526, -131062, 196618, -98294, 65536, -65536};
    static const LONG polys[] = {100, 32767, 32768, 40000, 65546, 70000, -40000};
    char what[120];
    LONG v;
    int i;
    for (i = 0; i < (int)(sizeof sizes / sizeof *sizes); i++) {
        v = sizes[i];
        wsprintfA(what, "CreateEllipticRgn 0,0-%ld,10", v);
        box_of(what, CreateEllipticRgn(0, 0, v, 10));
        wsprintfA(what, "CreateEllipticRgn 0,0-10,%ld", v);
        box_of(what, CreateEllipticRgn(0, 0, 10, v));
        wsprintfA(what, "CreateRoundRectRgn 0,0-%ld,10", v);
        box_of(what, CreateRoundRectRgn(0, 0, v, 10, 4, 4));
    }
    for (i = 0; i < (int)(sizeof places / sizeof *places); i++) {
        v = places[i];
        wsprintfA(what, "CreateEllipticRgn %ld,0-%ld,10", v, v + 10);
        box_of(what, CreateEllipticRgn(v, 0, v + 10, 10));
        wsprintfA(what, "CreateRoundRectRgn %ld,0-%ld,10", v, v + 10);
        box_of(what, CreateRoundRectRgn(v, 0, v + 10, 10, 4, 4));
    }
    for (i = 0; i < (int)(sizeof cuts / sizeof *cuts); i++) {
        v = cuts[i];
        wsprintfA(what, "CreateRectRgn 0,0-%ld,10", v);
        box_of(what, CreateRectRgn(0, 0, v, 10));
        wsprintfA(what, "CreateRectRgn %ld,0-0,10", v);
        box_of(what, CreateRectRgn(v, 0, 0, 10));
        wsprintfA(what, "CreateRectRgn 20,0-%ld,10", v);
        box_of(what, CreateRectRgn(20, 0, v, 10));
        wsprintfA(what, "CreateRoundRectRgn 0,0-%ld,10", v);
        box_of(what, CreateRoundRectRgn(0, 0, v, 10, 4, 4));
        wsprintfA(what, "CreateEllipticRgn 0,0-%ld,10", v);
        box_of(what, CreateEllipticRgn(0, 0, v, 10));
    }
    for (i = 0; i < (int)(sizeof polys / sizeof *polys); i++) {
        /* A square to x v, and the same square twice as two polygons. */
        static POINT pts[8];
        static const INT counts[2] = {4, 4};
        int j;
        v = polys[i];
        for (j = 0; j < 8; j += 4) {
            pts[j].x = 0, pts[j].y = 0, pts[j + 1].x = v, pts[j + 1].y = 0;
            pts[j + 2].x = v, pts[j + 2].y = 10, pts[j + 3].x = 0, pts[j + 3].y = 10;
        }
        wsprintfA(what, "CreatePolygonRgn to x %ld", v);
        box_of(what, CreatePolygonRgn(pts, 4, WINDING));
        wsprintfA(what, "CreatePolyPolygonRgn of 1 to x %ld", v);
        box_of(what, CreatePolyPolygonRgn(pts, counts, 1, WINDING));
        wsprintfA(what, "CreatePolyPolygonRgn of 2 to x %ld", v);
        box_of(what, CreatePolyPolygonRgn(pts, counts, 2, WINDING));
    }
}

/* StretchDIBits of a 4 by 2 DIB with its destination at or of `v`. */
static void stretches(void)
{
    static DWORD header[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static DWORD pixels[8] = {0xFF, 0xFF00, 0xFF0000, 0, 0xFF, 0xFF00, 0xFF0000, 0};
    static const LONG sizes[] = {4464, 8191, 8192, 10000, 16383, 16384, 16385, 20000, -10,
                                 -4464, -8192, -16383, -16384, -20000, 65536 + 16383,
                                 65536 + 16384};
    static const LONG places[] = {32760, 32759, 32700, 30000, 20000, 16384, 16383, -32768,
                                  -32760, -20000, -16385};
    char what[120];
    LONG v;
    int i, k;
    DWORD err;
    for (i = 0; i < (int)(sizeof sizes / sizeof *sizes); i++) {
        v = sizes[i];
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10, 10, v, 4, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        err = GetLastError();
        wsprintfA(what, "StretchDIBits at 10,10, %ld by 4", v);
        drawn(what, k, err);
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10, 10, 8, v, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        err = GetLastError();
        wsprintfA(what, "StretchDIBits at 10,10, 8 by %ld", v);
        drawn(what, k, err);
    }
    for (i = 0; i < (int)(sizeof places / sizeof *places); i++) {
        v = places[i];
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, v, 10, 8, 4, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        err = GetLastError();
        wsprintfA(what, "StretchDIBits at %ld,10, 8 by 4", v);
        drawn(what, k, err);
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10, v, 8, 4, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        err = GetLastError();
        wsprintfA(what, "StretchDIBits at 10,%ld, 8 by 4", v);
        drawn(what, k, err);
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, v, 10, 4, 2, 0, 0, 4, 2, pixels, (BITMAPINFO *)header,
                          DIB_RGB_COLORS, SRCCOPY);
        err = GetLastError();
        wsprintfA(what, "StretchDIBits at %ld,10, its size", v);
        drawn(what, k, err);
    }
}

/* The mapping records' values in 16 bits: SETWINDOWEXTEX and the rest
 * under MM_ANISOTROPIC with `v`, then a square of 10,10-51,51, played
 * by PlayEnhMetaFile into 0,0-100,100 of a frame of 100 by 100. */
static DWORD emf[256];
static void mapping_record2(int type, LONG vx, LONG vy);
static void mapping_record(int type, LONG v)
{
    mapping_record2(type, v, v);
}

static void mapping_record2(int type, LONG vx, LONG vy)
{
    static const DWORD tail[] = {37, 12, 0x80000008, 37, 12, 0x80000004, 43, 24, 10, 10, 51, 51,
                                 14, 20, 0, 16, 20};
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    HENHMETAFILE e;
    RECT rc;
    char what[100];
    DWORD at = 25, i;
    int k;
    memset(emf, 0, sizeof emf);
    emf[at++] = 17, emf[at++] = 12, emf[at++] = 8;
    emf[at++] = type, emf[at++] = 16, emf[at++] = vx, emf[at++] = vy;
    for (i = 0; i < sizeof tail / sizeof *tail; i++)
        emf[at++] = tail[i];
    h->iType = 1;
    h->nSize = 100;
    h->rclBounds.right = h->rclBounds.bottom = 99;
    h->rclFrame.right = h->rclFrame.bottom = 5000;
    h->dSignature = 0x464D4520;
    h->nVersion = 0x10000;
    h->nBytes = at * 4;
    h->nRecords = 7;
    h->nHandles = 1;
    h->szlDevice.cx = 640;
    h->szlDevice.cy = 400;
    h->szlMillimeters.cx = 320;
    h->szlMillimeters.cy = 200;
    e = SetEnhMetaFileBits(at * 4, (BYTE *)emf);
    SetRect(&rc, 0, 0, 100, 100);
    clear();
    SetLastError(0);
    k = PlayEnhMetaFile(dc, e, &rc);
    if (vx == vy)
        wsprintfA(what, "record %d of %ld, then a square", type, vx);
    else
        wsprintfA(what, "record %d of %ld,%ld, then a square", type, vx, vy);
    drawn(what, k, GetLastError());
    DeleteEnhMetaFile(e);
}

/* SCALEWINDOWEXTEX and SCALEVIEWPORTEXTEX records from extents of 3,
 * then a square: whether the record plays, and where the square is. */
static void scale_records(void)
{
    static const LONG by[][2] = {{20000, 1}, {3, 0}, {-3, 0}, {65540, 2}, {3, 65536}, {65536, 1}};
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    HENHMETAFILE e;
    RECT rc;
    DWORD at;
    int t, i;
    for (t = 31; t <= 32; t++)
        for (i = 0; i < (int)(sizeof by / sizeof *by); i++) {
            memset(emf, 0, sizeof emf);
            at = 25;
            emf[at++] = 17, emf[at++] = 12, emf[at++] = 8;
            emf[at++] = 9, emf[at++] = 16, emf[at++] = 3, emf[at++] = 3;
            emf[at++] = 11, emf[at++] = 16, emf[at++] = 3, emf[at++] = 3;
            emf[at++] = t, emf[at++] = 24, emf[at++] = by[i][0], emf[at++] = by[i][1];
            emf[at++] = by[i][0], emf[at++] = by[i][1];
            /* Then a black square of 3 logical units from 3,3. */
            emf[at++] = 37, emf[at++] = 12, emf[at++] = 0x80000008;
            emf[at++] = 37, emf[at++] = 12, emf[at++] = 0x80000004;
            emf[at++] = 43, emf[at++] = 24, emf[at++] = 3, emf[at++] = 3, emf[at++] = 6;
            emf[at++] = 6;
            emf[at++] = 14, emf[at++] = 20, emf[at++] = 0, emf[at++] = 16, emf[at++] = 20;
            h->iType = 1;
            h->nSize = 100;
            h->rclBounds.right = h->rclBounds.bottom = 99;
            h->rclFrame.right = h->rclFrame.bottom = 5000;
            h->dSignature = 0x464D4520;
            h->nVersion = 0x10000;
            h->nBytes = at * 4;
            h->nRecords = 8;
            h->nHandles = 1;
            h->szlDevice.cx = 640;
            h->szlDevice.cy = 400;
            h->szlMillimeters.cx = 320;
            h->szlMillimeters.cy = 200;
            e = SetEnhMetaFileBits(at * 4, (BYTE *)emf);
            SetRect(&rc, 0, 0, 100, 100);
            {
                char what[80];
                int k;
                clear();
                SetLastError(0);
                k = PlayEnhMetaFile(dc, e, &rc);
                wsprintfA(what, "record %d of 3 by %ld/%ld, then a square", t, by[i][0], by[i][1]);
                drawn(what, k, GetLastError());
            }
            DeleteEnhMetaFile(e);
        }
}

static void records(void)
{
    static const LONG values[] = {1, 2, 100, 1000, 10000, 16384, 20000, 30000, 32767, -1, -100,
                                  -10000, -20000, -32767, -32768};
    int i, t;
    for (t = 9; t <= 12; t++)
        for (i = 0; i < (int)(sizeof values / sizeof *values); i++)
            mapping_record(t, values[i]);
    for (t = 9; t <= 12; t++) {
        mapping_record2(t, -32768, 1);
        mapping_record2(t, 1, -32768);
    }
}

/* A palette of four colours realized in the background of a window
 * whose foreground palette took every free entry: the colour each
 * PALETTEINDEX draws, and RealizePalette's answer. */
static void palettes(void)
{
    static DWORD fill[2 + 236];
    static DWORD four[1 + 8] = {0x300 | 8 << 16, 0x00102030, 0x00405060, 0x00708090,
                                0x00A0B0C0, 0x00000000, 0x00FFFFFF, 0x000000FF, 0x00808080};
    HDC screen = GetDC(0), mem;
    HWND w;
    HDC wdc;
    HPALETTE p1, p2, old;
    HBITMAP b;
    DEVMODEA dm;
    char line[300];
    int i, k, n;
    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmBitsPerPel = 8;
    dm.dmFields = DM_BITSPERPEL;
    k = ChangeDisplaySettingsA(&dm, 0);
    put("ChangeDisplaySettings to 8 bits: %d, now %d", k, GetDeviceCaps(screen, BITSPIXEL));
    ReleaseDC(0, screen);
    w = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 300, 0, 0,
                        GetModuleHandleA(0), 0);
    SetForegroundWindow(w);
    wdc = GetDC(w);
    fill[0] = 0x300 | 236 << 16;
    for (i = 0; i < 236; i++)
        fill[1 + i] = (DWORD)(10 + i) | 0x55 << 8 | (DWORD)(245 - i) << 16;
    p1 = CreatePalette((LOGPALETTE *)fill);
    p2 = CreatePalette((LOGPALETTE *)four);
    for (n = 0; n < 3; n++) {
        old = SelectPalette(wdc, p1, FALSE);
        k = RealizePalette(wdc);
        put("fill palette realized: %d", k);
        SelectPalette(wdc, p2, n != 2);
        k = RealizePalette(wdc);
        wsprintfA(line, "four colours %s: %d, PALETTEINDEX draws",
                  n == 2 ? "in the foreground" : n ? "in the background again"
                                                   : "in the background", k);
        for (i = 0; i < 8; i++) {
            HBRUSH br = CreateSolidBrush(PALETTEINDEX(i)), was = SelectObject(wdc, br);
            PatBlt(wdc, 10 + i * 4, 10, 4, 4, PATCOPY);
            SelectObject(wdc, was);
            DeleteObject(br);
            wsprintfA(line + lstrlenA(line), " %06lX", GetPixel(wdc, 11 + i * 4, 11));
        }
        put("%s, nearest index of 0x708090 %u", line, GetNearestPaletteIndex(p2, 0x908070));
        wsprintfA(line, "  pens and SetPixel of PALETTEINDEX draw");
        for (i = 0; i < 4; i++) {
            HPEN pen = CreatePen(PS_SOLID, 1, PALETTEINDEX(i)), was = SelectObject(wdc, pen);
            MoveToEx(wdc, 10 + i * 4, 20, 0);
            LineTo(wdc, 14 + i * 4, 20);
            SelectObject(wdc, was);
            DeleteObject(pen);
            SetPixel(wdc, 10 + i * 4, 30, PALETTEINDEX(i));
            wsprintfA(line + lstrlenA(line), " %06lX/%06lX", GetPixel(wdc, 11 + i * 4, 20),
                      GetPixel(wdc, 10 + i * 4, 30));
        }
        wsprintfA(line + lstrlenA(line), ", PALETTERGB pens and SetPixel");
        for (i = 0; i < 4; i++) {
            HPEN pen = CreatePen(PS_SOLID, 1, 0x02000000 | four[1 + i]), was = SelectObject(wdc, pen);
            MoveToEx(wdc, 10 + i * 4, 50, 0);
            LineTo(wdc, 14 + i * 4, 50);
            SelectObject(wdc, was);
            DeleteObject(pen);
            SetPixel(wdc, 10 + i * 4, 60, 0x02000000 | four[1 + i]);
            wsprintfA(line + lstrlenA(line), " %06lX/%06lX", GetPixel(wdc, 11 + i * 4, 50),
                      GetPixel(wdc, 10 + i * 4, 60));
        }
        wsprintfA(line + lstrlenA(line), ", PALETTERGB brushes");
        for (i = 0; i < 4; i++) {
            HBRUSH br = CreateSolidBrush(0x02000000 | four[1 + i]), was = SelectObject(wdc, br);
            PatBlt(wdc, 10 + i * 4, 40, 4, 4, PATCOPY);
            SelectObject(wdc, was);
            DeleteObject(br);
            wsprintfA(line + lstrlenA(line), " %06lX", GetPixel(wdc, 11 + i * 4, 41));
        }
        put("%s", line);
        if (n == 0) {
            /* The same in a bitmap of the screen's format, the palette
             * in the background there too. */
            HDC m = CreateCompatibleDC(wdc);
            HBITMAP b = CreateCompatibleBitmap(wdc, 64, 64), ob = SelectObject(m, b);
            HPALETTE op = SelectPalette(m, p2, TRUE);
            k = RealizePalette(m);
            wsprintfA(line, "  in a bitmap of the screen's format: %d, brushes, pens/SetPixel", k);
            for (i = 0; i < 4; i++) {
                HBRUSH br = CreateSolidBrush(PALETTEINDEX(i)), was = SelectObject(m, br);
                HPEN pen = CreatePen(PS_SOLID, 1, PALETTEINDEX(i)), wp = SelectObject(m, pen);
                PatBlt(m, i * 4, 0, 4, 4, PATCOPY);
                MoveToEx(m, i * 4, 10, 0);
                LineTo(m, 4 + i * 4, 10);
                SetPixel(m, i * 4, 20, PALETTEINDEX(i));
                SelectObject(m, was);
                SelectObject(m, wp);
                DeleteObject(br);
                DeleteObject(pen);
                wsprintfA(line + lstrlenA(line), " %06lX %06lX/%06lX", GetPixel(m, 1 + i * 4, 1),
                          GetPixel(m, 1 + i * 4, 10), GetPixel(m, i * 4, 20));
            }
            put("%s", line);
            SelectPalette(m, op, TRUE);
            SelectObject(m, ob);
            DeleteObject(b);
            DeleteDC(m);
        }
        SelectPalette(wdc, old, FALSE);
        UnrealizeObject(p2);
    }
    /* The same in a memory DC of the screen's format. */
    mem = CreateCompatibleDC(wdc);
    b = CreateCompatibleBitmap(wdc, 64, 64);
    SelectObject(mem, b);
    SelectPalette(mem, p2, TRUE);
    k = RealizePalette(mem);
    wsprintfA(line, "four colours in a memory DC: %d, PALETTEINDEX draws", k);
    for (i = 0; i < 8; i++) {
        HBRUSH br = CreateSolidBrush(PALETTEINDEX(i)), was = SelectObject(mem, br);
        PatBlt(mem, i * 4, 0, 4, 4, PATCOPY);
        SelectObject(mem, was);
        DeleteObject(br);
        wsprintfA(line + lstrlenA(line), " %06lX", GetPixel(mem, 1 + i * 4, 1));
    }
    put("%s", line);
    DeleteDC(mem);
    DeleteObject(b);
    ReleaseDC(w, wdc);
    DestroyWindow(w);
    DeleteObject(p1);
    DeleteObject(p2);
    dm.dmBitsPerPel = 16;
    k = ChangeDisplaySettingsA(&dm, 0);
    put("ChangeDisplaySettings to 16 bits: %d", k);
}


/* The shapes' limits, each found by halving: the last value of `lo`'s
 * side that works, `lo` working and `hi` failing. */
static int shape_ok(int kind, LONG a, LONG b, LONG c, LONG d, LONG e)
{
    HRGN r = kind == 0 ? CreateEllipticRgn(a, b, c, d) : CreateRoundRectRgn(a, b, c, d, e, e);
    if (r)
        DeleteObject(r);
    return r != 0;
}

static int stretch_ok(LONG x, LONG y, LONG w, LONG h, LONG sw, LONG sh)
{
    static DWORD header[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static DWORD pixels[8] = {0xFF, 0xFF00, 0xFF0000, 0, 0xFF, 0xFF00, 0xFF0000, 0};
    return StretchDIBits(dc, x, y, w, h, 0, 0, sw, sh, pixels, (BITMAPINFO *)header,
                         DIB_RGB_COLORS, SRCCOPY) != 0;
}

/* kind 0 ellipse, 1 round rectangle, 2 StretchDIBits; `what` picks
 * which argument moves. */
static int works(int kind, int what, LONG v, LONG p)
{
    if (kind == 2)
        switch (what) {
        case 0: return stretch_ok(10, 10, v, 4, p, 2);
        case 1: return stretch_ok(10, 10, 8, v, 4, p);
        case 2: return stretch_ok(10, 10, -v, 4, p, 2);
        case 3: return stretch_ok(10, 10, 8, -v, 4, p);
        case 4: return stretch_ok(v, 10, p, 4, 4, 2);
        default: return stretch_ok(10, v, 8, p, 4, 2);
        }
    switch (what) {
    case 0: return shape_ok(kind, 0, 0, v, p, p);
    case 1: return shape_ok(kind, 0, 0, p, v, p);
    case 2: return shape_ok(kind, v, 0, v + p, 10, 4);
    case 3: return shape_ok(kind, 0, v, 10, v + p, 4);
    case 4: return shape_ok(kind, -v, 0, -v + p, 10, 4);
    default: return shape_ok(kind, 0, 0, 20000, 10, v);
    }
}

static void edge(const char *name, int kind, int what, LONG p, LONG lo, LONG hi)
{
    int a = works(kind, what, lo, p), b = works(kind, what, hi, p);
    if (!a || b) {
        put("%s, %ld: %ld works %d, %ld works %d", name, p, lo, a, hi, b);
        return;
    }
    while (hi - lo > 1) {
        LONG mid = lo + (hi - lo) / 2;
        if (works(kind, what, mid, p))
            lo = mid;
        else
            hi = mid;
    }
    put("%s, %ld: last %ld, first failing %ld", name, p, lo, hi);
}

static void limits(void)
{
    static const LONG ps[] = {1, 2, 10, 100, 1000, 5000};
    int i, k;
    for (k = 0; k < 2; k++) {
        const char *s = k ? "CreateRoundRectRgn" : "CreateEllipticRgn";
        char n[80];
        for (i = 0; i < 6; i++) {
            wsprintfA(n, "%s 0,0-w,h, w by h", s);
            edge(n, k, 0, ps[i], 10, 40000);
            wsprintfA(n, "%s 0,0-w,h, h by w", s);
            edge(n, k, 1, ps[i], 10, 40000);
            wsprintfA(n, "%s x,0-x+w,10, x by w", s);
            edge(n, k, 2, ps[i], 0, 40000);
            wsprintfA(n, "%s 0,y-10,y+h, y by h", s);
            edge(n, k, 3, ps[i], 0, 40000);
            wsprintfA(n, "%s -x,0-(-x+w),10, x by w", s);
            edge(n, k, 4, ps[i], 0, 40000);
        }
    }
    for (i = 1; i <= 4; i++) {
        edge("StretchDIBits width of p wide", 2, 0, i, 4, 40000);
        edge("StretchDIBits -width of p wide", 2, 2, i, 4, 40000);
        edge("StretchDIBits x, p wide", 2, 4, i, 0, 40000);
    }
    for (i = 1; i <= 2; i++) {
        edge("StretchDIBits height of p high", 2, 1, i, 4, 40000);
        edge("StretchDIBits -height of p high", 2, 3, i, 4, 40000);
        edge("StretchDIBits y, p high", 2, 5, i, 0, 40000);
    }
    edge("StretchDIBits x, p wide", 2, 4, 100, 0, 40000);
    edge("StretchDIBits y, p high", 2, 5, 100, 0, 40000);
}

/* A metafile of a STRETCHDIBITS record of the 4 by 2 DIB at x, 10, 8 by
 * 4, on a device of 1 pixel to a logical unit, played into 0,0-100,100. */
static void dib_record(LONG x)
{
    static DWORD m[128];
    static const DWORD bits[6] = {0xFF0000FF, 0x00FF0000, 0, 0xFF0000FF, 0x00FF0000, 0};
    ENHMETAHEADER *h = (ENHMETAHEADER *)m;
    HENHMETAFILE e;
    RECT rc;
    char what[100];
    DWORD at = 25, r, i;
    int k;
    memset(m, 0, sizeof m);
    r = at;
    m[at++] = 81, m[at++] = 144;
    m[at++] = x, m[at++] = 10, m[at++] = x + 7, m[at++] = 13;
    m[at++] = x, m[at++] = 10, m[at++] = 0, m[at++] = 0, m[at++] = 4, m[at++] = 2;
    m[at++] = 80, m[at++] = 40, m[at++] = 120, m[at++] = 24;
    m[at++] = DIB_RGB_COLORS, m[at++] = SRCCOPY, m[at++] = 8, m[at++] = 4;
    m[at++] = 40, m[at++] = 4, m[at++] = 2, m[at++] = 24 << 16 | 1;
    at += 6;
    for (i = 0; i < 6; i++)
        m[at++] = bits[i];
    (void)r;
    m[at++] = 14, m[at++] = 20, m[at++] = 0, m[at++] = 16, m[at++] = 20;
    h->iType = 1;
    h->nSize = 100;
    h->rclBounds.right = h->rclBounds.bottom = 99;
    h->rclFrame.right = h->rclFrame.bottom = 5000;
    h->dSignature = 0x464D4520;
    h->nVersion = 0x10000;
    h->nBytes = at * 4;
    h->nRecords = 3;
    h->nHandles = 1;
    h->szlDevice.cx = 640;
    h->szlDevice.cy = 400;
    h->szlMillimeters.cx = 320;
    h->szlMillimeters.cy = 200;
    e = SetEnhMetaFileBits(at * 4, (BYTE *)m);
    SetRect(&rc, 0, 0, 100, 100);
    clear();
    SetLastError(0);
    k = PlayEnhMetaFile(dc, e, &rc);
    wsprintfA(what, "STRETCHDIBITS record at %ld,10, 8 by 4, %s", x, e ? "played" : "no metafile");
    drawn(what, k, GetLastError());
    DeleteEnhMetaFile(e);
}

/* Where StretchDIBits leaves error 87: a destination whose far edge is
 * past -32768, one the clip region leaves out, and a STRETCHDIBITS
 * record drawn where none of it shows. And SetWindowExtEx of -32768. */
static void errors(void)
{
    static DWORD header[10] = {40, 4, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0};
    static DWORD pixels[8] = {0xFF, 0xFF00, 0xFF0000, 0, 0xFF, 0xFF00, 0xFF0000, 0};
    static const LONG at[][4] = {{-32760, 10, -8, 4},  {-32760, 10, -9, 4}, {10, -32766, 8, -2},
                                 {10, -32766, 8, -3},  {-32768, 10, 8, 4},  {-32768, 10, -1, 4},
                                 {32767, 10, -8, 4},   {32767, 10, 1, 4},   {32760, 10, 7, 4},
                                 {10, 32764, 8, 3},    {10, 32764, 8, 4},   {10, 10, 8, 4},
                                 {300, 10, 8, 4},      {10, 10, 4, 2}};
    static const LONG ext[][2] = {{-32768, 10}, {10, -32768}, {-32767, 10}, {-32768, -32768}};
    HRGN clip;
    HDC rec;
    HENHMETAFILE e;
    RECT rc;
    SIZE old;
    char what[120];
    int i, k;
    DWORD err;
    for (i = 0; i < (int)(sizeof at / sizeof *at); i++) {
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, at[i][0], at[i][1], at[i][2], at[i][3], 0, 0, 4, 2, pixels,
                          (BITMAPINFO *)header, DIB_RGB_COLORS, SRCCOPY);
        err = GetLastError();
        wsprintfA(what, "StretchDIBits at %ld,%ld, %ld by %ld", at[i][0], at[i][1], at[i][2],
                  at[i][3]);
        drawn(what, k, err);
    }
    clip = CreateRectRgn(100, 100, 120, 120);
    SelectClipRgn(dc, clip);
    for (i = 0; i < 2; i++) {
        clear();
        SetLastError(0);
        k = StretchDIBits(dc, 10 + i * 95, 10 + i * 95, 8, 4, 0, 0, 4, 2, pixels,
                          (BITMAPINFO *)header, DIB_RGB_COLORS, SRCCOPY);
        err = GetLastError();
        wsprintfA(what, "StretchDIBits clipped to 100,100-120,120, at %d,%d, 8 by 4", 10 + i * 95,
                  10 + i * 95);
        drawn(what, k, err);
    }
    SelectClipRgn(dc, 0);
    DeleteObject(clip);
    for (i = 0; i < 9; i++) {
        /* At 32764 and over, the far edge passes 32767. */
        static const LONG xs[] = {10, 300, 30000, 32760, 32764, 32767, 40000, 65546, -40000};
        dib_record(xs[i]);
    }
    SetMapMode(dc, MM_ANISOTROPIC);
    for (i = 0; i < (int)(sizeof ext / sizeof *ext); i++) {
        SetWindowExtEx(dc, 1, 1, 0);
        SetLastError(0);
        k = SetWindowExtEx(dc, ext[i][0], ext[i][1], 0);
        err = GetLastError();
        GetWindowExtEx(dc, &old);
        put("SetWindowExtEx %ld,%ld: %d err %lu, extent %ld,%ld", ext[i][0], ext[i][1], k, err,
            old.cx, old.cy);
        SetLastError(0);
        k = SetViewportExtEx(dc, ext[i][0], ext[i][1], 0);
        err = GetLastError();
        GetViewportExtEx(dc, &old);
        put("SetViewportExtEx %ld,%ld: %d err %lu, extent %ld,%ld", ext[i][0], ext[i][1], k, err,
            old.cx, old.cy);
        SetViewportExtEx(dc, 1, 1, 0);
    }
    for (i = 0; i < 9; i++) {
        /* From an extent of 3 or -3, by n / d: overflows and a 0. */
        static const LONG by[9][3] = {{3, 20000, 1},  {3, -20000, 1}, {-3, 20000, 1},
                                      {3, 3, 0},      {-3, 3, 0},     {3, -3, 0},
                                      {3, 0, 0},      {3, 32767, 2},  {-3, 32767, 3}};
        SetWindowExtEx(dc, by[i][0], by[i][0], 0);
        k = ScaleWindowExtEx(dc, by[i][1], by[i][2], by[i][1], by[i][2], 0);
        GetWindowExtEx(dc, &old);
        put("ScaleWindowExtEx of %ld by %ld/%ld: %d, extent %ld,%ld", by[i][0], by[i][1],
            by[i][2], k, old.cx, old.cy);
    }
    for (i = 0; i < 8; i++) {
        static const LONG by[4][2] = {{65536, 1}, {65540, 2}, {3, 65536}, {1, 65539}};
        LONG n = by[i / 2][0], d = by[i / 2][1];
        SetWindowExtEx(dc, 3, 3, 0);
        SetViewportExtEx(dc, 3, 3, 0);
        k = i & 1 ? ScaleViewportExtEx(dc, n, d, n, d, 0) : ScaleWindowExtEx(dc, n, d, n, d, 0);
        GetWindowExtEx(dc, &old);
        wsprintfA(what, "Scale%sExtEx of 3 by %ld/%ld: %d, window extent %ld,%ld",
                  i & 1 ? "Viewport" : "Window", n, d, k, old.cx, old.cy);
        GetViewportExtEx(dc, &old);
        put("%s, viewport extent %ld,%ld", what, old.cx, old.cy);
    }
    SetViewportExtEx(dc, 1, 1, 0);
    SetWindowExtEx(dc, 1, 1, 0);
    SetMapMode(dc, MM_TEXT);
}

void start(void)
{
    BITMAPINFO bi;
    HBITMAP bitmap;
    file = CreateFileA("C:\\EMFPRB\\EMF16.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                       CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX", GetVersion());
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = SIDE;
    bi.bmiHeader.biHeight = -SIDE;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    dc = CreateCompatibleDC(0);
    bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&bits, 0, 0);
    SelectObject(dc, bitmap);
    errors();
    limits();
    regions();
    stretches();
    records();
    scale_records();
    palettes();
    put("done");
    CloseHandle(file);
    ExitProcess(0);
}

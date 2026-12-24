/* What CreateMetaFileA's DC records and answers for each drawing call,
 * CloseMetaFile, CopyMetaFileA, SetWinMetaFileBits and
 * GetEnhMetaFilePaletteEntries, on Windows 98 SE. For each call, in a
 * metafile of its own, the log has what the call returned and then the
 * records: function, size in words and parameters in hex. Writes
 * C:\PRB\WMFREC.TXT. */
#include <windows.h>

static const char file[] = "C:\\PRB\\WMFREC.TXT";
static BYTE bits[16384];

static void put(const char *fmt, ...)
{
    char buf[1000];
    DWORD n;
    HANDLE h;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    lstrcatA(buf, "\r\n");
    h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, buf, lstrlenA(buf), &n, NULL);
    CloseHandle(h);
}

static void clear(void *at, unsigned size)
{
    volatile BYTE *p = at;
    while (size--)
        *p++ = 0;
}

/* How many of a record's parameters the log gets: fewer for the records
   that hold an icon of Windows' or bytes that nothing set. */
static UINT shown = 57;

/* The header's words and each record of the `size` bytes at `bits`. */
static void records(UINT size, int header)
{
    const WORD *w = (const WORD *)bits;
    UINT words = size / 2, at = 9, i;
    char buf[900];
    if (header) {
        int n = 0;
        for (i = 0; i < 9 && i < words; ++i)
            n += wsprintfA(buf + n, " %04X", w[i]);
        put("    header%s, %u bytes", buf, size);
    }
    while (at + 3 <= words) {
        DWORD len = w[at] | (DWORD)w[at + 1] << 16;
        int n = 0;
        if (!w[at + 2] || len < 3 || at + len > words)
            break;
        buf[0] = 0;
        for (i = 3; i < len && i < 3 + shown; ++i)
            n += wsprintfA(buf + n, " %04X", w[at + i]);
        put("    %04X, %lu:%s", w[at + 2], len, buf);
        at += len;
    }
}

static HDC screen, memory;
static HBITMAP bitmap;
static HPEN pen;
static HBRUSH brush, hatched, pattern;
static HFONT font;
static HRGN region;
static HPALETTE palette;
static BITMAPINFO info = {{sizeof(BITMAPINFOHEADER), 4, 2, 1, 24, BI_RGB}};
static const BYTE pixels[24] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
    20, 21, 22, 23, 24};
static const POINT points[5] = {{1, 2}, {30, 4}, {5, 60}, {7, 8}, {90, 91}};
static const int counts[2] = {3, 2};
static const POINT closed[7] = {{1, 2}, {30, 4}, {5, 60}, {1, 2}, {7, 8}, {90, 91}, {7, 8}};
static const int closed_counts[2] = {4, 3};
static const RECT box = {3, 4, 50, 60};
static const INT widths[3] = {9, 10, 11};

/* Makes the call `which` on `dc` and gives its name and result; NULL
   after the last. */
static const char *call(int which, HDC dc, LONG *r)
{
    SIZE s = {-1, -1};
    POINT p = {-1, -1};
    HGDIOBJ old;
#define CASE(n, text, e) \
    case n: \
        *r = (LONG)(e); \
        return text;
    switch (which) {
        CASE(0, "nothing", 0)
        CASE(1, "SetMapMode 8", SetMapMode(dc, MM_ANISOTROPIC))
        CASE(2, "SetWindowOrgEx", SetWindowOrgEx(dc, 5, 6, &p) | p.x << 8)
        CASE(3, "SetWindowExtEx", SetWindowExtEx(dc, 100, 200, &s) | s.cx << 8)
        CASE(4, "SetViewportOrgEx", SetViewportOrgEx(dc, 7, 8, &p) | p.x << 8)
        CASE(5, "SetViewportExtEx", SetViewportExtEx(dc, 300, 400, &s) | s.cx << 8)
        CASE(6, "OffsetWindowOrgEx", OffsetWindowOrgEx(dc, 1, 2, NULL))
        CASE(7, "OffsetViewportOrgEx", OffsetViewportOrgEx(dc, 1, 2, NULL))
        CASE(8, "ScaleWindowExtEx", ScaleWindowExtEx(dc, 1, 2, 3, 4, NULL))
        CASE(9, "ScaleViewportExtEx", ScaleViewportExtEx(dc, 1, 2, 3, 4, NULL))
        CASE(10, "SaveDC", SaveDC(dc))
        CASE(11, "SaveDC, RestoreDC -1", (SaveDC(dc), RestoreDC(dc, -1)))
        CASE(12, "RestoreDC with nothing saved", RestoreDC(dc, -1))
        CASE(13, "SetBkMode", SetBkMode(dc, TRANSPARENT))
        CASE(14, "SetBkColor", SetBkColor(dc, 0x112233))
        CASE(15, "SetTextColor", SetTextColor(dc, 0x445566))
        CASE(16, "SetTextAlign", SetTextAlign(dc, TA_CENTER))
        CASE(17, "SetROP2", SetROP2(dc, R2_XORPEN))
        CASE(18, "SetPolyFillMode", SetPolyFillMode(dc, WINDING))
        CASE(19, "SetStretchBltMode", SetStretchBltMode(dc, COLORONCOLOR))
        CASE(20, "SetTextCharacterExtra", SetTextCharacterExtra(dc, 2))
        CASE(21, "SetTextJustification", SetTextJustification(dc, 10, 2))
        CASE(22, "SetMapperFlags", SetMapperFlags(dc, 1))
        CASE(23, "MoveToEx", MoveToEx(dc, 11, 12, &p) | p.x << 8)
        CASE(24, "LineTo", LineTo(dc, 13, 14))
        CASE(25, "Rectangle", Rectangle(dc, 1, 2, 30, 40))
        CASE(26, "RoundRect", RoundRect(dc, 1, 2, 30, 40, 5, 6))
        CASE(27, "Ellipse", Ellipse(dc, 1, 2, 30, 40))
        CASE(28, "Arc", Arc(dc, 1, 2, 30, 40, 5, 6, 7, 8))
        CASE(29, "Chord", Chord(dc, 1, 2, 30, 40, 5, 6, 7, 8))
        CASE(30, "Pie", Pie(dc, 1, 2, 30, 40, 5, 6, 7, 8))
        CASE(31, "Polygon", Polygon(dc, points, 3))
        CASE(32, "Polyline", Polyline(dc, points, 3))
        CASE(33, "PolyPolygon", PolyPolygon(dc, points, counts, 2))
        CASE(34, "PolylineTo", PolylineTo(dc, points, 3))
        CASE(35, "PolyBezier", PolyBezier(dc, points, 4))
        CASE(36, "PatBlt", PatBlt(dc, 1, 2, 30, 40, PATCOPY))
        CASE(37, "BitBlt from memory", BitBlt(dc, 1, 2, 4, 2, memory, 0, 0, SRCCOPY))
        CASE(38, "BitBlt with no source", BitBlt(dc, 1, 2, 4, 2, NULL, 0, 0, BLACKNESS))
        CASE(39, "StretchBlt from memory",
            StretchBlt(dc, 1, 2, 8, 4, memory, 0, 0, 4, 2, SRCCOPY))
        CASE(40, "StretchDIBits",
            StretchDIBits(
                dc, 1, 2, 8, 4, 0, 0, 4, 2, pixels, &info, DIB_RGB_COLORS, SRCCOPY))
        CASE(41, "SetDIBitsToDevice",
            SetDIBitsToDevice(
                dc, 1, 2, 4, 2, 0, 0, 0, 2, pixels, &info, DIB_RGB_COLORS))
        CASE(42, "SetPixel", SetPixel(dc, 1, 2, 0x778899))
        CASE(43, "SetPixelV", SetPixelV(dc, 1, 2, 0x778899))
        CASE(44, "FloodFill", FloodFill(dc, 1, 2, 0x10203))
        CASE(45, "ExtFloodFill", ExtFloodFill(dc, 1, 2, 0x10203, FLOODFILLSURFACE))
        CASE(46, "TextOutA", TextOutA(dc, 1, 2, "Odd", 3))
        CASE(47, "ExtTextOutA, no box", ExtTextOutA(dc, 1, 2, 0, NULL, "Even", 4, NULL))
        CASE(48, "ExtTextOutA, box and widths",
            ExtTextOutA(dc, 1, 2, ETO_OPAQUE | ETO_CLIPPED, &box, "Odd", 3, widths))
        CASE(49, "ExtTextOutA, only a box", ExtTextOutA(dc, 0, 0, ETO_OPAQUE, &box, "", 0, NULL))
        CASE(50, "TextOutW", TextOutW(dc, 1, 2, L"Odd", 3))
        CASE(51, "DrawTextA", DrawTextA(dc, "Text", 4, (RECT *)&box, DT_SINGLELINE | DT_NOCLIP))
        CASE(52, "FillRect", FillRect(dc, &box, brush))
        CASE(53, "FrameRect", FrameRect(dc, &box, brush))
        CASE(54, "InvertRect", InvertRect(dc, &box))
        CASE(55, "FillRgn", FillRgn(dc, region, brush))
        CASE(56, "FrameRgn", FrameRgn(dc, region, brush, 1, 2))
        CASE(57, "PaintRgn", PaintRgn(dc, region))
        CASE(58, "InvertRgn", InvertRgn(dc, region))
        CASE(59, "SelectClipRgn", SelectClipRgn(dc, region))
        CASE(60, "SelectClipRgn none", SelectClipRgn(dc, NULL))
        CASE(61, "ExtSelectClipRgn", ExtSelectClipRgn(dc, region, RGN_AND))
        CASE(62, "IntersectClipRect", IntersectClipRect(dc, 1, 2, 30, 40))
        CASE(63, "ExcludeClipRect", ExcludeClipRect(dc, 1, 2, 30, 40))
        CASE(64, "OffsetClipRgn", OffsetClipRgn(dc, 1, 2))
        CASE(65, "SelectPalette", SelectPalette(dc, palette, FALSE) != 0)
        CASE(66, "SelectPalette, RealizePalette",
            (SelectPalette(dc, palette, FALSE), RealizePalette(dc)))
        CASE(67, "Escape MFCOMMENT", Escape(dc, 15, 4, "note", NULL))
        CASE(68, "GetTextExtentPoint32A", GetTextExtentPoint32A(dc, "Text", 4, &s) | s.cx << 8)
        CASE(69, "GetCurrentPositionEx", GetCurrentPositionEx(dc, &p) | p.x << 8)
        CASE(70, "GetWindowOrgEx", GetWindowOrgEx(dc, &p) | p.x << 8)
        CASE(71, "GetViewportExtEx", GetViewportExtEx(dc, &s) | s.cx << 8)
        CASE(72, "GetMapMode", GetMapMode(dc))
        CASE(73, "GetBkColor", GetBkColor(dc))
        CASE(74, "GetPixel", GetPixel(dc, 0, 0))
        CASE(75, "GetClipBox", GetClipBox(dc, (RECT *)bits))
        CASE(76, "GetCurrentObject pen", GetCurrentObject(dc, OBJ_PEN) != 0)
        CASE(77, "CreateCompatibleDC", CreateCompatibleDC(dc) != 0)
        CASE(78, "CreateCompatibleBitmap", CreateCompatibleBitmap(dc, 4, 4) != 0)
        CASE(79, "LPtoDP", LPtoDP(dc, &p, 1) | p.x << 8)
        CASE(80, "GetTextMetricsA", GetTextMetricsA(dc, (TEXTMETRICA *)bits))
    case 81: /* a pen selected, drawn with, deselected and deleted */
        old = SelectObject(dc, pen);
        LineTo(dc, 1, 1);
        *r = SelectObject(dc, old) == pen;
        return "a pen selected and the old one back";
    case 82:
        old = SelectObject(dc, pen);
        SelectObject(dc, brush);
        SelectObject(dc, hatched);
        SelectObject(dc, pattern);
        SelectObject(dc, font);
        SelectObject(dc, pen);
        *r = old != NULL;
        return "a pen, three brushes, a font and the pen again";
    case 83: {
        HPEN gone = CreatePen(PS_SOLID, 1, 1), next;
        SelectObject(dc, gone);
        SelectObject(dc, GetStockObject(BLACK_PEN));
        *r = DeleteObject(gone);
        next = CreatePen(PS_DASH, 0, 2);
        SelectObject(dc, next);
        SelectObject(dc, GetStockObject(BLACK_PEN));
        DeleteObject(next);
        return "a pen deleted, then another";
    }
        CASE(84, "SelectObject region", SelectObject(dc, region))
        CASE(85, "SelectObject bitmap", SelectObject(dc, bitmap))
        CASE(86, "BeginPath", BeginPath(dc))
        CASE(87, "SetArcDirection", SetArcDirection(dc, AD_CLOCKWISE))
        CASE(88, "DrawEdge", DrawEdge(dc, (RECT *)&box, EDGE_RAISED, BF_RECT))
        CASE(89, "DrawIcon", DrawIcon(dc, 1, 2, LoadIconA(NULL, (LPCSTR)IDI_APPLICATION)))
        CASE(90, "PlayMetaFile of another", 0)
        CASE(91, "PolyPolygon of closed polygons", PolyPolygon(dc, closed, closed_counts, 2))
    }
    return NULL;
}

static void each(void)
{
    int i;
    for (i = 0;; ++i) {
        HDC dc = CreateMetaFileA(NULL);
        HMETAFILE m;
        LONG r = 0;
        const char *name;
        DWORD error;
        SetLastError(1234);
        name = call(i, dc, &r);
        error = GetLastError();
        if (i == 90) { /* a metafile played into another */
            HDC other = CreateMetaFileA(NULL);
            HMETAFILE inner;
            Rectangle(other, 1, 2, 3, 4);
            inner = CloseMetaFile(other);
            r = PlayMetaFile(dc, inner);
            DeleteMetaFile(inner);
        }
        m = CloseMetaFile(dc);
        if (!name)
            break;
        put("  %s: %lX, error %lu", name, r, error);
        clear(bits, sizeof(bits));
        shown = i == 82 || i == 89 ? 26 : 57;
        records(GetMetaFileBitsEx(m, sizeof(bits), bits), i == 0 || i == 82 || i == 40);
        shown = 57;
        DeleteMetaFile(m);
    }
}

static void caps(void)
{
    static const int which[] = {DRIVERVERSION, TECHNOLOGY, HORZSIZE, VERTSIZE, HORZRES, VERTRES,
        BITSPIXEL, PLANES, NUMBRUSHES, NUMPENS, NUMFONTS, NUMCOLORS, CURVECAPS, LINECAPS,
        POLYGONALCAPS, TEXTCAPS, CLIPCAPS, RASTERCAPS, ASPECTX, LOGPIXELSX, LOGPIXELSY,
        SIZEPALETTE};
    HDC dc = CreateMetaFileA(NULL);
    int i;
    put("- the DC");
    put("  type %lu, handle %d", GetObjectType(dc), dc != NULL);
    for (i = 0; i < sizeof(which) / sizeof(which[0]); ++i)
        put("  GetDeviceCaps %d: %d", which[i], GetDeviceCaps(dc, which[i]));
    SetLastError(1234);
    put("  DeleteDC: %d, error %lu", DeleteDC(dc), GetLastError());
    put("  its type then %lu", GetObjectType(dc));
    CloseMetaFile(dc);
}

static UINT on_disk(const char *name)
{
    HANDLE h = CreateFileA(name, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    DWORD n = 0;
    clear(bits, sizeof(bits));
    if (h == INVALID_HANDLE_VALUE) {
        put("    no such file");
        return 0;
    }
    ReadFile(h, bits, sizeof(bits), &n, NULL);
    CloseHandle(h);
    return n;
}

static void handles(void)
{
    HDC dc;
    HMETAFILE m, copy;
    put("- closing and copying");
    dc = CreateMetaFileA(NULL);
    Rectangle(dc, 1, 2, 3, 4);
    m = CloseMetaFile(dc);
    put("  type of the metafile %lu, of the DC %lu", GetObjectType(m), GetObjectType(dc));
    SetLastError(1234);
    put("  CloseMetaFile again: %d, error %lu", CloseMetaFile(dc) != NULL, GetLastError());
    SetLastError(1234);
    put("  CloseMetaFile of a memory DC: %d, error %lu", CloseMetaFile(memory) != NULL,
        GetLastError());
    put("  the memory DC's type then %lu", GetObjectType(memory));
    SetLastError(1234);
    put("  CloseEnhMetaFile of a memory DC: %d, error %lu", CloseEnhMetaFile(memory) != NULL,
        GetLastError());
    copy = CopyMetaFileA(m, NULL);
    put("  CopyMetaFileA to memory: %d, another %d", copy != NULL, copy != m);
    clear(bits, sizeof(bits));
    records(GetMetaFileBitsEx(copy, sizeof(bits), bits), 1);
    DeleteMetaFile(copy);
    copy = CopyMetaFileA(m, "C:\\PRB\\COPY.WMF");
    put("  CopyMetaFileA to a file: %d, type %lu", copy != NULL, GetObjectType(copy));
    records(on_disk("C:\\PRB\\COPY.WMF"), 1);
    clear(bits, sizeof(bits));
    put("  its GetMetaFileBitsEx");
    records(GetMetaFileBitsEx(copy, sizeof(bits), bits), 1);
    DeleteMetaFile(copy);
    SetLastError(1234);
    copy = CopyMetaFileA(m, "C:\\NONE\\COPY.WMF");
    put("  CopyMetaFileA to a missing folder: %d, error %lu", copy != NULL, GetLastError());
    DeleteMetaFile(m);
    SetLastError(1234);
    copy = CopyMetaFileA(m, NULL);
    put("  CopyMetaFileA of a deleted one: %d, error %lu", copy != NULL, GetLastError());

    dc = CreateMetaFileA("C:\\PRB\\MADE.WMF");
    put("  CreateMetaFileA with a file: %d", dc != NULL);
    Rectangle(dc, 1, 2, 3, 4);
    m = CloseMetaFile(dc);
    put("  closed: %d", m != NULL);
    records(on_disk("C:\\PRB\\MADE.WMF"), 1);
    DeleteMetaFile(m);
    put("  after DeleteMetaFile the file has");
    records(on_disk("C:\\PRB\\MADE.WMF"), 1);
    SetLastError(1234);
    dc = CreateMetaFileA("C:\\NONE\\MADE.WMF");
    put("  CreateMetaFileA in a missing folder: %d, error %lu", dc != NULL, GetLastError());
    if (dc)
        put("  closed: %d", CloseMetaFile(dc) != NULL);
}

/* The enhanced metafile's header and records. */
static void enhanced(HENHMETAFILE e, const char *what)
{
    ENHMETAHEADER h;
    PALETTEENTRY pe[8];
    UINT n, at = 0;
    clear(&h, sizeof(h));
    put("  %s: %d, error %lu", what, e != NULL, GetLastError());
    if (!e)
        return;
    GetEnhMetaFileHeader(e, sizeof(h), &h);
    put("    bounds %ld %ld %ld %ld, frame %ld %ld %ld %ld", h.rclBounds.left, h.rclBounds.top,
        h.rclBounds.right, h.rclBounds.bottom, h.rclFrame.left, h.rclFrame.top, h.rclFrame.right,
        h.rclFrame.bottom);
    put("    %lu bytes, %lu records, %u handles, palette %lu, device %ld x %ld, mm %ld x %ld",
        h.nBytes, h.nRecords, h.nHandles, h.nPalEntries, h.szlDevice.cx, h.szlDevice.cy,
        h.szlMillimeters.cx, h.szlMillimeters.cy);
    clear(bits, sizeof(bits));
    n = GetEnhMetaFileBits(e, sizeof(bits), bits);
    while (at + 8 <= n) {
        DWORD *r = (DWORD *)(bits + at), i;
        char buf[900];
        int len = 0;
        if (r[1] < 8 || at + r[1] > n)
            break;
        buf[0] = 0;
        /* The header is above; a comment holds the metafile itself. */
        for (i = 2; i < r[1] / 4 && i < 14 && r[0] != EMR_HEADER; ++i)
            len += wsprintfA(buf + len, " %lX", r[i]);
        put("    record %lu, %lu bytes:%s", r[0], r[1], buf);
        at += r[1];
    }
    clear(pe, sizeof(pe));
    SetLastError(1234);
    n = GetEnhMetaFilePaletteEntries(e, 0, NULL);
    put("    GetEnhMetaFilePaletteEntries, size: %u, error %lu", n, GetLastError());
    n = GetEnhMetaFilePaletteEntries(e, 8, pe);
    put("    8 entries: %u, %d %d %d %d, %d %d %d %d", n, pe[0].peRed, pe[0].peGreen, pe[0].peBlue,
        pe[0].peFlags, pe[1].peRed, pe[1].peGreen, pe[1].peBlue, pe[1].peFlags);
    n = GetEnhMetaFilePaletteEntries(e, 1, pe);
    put("    1 entry: %u", n);
}

/* What SetWinMetaFileBits makes of each call's records, after the five
   that every metafile starts with. The metafile's own mapping mode and
   extents come first, so that a logical unit is not a pixel. */
static void converted(void)
{
    int i;
    put("- each call converted");
    for (i = 1;; ++i) {
        METAFILEPICT mp = {MM_ANISOTROPIC, 2540, 1270, NULL};
        HDC dc = CreateMetaFileA(NULL);
        ENHMETAHEADER h;
        HMETAFILE m;
        HENHMETAFILE e;
        LONG r = 0;
        UINT n, at = 0, k = 0;
        const char *name;
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 200, 100, NULL);
        name = call(i, dc, &r);
        m = CloseMetaFile(dc);
        if (!name)
            break;
        clear(bits, sizeof(bits));
        n = GetMetaFileBitsEx(m, sizeof(bits), bits);
        e = i == 89 ? NULL : SetWinMetaFileBits(n, bits, screen, &mp);
        DeleteMetaFile(m);
        if (!e)
            continue;
        clear(&h, sizeof(h));
        GetEnhMetaFileHeader(e, sizeof(h), &h);
        put("  %s: bounds %ld %ld %ld %ld, %u handles, palette %lu", name, h.rclBounds.left,
            h.rclBounds.top, h.rclBounds.right, h.rclBounds.bottom, h.nHandles, h.nPalEntries);
        clear(bits, sizeof(bits));
        n = GetEnhMetaFileBits(e, sizeof(bits), bits);
        while (at + 8 <= n) {
            DWORD *w = (DWORD *)(bits + at), j;
            char buf[900];
            int len = 0;
            if (w[1] < 8 || at + w[1] > n)
                break;
            buf[0] = 0;
            for (j = 2; j < w[1] / 4 && j < 42; ++j)
                len += wsprintfA(buf + len, " %lX", w[j]);
            if (k++ >= 7)
                put("    record %lu, %lu bytes:%s", w[0], w[1], buf);
            at += w[1];
        }
        DeleteEnhMetaFile(e);
    }
}

static void win_bits(void)
{
    HDC(WINAPI * create)(HDC, LPCSTR, const RECT *, LPCSTR);
    METAFILEPICT mp = {MM_ANISOTROPIC, 2540, 1270, NULL};
    HDC dc = CreateMetaFileA(NULL);
    HMETAFILE m;
    HENHMETAFILE e;
    UINT n;
    static BYTE kept[2048];
    HANDLE h;
    DWORD i;
    put("- SetWinMetaFileBits");
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowOrgEx(dc, 0, 0, NULL);
    SetWindowExtEx(dc, 100, 50, NULL);
    SelectObject(dc, pen);
    Rectangle(dc, 10, 10, 90, 40);
    m = CloseMetaFile(dc);
    n = GetMetaFileBitsEx(m, sizeof(kept), kept);
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, &mp), "8, 2540 x 1270");
    DeleteEnhMetaFile(e);
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, NULL, &mp), "the same, no DC");
    DeleteEnhMetaFile(e);
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, NULL), "no METAFILEPICT");
    DeleteEnhMetaFile(e);
    mp.mm = MM_ISOTROPIC;
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, &mp), "7, 2540 x 1270");
    DeleteEnhMetaFile(e);
    mp.mm = MM_ANISOTROPIC;
    mp.xExt = -4;
    mp.yExt = -2;
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, &mp), "8, -4 x -2");
    DeleteEnhMetaFile(e);
    mp.xExt = mp.yExt = 0;
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, &mp), "8, 0 x 0");
    DeleteEnhMetaFile(e);
    mp.mm = MM_TEXT;
    mp.xExt = 100;
    mp.yExt = 50;
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, &mp), "1, 100 x 50");
    DeleteEnhMetaFile(e);
    mp.mm = MM_LOMETRIC;
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, &mp), "2, 100 x 50");
    DeleteEnhMetaFile(e);
    mp.mm = MM_ISOTROPIC;
    mp.xExt = -4;
    mp.yExt = -2;
    SetLastError(1234);
    enhanced(e = SetWinMetaFileBits(n, kept, screen, &mp), "7, -4 x -2");
    DeleteEnhMetaFile(e);
    SetLastError(1234);
    e = SetWinMetaFileBits(10, kept, screen, &mp);
    put("  10 bytes: %d, error %lu", e != NULL, GetLastError());
    clear(kept, 18);
    SetLastError(1234);
    e = SetWinMetaFileBits(n, kept, screen, &mp);
    put("  a header of zeros: %d, error %lu", e != NULL, GetLastError());
    DeleteMetaFile(m);

    put("- an enhanced metafile with a palette");
    /* Found by name, so that the probe goes on in a system without it. */
    create = (void *)GetProcAddress(GetModuleHandleA("GDI32.DLL"), "CreateEnhMetaFileA");
    if (!create) {
        put("  no CreateEnhMetaFileA");
        return;
    }
    dc = create(screen, NULL, NULL, NULL);
    SelectPalette(dc, palette, FALSE);
    RealizePalette(dc);
    Rectangle(dc, 1, 2, 3, 4);
    SetLastError(1234);
    enhanced(e = CloseEnhMetaFile(dc), "CloseEnhMetaFile");
    SetLastError(1234);
    put("  CloseEnhMetaFile again: %d, error %lu", CloseEnhMetaFile(dc) != NULL, GetLastError());
    DeleteEnhMetaFile(e);
    SetLastError(1234);
    i = GetEnhMetaFilePaletteEntries(e, 0, NULL);
    put("  GetEnhMetaFilePaletteEntries of a deleted one: %lX, error %lu", i, GetLastError());
    h = NULL;
    SetLastError(1234);
    i = GetEnhMetaFilePaletteEntries(h, 0, NULL);
    put("  of null: %lX, error %lu", i, GetLastError());
}

/* The bitmap that a metafile is played into: 24 bits, white. */
#define WIDE 128
#define HIGH 100
static BYTE *canvas;

static DWORD crc(const BYTE *at, UINT n)
{
    DWORD c = 0xFFFFFFFF;
    int k;
    while (n--) {
        c ^= *at++;
        for (k = 0; k < 8; ++k)
            c = c >> 1 ^ (c & 1 ? 0xEDB88320 : 0);
    }
    return ~c;
}

/* Plays `m` into a new DC with a pixel's clip less at each side and a
   setting of each kind, and logs what it drew and what it left. */
static void play(HMETAFILE m, const char *name)
{
    BITMAPINFO bi = {{sizeof(BITMAPINFOHEADER), WIDE, -HIGH, 1, 24, BI_RGB}};
    HDC dc = CreateCompatibleDC(screen);
    HBITMAP b = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&canvas, NULL, 0);
    HPEN own = CreatePen(PS_SOLID, 1, 0xFF);
    HBRUSH fill = CreateSolidBrush(0xFF00);
    RECT clip, changed = {WIDE, HIGH, -1, -1};
    POINT org, view, at;
    SIZE ext, vext;
    HGDIOBJ bitmap_before, pen_after, brush_after, font_after;
    HGDIOBJ font_before = GetCurrentObject(dc, OBJ_FONT);
    HGDIOBJ palette_before = GetCurrentObject(dc, OBJ_PAL);
    int x, y, n = 0, r, kind;
    bitmap_before = SelectObject(dc, b);
    for (x = 0; x < WIDE * 3 * HIGH; ++x)
        canvas[x] = 0xFF;
    SelectObject(dc, own);
    SelectObject(dc, fill);
    IntersectClipRect(dc, 1, 1, WIDE - 1, HIGH - 1);
    SetLastError(1234);
    r = PlayMetaFile(dc, m);
    x = GetLastError();
    GdiFlush();
    put("  %s: %d, error %d", name, r, x);
    for (y = 0; y < HIGH; ++y)
        for (x = 0; x < WIDE; ++x) {
            const BYTE *q = canvas + (y * WIDE + x) * 3;
            if (q[0] == 0xFF && q[1] == 0xFF && q[2] == 0xFF)
                continue;
            ++n;
            if (x < changed.left)
                changed.left = x;
            if (y < changed.top)
                changed.top = y;
            if (x > changed.right)
                changed.right = x;
            if (y > changed.bottom)
                changed.bottom = y;
        }
    put("    %d pixels, %ld %ld to %ld %ld, crc %08lX", n, changed.left, changed.top,
        changed.right, changed.bottom, crc(canvas, WIDE * 3 * HIGH));
    pen_after = GetCurrentObject(dc, OBJ_PEN);
    brush_after = GetCurrentObject(dc, OBJ_BRUSH);
    font_after = GetCurrentObject(dc, OBJ_FONT);
    kind = GetClipBox(dc, &clip);
    GetWindowOrgEx(dc, &org);
    GetViewportOrgEx(dc, &view);
    GetWindowExtEx(dc, &ext);
    GetViewportExtEx(dc, &vext);
    GetCurrentPositionEx(dc, &at);
    put("    pen %d, brush %d, font %d, palette %d as before; clip %d: %ld %ld %ld %ld",
        pen_after == own, brush_after == fill, font_after == font_before,
        GetCurrentObject(dc, OBJ_PAL) == palette_before, kind, clip.left, clip.top, clip.right,
        clip.bottom);
    put("    window %ld %ld, %ld x %ld, viewport %ld %ld, %ld x %ld, position %ld %ld", org.x,
        org.y, ext.cx, ext.cy, view.x, view.y, vext.cx, vext.cy, at.x, at.y);
    put("    map %d, bk %d %lX, text %lX, align %u, rop %d, fill %d, stretch %d, extra %d",
        GetMapMode(dc), GetBkMode(dc), GetBkColor(dc), GetTextColor(dc), GetTextAlign(dc),
        GetROP2(dc), GetPolyFillMode(dc), GetStretchBltMode(dc), GetTextCharacterExtra(dc));
    SelectObject(dc, bitmap_before);
    DeleteDC(dc);
    DeleteObject(b);
    DeleteObject(own);
    DeleteObject(fill);
}

static void played(void)
{
    int i;
    HDC dc;
    HMETAFILE m;
    put("- each call played");
    for (i = 0;; ++i) {
        LONG r = 0;
        const char *name;
        dc = CreateMetaFileA(NULL);
        name = call(i, dc, &r);
        m = CloseMetaFile(dc);
        if (!name)
            break;
        /* The icon's pixels are Windows'. */
        if (i != 89)
            play(m, name);
        DeleteMetaFile(m);
    }
    dc = CreateMetaFileA(NULL);
    SelectObject(dc, region);
    Rectangle(dc, 0, 0, 100, 90);
    play(m = CloseMetaFile(dc), "a region selected, then a rectangle");
    DeleteMetaFile(m);
    dc = CreateMetaFileA(NULL);
    SelectObject(dc, pattern);
    Rectangle(dc, 0, 0, 100, 90);
    play(m = CloseMetaFile(dc), "a pattern brush selected, then a rectangle");
    DeleteMetaFile(m);
    dc = CreateMetaFileA(NULL);
    SetPixel(dc, 40, 40, 0);
    SelectObject(dc, brush);
    ExtFloodFill(dc, 20, 20, 0xFFFFFF, FLOODFILLSURFACE);
    play(m = CloseMetaFile(dc), "a flood fill");
    DeleteMetaFile(m);
    dc = CreateMetaFileA(NULL);
    SaveDC(dc);
    SelectObject(dc, pen);
    SetWindowOrgEx(dc, -9, -9, NULL);
    play(m = CloseMetaFile(dc), "SaveDC without RestoreDC");
    DeleteMetaFile(m);
}

/* What the calls that give an old value write, and in turn. */
static void old_values(void)
{
    HDC dc = CreateMetaFileA(NULL);
    HMETAFILE m;
    int i;
    put("- old values");
    for (i = 0; i < 3; ++i) {
        POINT p = {-1, -1};
        SIZE s = {-1, -1};
        int r = SetWindowOrgEx(dc, 5 + i, 6, &p);
        put("  SetWindowOrgEx: %d, %ld %ld", r, p.x, p.y);
        r = SetViewportOrgEx(dc, 5 + i, 6, &p);
        put("  SetViewportOrgEx: %d, %ld %ld", r, p.x, p.y);
        r = SetWindowExtEx(dc, 50 + i, 60, &s);
        put("  SetWindowExtEx: %d, %ld %ld", r, s.cx, s.cy);
        r = SetViewportExtEx(dc, 50 + i, 60, &s);
        put("  SetViewportExtEx: %d, %ld %ld", r, s.cx, s.cy);
        r = OffsetWindowOrgEx(dc, 1 + i, 2, &p);
        put("  OffsetWindowOrgEx: %d, %ld %ld", r, p.x, p.y);
        r = OffsetViewportOrgEx(dc, 1 + i, 2, &p);
        put("  OffsetViewportOrgEx: %d, %ld %ld", r, p.x, p.y);
        r = ScaleWindowExtEx(dc, 1 + i, 2, 3, 4, &s);
        put("  ScaleWindowExtEx: %d, %ld %ld", r, s.cx, s.cy);
        r = ScaleViewportExtEx(dc, 1 + i, 2, 3, 4, &s);
        put("  ScaleViewportExtEx: %d, %ld %ld", r, s.cx, s.cy);
        r = MoveToEx(dc, 11 + i, 12, &p);
        put("  MoveToEx: %d, %ld %ld", r, p.x, p.y);
    }
    DeleteMetaFile(CloseMetaFile(dc));
    dc = CreateMetaFileA(NULL);
    SelectObject(dc, GetStockObject(WHITE_PEN));
    i = DeleteObject(GetStockObject(WHITE_PEN));
    SelectObject(dc, GetStockObject(WHITE_PEN));
    m = CloseMetaFile(dc);
    put("  a stock pen selected, deleted: %d, and selected", i);
    clear(bits, sizeof(bits));
    records(GetMetaFileBitsEx(m, sizeof(bits), bits), 0);
    DeleteMetaFile(m);
}

static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    put("  fault %08lX at %08lX", e->ExceptionRecord->ExceptionCode,
        (DWORD)e->ExceptionRecord->ExceptionAddress);
    put("done");
    ExitProcess(8);
    return EXCEPTION_EXECUTE_HANDLER;
}

void start(void)
{
    LOGBRUSH hatch = {BS_HATCHED, 0x0A0B0C, HS_CROSS};
    struct {
        WORD version, count;
        PALETTEENTRY e[2];
    } lp = {0x300, 2, {{1, 2, 3, 0}, {4, 5, 6, 0}}};
    static const WORD dots[8] = {0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA};
    HBITMAP checks;
    SetUnhandledExceptionFilter(fault);
    DeleteFileA(file);
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    bitmap = CreateBitmap(4, 2, 1, 1, dots);
    SelectObject(memory, bitmap);
    pen = CreatePen(PS_DOT, 1, 0x010203);
    brush = CreateSolidBrush(0x040506);
    hatched = CreateBrushIndirect(&hatch);
    checks = CreateBitmap(8, 8, 1, 1, dots);
    pattern = CreatePatternBrush(checks);
    font = CreateFontA(-12, 0, 0, 0, 700, 1, 0, 0, 0, 0, 0, 0, 0, "Arial");
    region = CreateRectRgn(5, 6, 70, 80);
    palette = CreatePalette((LOGPALETTE *)&lp);
    caps();
    put("- what each call records");
    each();
    handles();
    win_bits();
    converted();
    played();
    old_values();
    put("done");
    ExitProcess(0);
}

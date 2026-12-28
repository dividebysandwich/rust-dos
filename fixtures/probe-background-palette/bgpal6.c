/* bgpal6: SetSystemPaletteUse beside the calls that `bgpal5` leaves out:
   called twice with one value, with a palette behind that still exists,
   back to SYSPAL_STATIC before any palette took an entry, and with a
   palette of DirectDraw's below exclusive mode. See README.md. Each case
   runs in a process of its own. Writes C:\PRB\BGPAL6.TXT. */
#define COBJMACROS
#define DIRECTDRAW_VERSION 0x0300
#define BGPAL6
#include "bgpal5.c"
#include <ddraw.h>

/* The whole of a row, as `runs` stops after 12. */
static void whole_row(const char *what, const BYTE *b, int from, int n)
{
    char buf[40];
    int i;
    put(what);
    for (i = from; i < n; i++) {
        wsprintfA(buf, " %d", b[i]);
        put(buf);
    }
    put("\r\n");
}

/* The entries that the last 24 colours of `p`, behind in the window, draw
   as: a DIB, brushes, pens and a copy of a DDB. */
static void rows(HPALETTE p)
{
    HDC dc = GetDC(owner), mem;
    HPALETTE old = SelectPalette(dc, p, TRUE), was;
    HBITMAP bmp;
    HGDIOBJ o;
    int i;
    fill_info(256);
    SetDIBitsToDevice(dc, 0, 0, 256, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&pal_info, DIB_PAL_COLORS);
    read_row(owner, 256);
    whole_row("    dibpal 232 on", row, 232, 256);
    for (i = 0; i < 256; i++) {
        HBRUSH b = CreateSolidBrush(PALETTEINDEX(i));
        o = SelectObject(dc, b);
        PatBlt(dc, i, 0, 1, 1, PATCOPY);
        SelectObject(dc, o);
        DeleteObject(b);
    }
    read_row(owner, 256);
    whole_row("    brush 232 on", row, 232, 256);
    for (i = 0; i < 256; i++) {
        HPEN b = CreatePen(PS_SOLID, 1, PALETTEINDEX(i));
        o = SelectObject(dc, b);
        MoveToEx(dc, i, 0, NULL);
        LineTo(dc, i, 1);
        SelectObject(dc, o);
        DeleteObject(b);
    }
    read_row(owner, 256);
    whole_row("    pen 232 on", row, 232, 256);
    mem = CreateCompatibleDC(dc);
    bmp = CreateCompatibleBitmap(dc, 256, 1);
    o = SelectObject(mem, bmp);
    was = SelectPalette(mem, p, TRUE);
    SetDIBitsToDevice(mem, 0, 0, 256, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&pal_info, DIB_PAL_COLORS);
    GdiFlush();
    GetBitmapBits(bmp, 256, row);
    whole_row("    ddb 232 on", row, 232, 256);
    SelectPalette(mem, was, TRUE);
    for (i = 0; i < 256; i++)
        row[i] = (BYTE)i;
    SetBitmapBits(bmp, 256, row);
    BitBlt(dc, 0, 0, 256, 1, mem, 0, 0, SRCCOPY);
    read_row(owner, 256);
    whole_row("    blt of 0 to 255", row, 0, 256);
    SelectObject(mem, o);
    DeleteObject(bmp);
    DeleteDC(mem);
    SelectPalette(dc, old, TRUE);
    ReleaseDC(owner, dc);
}

/* AnimatePalette of the entry 1 while the window's DC has `p`. */
static void animate_one(HPALETTE p, int tag, int fore)
{
    PALETTEENTRY e;
    HDC dc = GetDC(owner);
    HPALETTE old = SelectPalette(dc, p, !fore);
    color(&e, 1, tag, PC_RESERVED);
    say("AnimatePalette of one, selected", AnimatePalette(p, 1, 1, &e));
    whole();
    SelectPalette(dc, old, TRUE);
    ReleaseDC(owner, dc);
}

static HPALETTE of256(int tag, BYTE flags)
{
    colors256(tag, flags);
    return CreatePalette((LOGPALETTE *)&lp);
}

/* The colour i of a palette of DirectDraw's. */
static void dd_colors(PALETTEENTRY *e, int tag, BYTE flags)
{
    int i;
    for (i = 0; i < 256; i++)
        color(&e[i], i, tag, flags);
}

typedef HRESULT(WINAPI *Create)(GUID *, LPDIRECTDRAW *, IUnknown *);

static void directdraw(BYTE flags)
{
    static PALETTEENTRY e[256];
    LPDIRECTDRAW dd;
    LPDIRECTDRAWSURFACE s;
    LPDIRECTDRAWPALETTE p;
    DDSURFACEDESC d;
    HPALETTE q;
    Create create = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"),
                                           "DirectDrawCreate");
    say("DirectDrawCreate", create(NULL, &dd, NULL));
    say("SetCooperativeLevel",
        IDirectDraw_SetCooperativeLevel(dd, owner, DDSCL_NORMAL));
    memset(&d, 0, sizeof(d));
    d.dwSize = sizeof(d);
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    say("CreateSurface", IDirectDraw_CreateSurface(dd, &d, &s, NULL));
    dd_colors(e, 0x11, flags);
    say("CreatePalette",
        IDirectDraw_CreatePalette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, e, &p, NULL));
    say("SetPalette", IDirectDrawSurface_SetPalette(s, p));
    whole();
    use(owner, SYSPAL_NOSTATIC);
    say("SetPalette", IDirectDrawSurface_SetPalette(s, p));
    whole();
    dd_colors(e, 0x22, flags);
    say("SetEntries of 1 to 100", IDirectDrawPalette_SetEntries(p, 0, 1, 100, &e[1]));
    whole();
    say("SetPalette", IDirectDrawSurface_SetPalette(s, p));
    whole();
    q = make(10, 0x44, 0, 0);
    realize("GDI's, behind", owner, q, 1, 0);
    dd_colors(e, 0x33, flags);
    say("SetEntries of all", IDirectDrawPalette_SetEntries(p, 0, 0, 256, e));
    whole();
    use(owner, SYSPAL_STATIC);
    dd_colors(e, 0x55, flags);
    say("SetEntries of 1 to 100", IDirectDrawPalette_SetEntries(p, 0, 1, 100, &e[1]));
    whole();
    say("SetPalette", IDirectDrawSurface_SetPalette(s, p));
    whole();
    realize("GDI's, behind", owner, q, 1, 0);
    use(owner, SYSPAL_NOSTATIC);
    realize("GDI's, behind", owner, q, 1, 0);
    say("UnrealizeObject", UnrealizeObject(q));
    realize("GDI's, behind", owner, q, 1, 0);
    use(owner, SYSPAL_STATIC);
}

/* Whether another palette is in front, in the dialog. */
static int two(int k)
{
    return (k < 6 && k != 2) || k == 11 || k == 13;
}

static void six(int k)
{
    static const char *names[] = {
        "SYSPAL_NOSTATIC twice, UnrealizeObject after each",
        "SYSPAL_NOSTATIC twice, UnrealizeObject before the second",
        "in front, SYSPAL_NOSTATIC and SYSPAL_STATIC with nothing between",
        "a third palette behind, without SetSystemPaletteUse",
        "a third palette behind that isn't deleted",
        "no flags, static colours back, whole rows",
        "in front, AnimatePalette right after SetSystemPaletteUse",
        "another palette selected in front and not realized",
        "DirectDraw, no flags",
        "DirectDraw, PC_RESERVED",
        "DirectDraw, PC_NOCOLLAPSE",
        "SYSPAL_NOSTATIC twice, no UnrealizeObject",
        "in front, SYSPAL_NOSTATIC twice, no UnrealizeObject",
        "SYSPAL_NOSTATIC and SYSPAL_STATIC with nothing between",
    };
    static const BYTE flags[] = {1, 1, 1, 1, 1, 0, 1, 0, 0, 1, 4, 1, 1, 1};
    char buf[20];
    HPALETTE a = 0, p, q;
    HDC dc;
    put(names[k]);
    wsprintfA(buf, ", flags %d\r\n", flags[k]);
    put(buf);
    mode(16, 640, 480);
    mode(8, 640, 480);
    if (two(k))
        a = begin("the other one", k == 3 || k == 13 ? 100 : 236, 0);
    else
        front(owner);
    switch (k) {
    case 0:
    case 1:
        p = of256(0x11, PC_RESERVED);
        realize("window", owner, p, 0, 0);
        use(owner, SYSPAL_NOSTATIC);
        UnrealizeObject(p);
        realize("window after that", owner, p, 0, 0);
        if (k == 1)
            UnrealizeObject(p);
        use(owner, SYSPAL_NOSTATIC);
        if (k == 0)
            UnrealizeObject(p);
        realize("window, SYSPAL_NOSTATIC again", owner, p, 0, 0);
        q = make(10, 0x44, 0, 0);
        realize("another", owner, q, 1, 0);
        realize("window again", owner, p, 0, 0);
        use(owner, SYSPAL_STATIC);
        use(owner, SYSPAL_STATIC);
        break;
    case 2:
        p = of256(0x11, PC_RESERVED);
        realize("window", owner, p, 0, 1);
        use(owner, SYSPAL_NOSTATIC);
        use(owner, SYSPAL_STATIC);
        animate_one(p, 0x22, 1);
        q = make(10, 0x44, 0, 0);
        realize("another", owner, q, 1, 0);
        realize("window again", owner, p, 0, 1);
        break;
    case 3:
    case 4:
        p = of256(0x11, PC_RESERVED);
        realize("window", owner, p, 0, 0);
        if (k == 4)
            use(owner, SYSPAL_NOSTATIC);
        q = make(10, 0x44, 0, 0);
        realize("another", owner, q, 1, 0);
        if (k == 3)
            DeleteObject(q);
        realize("window after another", owner, p, 0, 0);
        if (k == 4)
            use(owner, SYSPAL_STATIC);
        break;
    case 5:
        p = of256(0x11, 0);
        realize("window", owner, p, 0, 0);
        rows(p);
        use(owner, SYSPAL_NOSTATIC);
        UnrealizeObject(p);
        realize("window after that", owner, p, 0, 0);
        rows(p);
        use(owner, SYSPAL_STATIC);
        UnrealizeObject(p);
        realize("window, static colours back", owner, p, 0, 0);
        rows(p);
        break;
    case 6:
        p = of256(0x11, PC_RESERVED);
        realize("window", owner, p, 0, 1);
        use(owner, SYSPAL_NOSTATIC);
        animate_one(p, 0x22, 1);
        realize("window again", owner, p, 0, 1);
        animate_one(p, 0x33, 1);
        use(owner, SYSPAL_STATIC);
        break;
    case 7:
        a = make(100, 0x11, 0, 0);
        realize("old, front", owner, a, 1, 1);
        p = of256(0x22, 0);
        realize("window", owner, p, 0, 0);
        rows(p);
        q = make(50, 0x33, 0, 0);
        dc = GetDC(owner);
        SelectPalette(dc, q, FALSE);
        put("  another selected in front\r\n");
        rows(p);
        ReleaseDC(owner, dc);
        break;
    case 11:
    case 12:
        p = of256(0x11, PC_RESERVED);
        realize("window", owner, p, 0, k == 12);
        use(owner, SYSPAL_NOSTATIC);
        UnrealizeObject(p);
        realize("window after that", owner, p, 0, k == 12);
        use(owner, SYSPAL_NOSTATIC);
        q = make(10, 0x44, 0, 0);
        realize("another", owner, q, 1, 0);
        realize("window after another", owner, p, 0, k == 12);
        animate_one(p, 0x22, k == 12);
        use(owner, SYSPAL_STATIC);
        break;
    case 13:
        p = of256(0x11, PC_RESERVED);
        realize("window", owner, p, 0, 0);
        use(owner, SYSPAL_NOSTATIC);
        use(owner, SYSPAL_STATIC);
        q = make(10, 0x44, 0, 0);
        realize("another", owner, q, 1, 0);
        realize("window after another", owner, p, 0, 0);
        break;
    default:
        directdraw(flags[k]);
    }
    if (a)
        DeleteObject(a);
}

void __stdcall start(void)
{
    entry("C:\\PRB\\BGPAL6.TXT", 14, six, two);
}

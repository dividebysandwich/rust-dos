/* bgpal2: more of bgpal.c's question, with the palettes' handles, the
   entries of the system palette by whose colours they hold, and the
   pixels that each way of drawing leaves in the window behind. See
   README.md. Writes C:\PRB\BGPAL2.TXT. */
#include <windows.h>

static HANDLE out;
static HWND owner, dialog, other;
static int changed;
static HWND changed_by;

static struct {
    WORD ver, n;
    PALETTEENTRY e[256];
} lp;

static struct {
    BITMAPINFOHEADER h;
    WORD index[256];
} pal_info;

static struct {
    BITMAPINFOHEADER h;
    RGBQUAD color[256];
} rgb_info;

static BYTE line_bits[256], row[256];
static PALETTEENTRY sys[256];

#pragma function(memset)
void *__cdecl memset(void *p, int c, size_t n)
{
    BYTE *b = p;
    while (n--)
        *b++ = (BYTE)c;
    return p;
}

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

static void pump(void)
{
    MSG m;
    int i;
    for (i = 0; i < 3; i++) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    }
}

static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM w, LPARAM l)
{
    if (msg == WM_PALETTECHANGED) {
        changed++;
        changed_by = (HWND)w;
    }
    return DefWindowProcA(h, msg, w, l);
}

/* The colour k of the set `tag`. */
static void color(PALETTEENTRY *e, int k, int tag, BYTE flags)
{
    e->peRed = (BYTE)k;
    e->peGreen = (BYTE)tag;
    e->peBlue = 0x5a;
    e->peFlags = flags;
}

/* A palette of n colours of `tag`, and no static ones. With `odd`, its
   first five are the colours 50 to 54 of the set 0x11, and its entries 20
   to 24 are all its colour 20. */
static HPALETTE make(int n, int tag, BYTE flags, int odd)
{
    int i;
    lp.ver = 0x300;
    lp.n = (WORD)n;
    for (i = 0; i < n; i++)
        color(&lp.e[i], i, tag, flags);
    if (odd)
        for (i = 0; i < 5; i++) {
            color(&lp.e[i], 50 + i, 0x11, flags);
            color(&lp.e[20 + i], 20, tag, flags);
        }
    return CreatePalette((LOGPALETTE *)&lp);
}

/* The runs of the n bytes at `b`, whose entry i has the value b[i]. */
static void runs(const char *what, const BYTE *b, int n)
{
    char buf[80];
    int i, first = 0, count = 0;
    put(what);
    for (i = 0; i < n; i++) {
        if (i + 1 < n && b[i + 1] == b[i] + 1)
            continue;
        if (++count <= 12) {
            wsprintfA(buf, " %d-%d@%d", first, i, b[first]);
            put(buf);
        }
        first = i + 1;
    }
    wsprintfA(buf, " (%d)\r\n", count);
    put(buf);
}

/* Whose colours the system palette's entries 10 to 245 are. */
static void system_runs(void)
{
    char buf[80];
    HDC dc = GetDC(NULL);
    int i, first = 10, count = 0;
    GetSystemPaletteEntries(dc, 0, 256, sys);
    ReleaseDC(NULL, dc);
    put("    system");
    for (i = 10; i < 246; i++) {
        if (i + 1 < 246 && sys[i + 1].peGreen == sys[i].peGreen &&
            sys[i + 1].peBlue == sys[i].peBlue &&
            sys[i + 1].peRed == (BYTE)(sys[i].peRed + 1))
            continue;
        if (++count <= 12) {
            wsprintfA(buf, " %d-%d=%02x:%d", first, i, sys[first].peGreen,
                      sys[first].peRed);
            put(buf);
        }
        first = i + 1;
    }
    wsprintfA(buf, " (%d)\r\n", count);
    put(buf);
}

/* The pixels of the window's first line, as a DC with the default palette
   copies them. */
static void read_row(HWND w, int n)
{
    HDC screen = GetDC(w), dc = CreateCompatibleDC(screen);
    HBITMAP bmp = CreateCompatibleBitmap(screen, 256, 1);
    HGDIOBJ old = SelectObject(dc, bmp);
    GdiFlush();
    BitBlt(dc, 0, 0, n, 1, screen, 0, 0, SRCCOPY);
    GdiFlush();
    GetBitmapBits(bmp, 256, row);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(w, screen);
}

static void fill_info(int n)
{
    int i;
    for (i = 0; i < 256; i++) {
        line_bits[i] = (BYTE)i;
        pal_info.index[i] = (WORD)(i < n ? i : 0);
    }
    pal_info.h.biSize = 40;
    pal_info.h.biWidth = 256;
    pal_info.h.biHeight = 1;
    pal_info.h.biPlanes = 1;
    pal_info.h.biBitCount = 8;
}

/* What the palette's entries draw as in a DDB. */
static void ddb(HPALETTE p, int n)
{
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP bmp = CreateCompatibleBitmap(screen, 256, 1);
    HGDIOBJ old = SelectObject(dc, bmp);
    HPALETTE was = SelectPalette(dc, p, TRUE);
    fill_info(n);
    SetDIBitsToDevice(dc, 0, 0, 256, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&pal_info, DIB_PAL_COLORS);
    GdiFlush();
    GetBitmapBits(bmp, 256, row);
    SelectPalette(dc, was, TRUE);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
    runs("    ddb   ", row, n);
}

/* What they draw as in the window `w`, whose DC `dc` has the palette. */
static void window(HWND w, HDC dc, HPALETTE p, int n)
{
    char buf[80];
    PALETTEENTRY e[256];
    int i;
    fill_info(n);
    GetPaletteEntries(p, 0, n, e);
    SetDIBitsToDevice(dc, 0, 0, n, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&pal_info, DIB_PAL_COLORS);
    read_row(w, n);
    runs("    dibpal", row, n);
    rgb_info.h = pal_info.h;
    for (i = 0; i < n; i++) {
        rgb_info.color[i].rgbRed = e[i].peRed;
        rgb_info.color[i].rgbGreen = e[i].peGreen;
        rgb_info.color[i].rgbBlue = e[i].peBlue;
    }
    SetDIBitsToDevice(dc, 0, 0, n, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&rgb_info, DIB_RGB_COLORS);
    read_row(w, n);
    runs("    dibrgb", row, n);
    for (i = 0; i < n; i++)
        SetPixel(dc, i, 0, PALETTEINDEX(i));
    read_row(w, n);
    runs("    pixel ", row, n);
    for (i = 0; i < n; i++) {
        HBRUSH b = CreateSolidBrush(PALETTEINDEX(i));
        HGDIOBJ old = SelectObject(dc, b);
        PatBlt(dc, i, 0, 1, 1, PATCOPY);
        SelectObject(dc, old);
        DeleteObject(b);
    }
    read_row(w, n);
    runs("    brush ", row, n);
    put("    nearest");
    for (i = 0; i < n; i += n / 4) {
        wsprintfA(buf, " %d:%06lx/%06lx", i, GetNearestColor(dc, PALETTEINDEX(i)),
                  GetNearestColor(dc, RGB(e[i].peRed, e[i].peGreen, e[i].peBlue)));
        put(buf);
    }
    put("\r\n");
}

/* Realize `p`, of n colours, in the DC of `w`, or for 'f' with
   bForceBackground, for 's' in GetDC(NULL), for 'm' in a memory DC. With
   `look`, log what it draws as. */
static void step(const char *what, char where, HWND w, HPALETTE p, int n,
                 int look)
{
    char buf[160];
    HDC win = GetDC(where == 's' ? NULL : w);
    HDC dc = where == 'm' ? CreateCompatibleDC(win) : win;
    HPALETTE old = SelectPalette(dc, p, where == 'f');
    UINT r;
    changed = 0;
    changed_by = 0;
    r = RealizePalette(dc);
    wsprintfA(buf, "  %s (%04x): realize %u", what, (UINT)p, r);
    put(buf);
    if (look && where != 'm' && where != 's') {
        put("\r\n");
        window(w, dc, p, n);
        ddb(p, n);
    }
    SelectPalette(dc, old, TRUE);
    if (where == 'm')
        DeleteDC(dc);
    ReleaseDC(where == 's' ? NULL : w, win);
    pump();
    wsprintfA(buf, "%s changed %d by %s\r\n", look ? "   " : ",", changed,
              changed_by == owner    ? "owner"
              : changed_by == dialog ? "dialog"
              : changed_by == other  ? "other"
              : changed_by           ? "another"
                                     : "none");
    put(buf);
    system_runs();
}

static void front(HWND w)
{
    int i;
    for (i = 0; i < 100; i++) {
        SetForegroundWindow(w);
        pump();
        if (GetForegroundWindow() == w)
            return;
        Sleep(100);
    }
    put("  NOT IN FRONT\r\n");
}

/* An old palette of n colours in front, with nobody else's colours in the
   free entries, and the dialog in front of its window. */
static HPALETTE begin(const char *what, int n, BYTE flags)
{
    char buf[160];
    HPALETTE z, p;
    HDC dc;
    wsprintfA(buf, "%s, flags %d\r\n", what, flags);
    put(buf);
    front(owner);
    z = make(236, 0xee, 0, 0);
    dc = GetDC(owner);
    SelectPalette(dc, z, FALSE);
    RealizePalette(dc);
    ReleaseDC(owner, dc);
    p = make(n, 0x11, flags, 0);
    step("old, front", 'w', owner, p, n, 0);
#ifdef BGPAL3
    wsprintfA(buf, "  filler %04x\r\n", (UINT)z);
    put(buf);
#endif
    DeleteObject(z);
    front(dialog);
    return p;
}

static void mode(int bpp, int w, int h)
{
    char buf[80];
    DEVMODEA dm;
    memset(&dm, 0, sizeof(dm));
    dm.dmSize = sizeof(dm);
    dm.dmBitsPerPel = bpp;
    dm.dmPelsWidth = w;
    dm.dmPelsHeight = h;
    dm.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    wsprintfA(buf, "  mode %dx%dx%d: %ld\r\n", w, h, bpp,
              ChangeDisplaySettingsA(&dm, 0));
    put(buf);
    Sleep(1500);
    pump();
}

#ifndef BGPAL3
static void cases(BYTE f)
{
    HPALETTE a, b, c;
    HDC dc;
    int i;
    static const char wheres[] = "wfsmo";
    static const char *names[] = {"in the owner's DC", "bForceBackground",
                                  "in GetDC(NULL)", "in a memory DC",
                                  "in another window"};

    /* The place of the one deleted, with a handle of its own. */
    for (i = 0; i < 5; i++) {
        put(names[i]);
        put(": ");
        a = begin("made before the old one is deleted", 236, f);
        b = make(236, 0x77, f, 0);
        DeleteObject(a);
        step("new, behind", wheres[i] == 'o' ? 'w' : wheres[i],
             wheres[i] == 'o' ? other : owner, b, 236, 0);
        c = make(236, 0x33, f, 0);
        step("third, behind", 'w', owner, c, 236, 0);
        step("new again", 'w', owner, b, 236, 0);
        DeleteObject(b);
        DeleteObject(c);
    }
    a = begin("made after the old one is deleted", 236, f);
    DeleteObject(a);
    b = make(236, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 236, 0);
    DeleteObject(b);

    /* A palette takes the old one's handle and isn't realized; another
       is. */
    a = begin("another palette gets the old one's handle", 236, f);
    b = make(236, 0x77, f, 0);
    DeleteObject(a);
    c = make(236, 0x33, f, 0);
    step("new, behind", 'w', owner, b, 236, 0);
    step("the other, behind", 'w', owner, c, 236, 0);
    DeleteObject(b);
    DeleteObject(c);

    /* The one realized last, once the one in front is gone. */
    a = begin("realized behind, then the old one is deleted", 236, f);
    b = make(236, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 236, 0);
    DeleteObject(a);
    step("new again", 'w', owner, b, 236, 0);
    c = make(236, 0x33, f, 0);
    step("third, behind", 'w', owner, c, 236, 0);
    step("new again", 'w', owner, b, 236, 0);
    DeleteObject(b);
    DeleteObject(c);
    a = begin("the same, UnrealizeObject before it", 236, f);
    b = make(236, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 236, 0);
    DeleteObject(a);
    UnrealizeObject(b);
    step("new again", 'w', owner, b, 236, 0);
    DeleteObject(b);

    /* Deleted while a DC has it. */
    a = begin("deleted while selected", 236, f);
    dc = GetDC(other);
    SelectPalette(dc, a, TRUE);
    put(DeleteObject(a) ? "  DeleteObject TRUE\r\n" : "  DeleteObject FALSE\r\n");
    b = make(236, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 236, 0);
    ReleaseDC(other, dc);
    step("new, front", 'w', dialog, b, 236, 0);
    DeleteObject(b);
    DeleteObject(a);

    /* Two behind, with free entries, and what they draw as. */
    a = begin("two behind 100 colours", 100, f);
    b = make(50, 0x77, f, 0);
    c = make(50, 0x33, f, 0);
    step("new, behind", 'w', owner, b, 50, 1);
    step("third, behind", 'w', owner, c, 50, 0);
    step("new again", 'w', owner, b, 50, 0);
    step("third again", 'w', owner, c, 50, 0);
    for (i = 0; i < 50; i++)
        color(&lp.e[i], i, 0x44, f);
    SetPaletteEntries(b, 0, 50, lp.e);
    step("new, other colours", 'w', owner, b, 50, 1);
    step("third again", 'w', owner, c, 50, 0);
    step("new, front", 'w', dialog, b, 50, 0);
    DeleteObject(a);
    DeleteObject(b);
    DeleteObject(c);
    a = begin("236 behind 100 colours", 100, f);
    b = make(236, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 236, 1);
    DeleteObject(a);
    DeleteObject(b);
    a = begin("236 behind 236 colours", 236, f);
    b = make(236, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 236, 1);
    DeleteObject(a);
    DeleteObject(b);
    a = begin("shared and repeated colours behind 100", 100, f);
    b = make(50, 0x77, f, 1);
    step("new, behind", 'w', owner, b, 50, 1);
    step("new, front", 'w', dialog, b, 50, 1);
    DeleteObject(a);
    DeleteObject(b);

    /* The place after a change of the display's mode. */
    a = begin("deleted, then 16 bits and back", 236, f);
    b = make(236, 0x77, f, 0);
    DeleteObject(a);
    mode(16, 640, 480);
    mode(8, 640, 480);
    front(dialog);
    step("new, behind", 'w', owner, b, 236, 0);
    DeleteObject(b);
    a = begin("deleted, then another 8-bit mode", 236, f);
    b = make(236, 0x77, f, 0);
    DeleteObject(a);
    mode(8, 800, 600);
    front(dialog);
    step("new, behind", 'w', owner, b, 236, 0);
    DeleteObject(b);
    mode(8, 640, 480);
}

void __stdcall start(void)
{
    WNDCLASSA wc;
    char buf[80];

    out = CreateFileA("C:\\PRB\\BGPAL2.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    wsprintfA(buf, "Windows %08lx\r\n", GetVersion());
    put(buf);
    mode(8, 640, 480);
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "bgpal";
    RegisterClassA(&wc);
    other = CreateWindowA("bgpal", "other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 310, 400, 100, NULL, NULL, wc.hInstance, NULL);
    owner = CreateWindowA("bgpal", "owner", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 20, 400, 130, NULL, NULL, wc.hInstance, NULL);
    dialog = CreateWindowA("bgpal", "dialog", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                           20, 160, 400, 130, owner, NULL, wc.hInstance, NULL);
    pump();
    cases(5);
    cases(0);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
#endif

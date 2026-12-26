/* bgpal: which entries of the system palette a palette gets when it is
   realized behind the window in front, and then in front, on a desktop
   of 256 colours. See README.md. Writes C:\PRB\BGPAL.TXT. */
#include <windows.h>

static HANDLE out;
static HWND owner, dialog;
static int changed, query;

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

static BYTE line_bits[256], map[256];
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
    if (msg == WM_PALETTECHANGED)
        changed++;
    if (msg == WM_QUERYNEWPALETTE)
        query++;
    return DefWindowProcA(h, msg, w, l);
}

/* 256 entries: the 20 static colours without flags at the ends, and
   between them `n` colours of the set `tag` with `flags`, then black
   ones without flags. */
static HPALETTE make(int n, int tag, BYTE flags)
{
    int i;
    HDC dc = GetDC(NULL);
    GetSystemPaletteEntries(dc, 0, 256, lp.e);
    ReleaseDC(NULL, dc);
    lp.ver = 0x300;
    lp.n = 256;
    for (i = 0; i < 256; i++) {
        lp.e[i].peFlags = 0;
        if (i < 10 || i > 245)
            continue;
        lp.e[i].peRed = i - 10 < n ? (BYTE)i : 0;
        lp.e[i].peGreen = i - 10 < n ? (BYTE)tag : 0;
        lp.e[i].peBlue = i - 10 < n ? 0x5a : 0;
        if (i - 10 < n)
            lp.e[i].peFlags = flags;
    }
    return CreatePalette((LOGPALETTE *)&lp);
}

/* The pixel each entry of `p` draws as: a DIB of palette indices drawn
   into a DDB through the palette, which isn't realized for it. */
static void read_map(HPALETTE p)
{
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP bmp = CreateCompatibleBitmap(screen, 256, 1);
    HGDIOBJ old = SelectObject(dc, bmp);
    HPALETTE was = SelectPalette(dc, p, TRUE);
    int i;
    for (i = 0; i < 256; i++) {
        line_bits[i] = (BYTE)i;
        pal_info.index[i] = (WORD)i;
    }
    pal_info.h.biSize = 40;
    pal_info.h.biWidth = 256;
    pal_info.h.biHeight = 1;
    pal_info.h.biPlanes = 1;
    pal_info.h.biBitCount = 8;
    SetDIBitsToDevice(dc, 0, 0, 256, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&pal_info, DIB_PAL_COLORS);
    GdiFlush();
    GetBitmapBits(bmp, 256, map);
    SelectPalette(dc, was, TRUE);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
}

/* How many of 236 colours come out right when a DIB with RGB colours, the
   palette's own, is drawn in a window's DC, as games draw. */
static int drawn(HDC dc, int n, int tag)
{
    int i, good = 0;
    for (i = 0; i < 256; i++) {
        rgb_info.color[i].rgbRed = (BYTE)i;
        rgb_info.color[i].rgbGreen = (BYTE)tag;
        rgb_info.color[i].rgbBlue = 0x5a;
    }
    rgb_info.h = pal_info.h;
    SetDIBitsToDevice(dc, 0, 0, 256, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&rgb_info, DIB_RGB_COLORS);
    GdiFlush();
    for (i = 10; i < 10 + n; i++)
        if (GetPixel(dc, i, 0) == RGB(i, tag, 0x5a))
            good++;
    return good;
}

/* Realize `p` in the DC of `w` and log what it got. */
static void realize(HWND w, HPALETTE p, int n, int tag, const char *what)
{
    char buf[160];
    HDC dc = GetDC(w);
    HPALETTE old = SelectPalette(dc, p, FALSE);
    UINT r;
    int i, first, runs = 0, shown = 0, good;
    changed = query = 0;
    r = RealizePalette(dc);
    read_map(p);
    GetSystemPaletteEntries(dc, 0, 256, sys);
    good = drawn(dc, n, tag);
    SelectPalette(dc, old, TRUE);
    ReleaseDC(w, dc);
    pump();
    for (i = 10; i < 10 + n; i++)
        if (sys[map[i]].peRed == i && sys[map[i]].peGreen == tag &&
            sys[map[i]].peBlue == 0x5a)
            shown++;
    wsprintfA(buf, "  %s: realize %u, shows %d of %d, draws %d, changed %d, map",
              what, r, shown, n, good, changed);
    put(buf);
    for (i = first = 10; i < 10 + n; i++) {
        if (i + 1 < 10 + n && map[i + 1] == map[i] + 1)
            continue;
        if (++runs <= 8) {
            wsprintfA(buf, " %d-%d@%d", first, i, map[first]);
            put(buf);
        }
        first = i + 1;
    }
    wsprintfA(buf, " (%d runs)\r\n", runs);
    put(buf);
}

static void front(HWND w)
{
    int i;
    for (i = 0; i < 100; i++) {
        SetForegroundWindow(w);
        pump();
        if (GetForegroundWindow() == w)
            break;
        Sleep(100);
    }
    if (GetForegroundWindow() != w)
        put("  NOT IN FRONT\r\n");
}

/* One case: palette 1 in front in the owner, the dialog comes to the
   front, and palette 2 is realized in the owner's DC behind it, then in
   the dialog's in front, and behind it again. */
static void one(char how, BYTE f1, BYTE f2)
{
    char buf[120];
    int n1 = how == 'p' || how == 'q' ? 100 : 236;
    int tag = how == 's' ? 0x11 : 0x77;
    HPALETTE p1, p2, p3;
    const char *name = how == 'd'   ? "deleted"
                       : how == 'k' ? "kept"
                       : how == 's' ? "deleted, the same colours"
                       : how == 'p' ? "100 colours, deleted"
                       : how == 'q' ? "100 colours, kept"
                       : how == 'x' ? "deleted, then a third"
                                    : "deleted after the first";
    wsprintfA(buf, "old flags %d, new %d, old %s\r\n", f1, f2, name);
    put(buf);
    front(owner);
    p1 = make(n1, 0x11, f1);
    realize(owner, p1, n1, 0x11, "old, front ");
    front(dialog);
    if (how != 'k' && how != 'q' && how != 'l')
        DeleteObject(p1);
    p2 = make(236, tag, f2);
    realize(owner, p2, 236, tag, "new, behind");
    if (how == 'l') {
        DeleteObject(p1);
        realize(owner, p2, 236, tag, "again      ");
    }
    if (how == 'x') {
        p3 = make(236, 0x33, f2);
        realize(owner, p3, 236, 0x33, "3rd, behind");
        realize(owner, p2, 236, tag, "new, behind");
        realize(dialog, p3, 236, 0x33, "3rd, front ");
        realize(owner, p2, 236, tag, "new, behind");
        DeleteObject(p3);
    }
    realize(dialog, p2, 236, tag, "new, front ");
    realize(owner, p2, 236, tag, "new, behind");
    if (how == 'k' || how == 'q')
        DeleteObject(p1);
    DeleteObject(p2);
}

void __stdcall start(void)
{
    static const BYTE pairs[][2] = {{5, 5}, {1, 1}, {4, 4}, {0, 0},
                                    {5, 0}, {0, 5}};
    static const char hows[] = "dksplqx";
    WNDCLASSA wc;
    DEVMODEA dm;
    HDC dc;
    char buf[120];
    int i, j;

    out = CreateFileA("C:\\PRB\\BGPAL.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    dc = GetDC(NULL);
    i = GetDeviceCaps(dc, BITSPIXEL) * GetDeviceCaps(dc, PLANES);
    ReleaseDC(NULL, dc);
    wsprintfA(buf, "Windows %08lx, %d bits\r\n", GetVersion(), i);
    put(buf);
    if (i != 8) {
        memset(&dm, 0, sizeof(dm));
        dm.dmSize = sizeof(dm);
        dm.dmBitsPerPel = 8;
        dm.dmFields = DM_BITSPERPEL;
        wsprintfA(buf, "ChangeDisplaySettings %ld\r\n",
                  ChangeDisplaySettingsA(&dm, 0));
        put(buf);
        Sleep(2000);
    }
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "bgpal";
    RegisterClassA(&wc);
    owner = CreateWindowA("bgpal", "owner", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 20, 400, 150, NULL, NULL, wc.hInstance, NULL);
    dialog = CreateWindowA("bgpal", "dialog", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                           20, 200, 400, 150, owner, NULL, wc.hInstance, NULL);
    pump();
    for (i = 0; i < sizeof(pairs) / 2; i++)
        for (j = 0; hows[j]; j++)
            one(hows[j], pairs[i][0], pairs[i][1]);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}

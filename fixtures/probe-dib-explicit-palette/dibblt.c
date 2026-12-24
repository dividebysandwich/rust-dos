/* DIBBLT.EXE: what PALETTEINDEX of PC_EXPLICIT entries draws on surfaces
 * without a color table, what a DIB section whose table was made through
 * them gives when it is blitted to the screen, and which of a section's
 * pixels are the background in a blit to a monochrome bitmap, and what
 * DIB_PAL_COLORS means to the functions that take a DIB. At the
 * display's own depth, then at 16 bits. Writes C:\PRB\DIBBLT.TXT. */
#include <windows.h>
#include <stdarg.h>

static void put(const char *fmt, ...)
{
    char line[1000];
    DWORD w;
    HANDLE f;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = 13;
    line[n++] = 10;
    f = CreateFileA("C:\\PRB\\DIBBLT.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &w, 0);
    CloseHandle(f);
}

static HPALETTE palette_blue(int n, int explicit_ones, int blue)
{
    struct {
        WORD v, n;
        PALETTEENTRY e[256];
    } p;
    int i;
    p.v = 0x300;
    p.n = n;
    for (i = 0; i < n; i++) {
        p.e[i].peRed = explicit_ones ? i : i * 5;
        p.e[i].peGreen = explicit_ones ? 0 : 255 - i;
        p.e[i].peBlue = blue ? 255 - i * 2 : 0;
        p.e[i].peFlags = explicit_ones ? PC_EXPLICIT : 0;
    }
    return CreatePalette((LOGPALETTE *)&p);
}

static HPALETTE palette(int n, int explicit_ones)
{
    return palette_blue(n, explicit_ones, 0);
}

static HBITMAP section(HDC dc, int bpp, int usage, BYTE **bits)
{
    struct {
        BITMAPINFOHEADER h;
        union {
            WORD w[256];
            DWORD c[256];
        } u;
    } b;
    int i;
    ZeroMemory(&b, sizeof b);
    b.h.biSize = 40;
    b.h.biWidth = 16;
    b.h.biHeight = -16;
    b.h.biPlanes = 1;
    b.h.biBitCount = bpp;
    for (i = 0; i < 256; i++)
        if (usage)
            b.u.w[i] = i;
        else
            b.u.c[i] = i * 0x010101;
    return CreateDIBSection(dc, (BITMAPINFO *)&b, usage, (void **)bits, 0, 0);
}

static DWORD raw(HDC dc, int x, int y)
{
    /* The stored pixel of the screen, through a compatible bitmap. */
    HDC m = CreateCompatibleDC(dc);
    HBITMAP b = CreateCompatibleBitmap(dc, 16, 1);
    BYTE v[64];
    ZeroMemory(v, sizeof v);
    SelectObject(m, b);
    BitBlt(m, 0, 0, 16, 1, dc, x, y, SRCCOPY);
    GetBitmapBits(b, sizeof v, v);
    DeleteDC(m);
    DeleteObject(b);
    return *(DWORD *)v & (GetDeviceCaps(dc, BITSPIXEL) == 8 ? 0xFF : 0xFFFF);
}

static const int at[] = {0, 1, 2, 5, 9, 10, 40, 100, 200, 245, 246, 250, 255};
#define N ((int)(sizeof at / sizeof at[0]))

static void draws(const char *what, HDC dc, BYTE *bits, int bpp, HPALETTE pal, int n)
{
    int i;
    char s[600];
    int o = 0;
    SelectPalette(dc, pal, 0);
    RealizePalette(dc);
    for (i = 0; i < N; i++) {
        COLORREF got;
        DWORD v = 0;
        SetPixelV(dc, 0, 0, 0);
        SetPixelV(dc, 0, 0, PALETTEINDEX(at[i]));
        GdiFlush();
        got = GetPixel(dc, 0, 0);
        if (bits)
            v = bpp == 8 ? bits[0] : bpp == 16 ? *(WORD *)bits : *(DWORD *)bits & 0xFFFFFF;
        o += wsprintfA(s + o, "%d:%06lX/%lX/%06lX ", at[i], got, v,
                       GetNearestColor(dc, PALETTEINDEX(at[i])));
    }
    put("%s, %d entries: %s", what, n, s);
    SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), 0);
}

static void mono_of(HDC screen, HPALETTE pal, int bpp, const char *what)
{
    /* Each pixel of the source is drawn with a color, and those that a
     * background of the same color or another matches are shown. */
    static const COLORREF c[] = {PALETTEINDEX(0), PALETTEINDEX(1), PALETTEINDEX(5),
                                 PALETTEINDEX(10), 0x10FF0001, 0x10FF0005, RGB(0, 0, 0),
                                 RGB(255, 255, 255)};
    BYTE *bits, m[4];
    HDC a = CreateCompatibleDC(screen), b = CreateCompatibleDC(screen);
    HBITMAP s = section(screen, bpp, DIB_RGB_COLORS, &bits), d = CreateBitmap(16, 1, 1, 1, 0);
    char line[300];
    int i, o = 0;
    SelectObject(a, s);
    SelectObject(b, d);
    SelectPalette(a, pal, 0);
    for (i = 0; i < 8; i++)
        SetPixelV(a, i, 0, c[i]);
    for (i = 0; i < 8; i++) {
        SetBkColor(a, c[i]);
        PatBlt(b, 0, 0, 16, 1, BLACKNESS);
        BitBlt(b, 0, 0, 8, 1, a, 0, 0, SRCCOPY);
        GetBitmapBits(d, 2, m);
        o += wsprintfA(line + o, "%08lX:%02X ", c[i], m[0]);
    }
    put("%s from %d bits: %s", what, bpp, line);
    DeleteDC(a);
    DeleteDC(b);
    DeleteObject(s);
    DeleteObject(d);
}

/* What the functions that take a DIB make of DIB_PAL_COLORS: each value of
 * `at` on the window, through a palette of `n` entries. */
static void given(HDC dc, HPALETTE pal, const char *what)
{
    struct {
        BITMAPINFOHEADER h;
        WORD w[256];
    } b;
    HBITMAP bm = CreateCompatibleBitmap(dc, 16, 1);
    HDC m = CreateCompatibleDC(dc);
    BYTE bits[16];
    char line[3][400];
    int i, k, o[3] = {0, 0, 0};
    ZeroMemory(&b, sizeof b);
    b.h.biSize = 40;
    b.h.biWidth = 16;
    b.h.biHeight = 1;
    b.h.biPlanes = 1;
    b.h.biBitCount = 8;
    for (i = 0; i < 256; i++)
        b.w[i] = i;
    SelectPalette(dc, pal, 0);
    RealizePalette(dc);
    for (i = 0; i < N; i++) {
        FillMemory(bits, 16, at[i]);
        for (k = 0; k < 3; k++) {
            PatBlt(dc, 0, 0, 16, 1, WHITENESS);
            if (k == 0) {
                StretchDIBits(dc, 0, 0, 16, 1, 0, 0, 16, 1, bits, (BITMAPINFO *)&b, DIB_PAL_COLORS,
                              SRCCOPY);
            } else if (k == 1) {
                SetDIBitsToDevice(dc, 0, 0, 16, 1, 0, 0, 0, 1, bits, (BITMAPINFO *)&b,
                                  DIB_PAL_COLORS);
            } else {
                HBITMAP old;
                SetDIBits(dc, bm, 0, 1, bits, (BITMAPINFO *)&b, DIB_PAL_COLORS);
                old = SelectObject(m, bm);
                BitBlt(dc, 0, 0, 16, 1, m, 0, 0, SRCCOPY);
                SelectObject(m, old);
            }
            o[k] += wsprintfA(line[k] + o[k], "%d>%lX ", at[i], raw(dc, 0, 0));
        }
    }
    put("StretchDIBits, %s: %s", what, line[0]);
    put("SetDIBitsToDevice, %s: %s", what, line[1]);
    put("SetDIBits, %s: %s", what, line[2]);
    DeleteDC(m);
    DeleteObject(bm);
    SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), 0);
}

static void mono(HDC screen, HPALETTE pal, const char *what)
{
    BYTE *bits, m[32];
    HDC a = CreateCompatibleDC(screen), b = CreateCompatibleDC(screen);
    HBITMAP s = section(screen, 8, DIB_RGB_COLORS, &bits), d = CreateBitmap(16, 1, 1, 1, 0);
    static const COLORREF bk[] = {PALETTEINDEX(5), PALETTEINDEX(200), 0x10FF0005, 0x10FF00C8,
                                  RGB(5, 5, 5), RGB(5, 0, 0), RGB(200, 0, 0), PALETTERGB(5, 5, 5)};
    int i;
    SelectObject(a, s);
    SelectObject(b, d);
    SelectPalette(a, pal, 0);
    GdiFlush();
    for (i = 0; i < 16; i++)
        bits[i] = i < 13 ? at[i] : 3;
    bits[13] = 67;
    for (i = 0; i < 8; i++) {
        SetBkColor(a, bk[i]);
        PatBlt(b, 0, 0, 16, 1, BLACKNESS);
        BitBlt(b, 0, 0, 16, 1, a, 0, 0, SRCCOPY);
        GetBitmapBits(d, 2, m);
        put("%s, background %08lX: ones %02X%02X", what, bk[i], m[0], m[1]);
    }
    DeleteDC(a);
    DeleteDC(b);
    DeleteObject(s);
    DeleteObject(d);
}

static void blits(HDC dc, HPALETTE pal, HPALETTE onto, const char *what)
{
    BYTE *bits;
    HDC m = CreateCompatibleDC(dc);
    HBITMAP s;
    char line[600];
    RGBQUAD q[256];
    int i, o = 0;
    SelectPalette(dc, onto, 0);
    RealizePalette(dc);
    SelectPalette(m, pal, 0);
    s = section(m, 8, DIB_PAL_COLORS, &bits);
    SelectObject(m, s);
    GetDIBColorTable(m, 0, 256, q);
    for (i = 0; i < N; i++) {
        GdiFlush();
        FillMemory(bits, 16, at[i]);
        BitBlt(dc, 0, 0, 16, 1, m, 0, 0, SRCCOPY);
        o += wsprintfA(line + o, "%d:%02X%02X%02X>%lX ", at[i], q[at[i]].rgbRed, q[at[i]].rgbGreen,
                       q[at[i]].rgbBlue, raw(dc, 0, 0));
    }
    put("%s: %s", what, line);
    DeleteDC(m);
    DeleteObject(s);
    SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), 0);
}

static void all(HWND w)
{
    HDC dc = GetDC(w), m = CreateCompatibleDC(dc);
    HPALETTE x256 = palette(256, 1), x2 = palette(2, 1), c50 = palette(50, 0),
             b50 = palette_blue(50, 0, 1);
    HPALETTE pals[3];
    int counts[3] = {256, 2, 50}, i, b;
    static const int depths[] = {16, 24, 32};
    char name[80];
    pals[0] = x256;
    pals[1] = x2;
    pals[2] = c50;
    put("== %d bits, palette device %d", GetDeviceCaps(dc, BITSPIXEL),
        !!(GetDeviceCaps(dc, RASTERCAPS) & RC_PALETTE));
    for (i = 0; i < 3; i++) {
        const char *kind = i < 2 ? "explicit" : "colors";
        HBITMAP old, bm;
        wsprintfA(name, "window, %s", kind);
        draws(name, dc, 0, 0, pals[i], counts[i]);
        for (b = 0; b < 3; b++) {
            BYTE *bits;
            bm = section(dc, depths[b], DIB_RGB_COLORS, &bits);
            old = SelectObject(m, bm);
            wsprintfA(name, "section of %d bits, %s", depths[b], kind);
            draws(name, m, bits, depths[b], pals[i], counts[i]);
            SelectObject(m, old);
            DeleteObject(bm);
        }
        bm = CreateBitmap(16, 1, 1, 1, 0);
        old = SelectObject(m, bm);
        wsprintfA(name, "monochrome bitmap, %s", kind);
        draws(name, m, 0, 0, pals[i], counts[i]);
        SelectObject(m, old);
        DeleteObject(bm);
    }
    mono(dc, x256, "to mono, explicit 256");
    mono(dc, x2, "to mono, explicit 2");
    mono(dc, c50, "to mono, colors 50");
    blits(dc, x256, x256, "blit, explicit table, explicit window");
    blits(dc, x256, GetStockObject(DEFAULT_PALETTE), "blit, explicit table, default window");
    blits(dc, x256, c50, "blit, explicit table, colors window");
    blits(dc, c50, c50, "blit, colors table, colors window");
    blits(dc, c50, x256, "blit, colors table, explicit window");
    for (b = 0; b < 5; b++) {
        static const int from[] = {1, 4, 16, 24, 32};
        mono_of(dc, x256, from[b], "to mono, explicit 256");
        mono_of(dc, c50, from[b], "to mono, colors 50");
    }
    given(dc, x256, "explicit 256");
    given(dc, x2, "explicit 2");
    given(dc, c50, "colors 50");
    given(dc, b50, "colors 50 with blue");
    DeleteDC(m);
    ReleaseDC(w, dc);
    DeleteObject(x256);
    DeleteObject(x2);
    DeleteObject(c50);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    DEVMODEA d;
    HWND w;
    MSG msg;
    DeleteFileA("C:\\PRB\\DIBBLT.TXT");
    put("GetVersion %08lX", GetVersion());
    w = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 200, 100, 0, 0,
                        inst, 0);
    SetForegroundWindow(w);
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&msg);
    all(w);
    ZeroMemory(&d, sizeof d);
    d.dmSize = sizeof d;
    d.dmBitsPerPel = 16;
    d.dmPelsWidth = 640;
    d.dmPelsHeight = 480;
    d.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    put("ChangeDisplaySettings(16) = %ld", ChangeDisplaySettingsA(&d, 0));
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&msg);
    all(w);
    put("done");
    return 0;
}

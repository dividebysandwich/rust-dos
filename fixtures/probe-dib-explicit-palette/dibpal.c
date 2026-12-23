/* DIBPAL.EXE: which pixel of a DIB section a color draws, as its color
 * table and the DC's palette vary. Brandish 4 draws its characters in a
 * 1-bit section made with DIB_PAL_COLORS and a table of zeros, with the
 * text color PALETTEINDEX(1) and a palette of PC_EXPLICIT entries. Writes
 * C:\PRB\DIBPAL.TXT. */
#include <windows.h>
#include <stdarg.h>

static void say(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    HANDLE f;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = 13;
    line[n++] = 10;
    f = CreateFileA("C:\\PRB\\DIBPAL.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &w, 0);
    CloseHandle(f);
}

/* Palettes of two entries: (0,0,0) and (1,0,0) with PC_EXPLICIT, the same
 * without flags, black and white, and two explicit entries reversed. */
static const struct {
    const char *name;
    PALETTEENTRY e[2];
} pals[] = {
    {"explicit 0,1", {{0, 0, 0, PC_EXPLICIT}, {1, 0, 0, PC_EXPLICIT}}},
    {"explicit 1,0", {{1, 0, 0, PC_EXPLICIT}, {0, 0, 0, PC_EXPLICIT}}},
    {"colors 0,1", {{0, 0, 0, 0}, {1, 0, 0, 0}}},
    {"black, white", {{0, 0, 0, 0}, {255, 255, 255, 0}}},
    {"white, black", {{255, 255, 255, 0}, {0, 0, 0, 0}}},
};

static HPALETTE pal(int i)
{
    struct { WORD version, count; PALETTEENTRY e[2]; } p;
    p.version = 0x300;
    p.count = 2;
    p.e[0] = pals[i].e[0];
    p.e[1] = pals[i].e[1];
    return CreatePalette((LOGPALETTE *)&p);
}

static const struct {
    const char *name;
    COLORREF c;
} colors[] = {
    {"index 0", PALETTEINDEX(0)}, {"index 1", PALETTEINDEX(1)}, {"index 2", PALETTEINDEX(2)},
    {"index 3", PALETTEINDEX(3)}, {"index 255", PALETTEINDEX(255)},
    {"black", RGB(0, 0, 0)}, {"1,0,0", RGB(1, 0, 0)}, {"white", RGB(255, 255, 255)},
    {"pal white", PALETTERGB(255, 255, 255)}, {"pal 1,0,0", PALETTERGB(1, 0, 0)},
    {"dib 1", 0x10FF0001},
};

/* The table: `usage` 1 with the words w0, w1, ... or 0 with gray RGBQUADs. */
static void section(const char *name, int bpp, int usage, int table, int p, int before)
{
    struct { BITMAPINFOHEADER h; DWORD t[256]; } bi;
    HDC dc = CreateCompatibleDC(0);
    HPALETTE hp = p < 0 ? 0 : pal(p), old = 0;
    BYTE *bits = 0;
    HBITMAP bm;
    HFONT font;
    RGBQUAD q[4];
    WORD *w = (WORD *)bi.t;
    char out[300];
    int i, n = 1 << bpp, k, c = sizeof colors / sizeof *colors;
    memset(&bi, 0, sizeof bi);
    bi.h.biSize = 40;
    bi.h.biWidth = 32;
    bi.h.biHeight = -32;
    bi.h.biPlanes = 1;
    bi.h.biBitCount = bpp;
    for (i = 0; i < n; i++) {
        if (!usage)
            bi.t[i] = table == 0 ? 0 : (table == 1 ? i : n - 1 - i) * 255 / (n - 1) * 0x10101;
        else if (table == 9)
            bi.t[i] = i & 1; /* the game's: a DWORD for each */
        else
            w[i] = table == 0 ? 0 : table == 1 ? i : n - 1 - i;
    }
    if (hp && before)
        old = SelectPalette(dc, hp, 0);
    bm = CreateDIBSection(dc, (BITMAPINFO *)&bi, usage, (void **)&bits, 0, 0);
    if (!bm) {
        say("%s: no section", name);
        DeleteDC(dc);
        return;
    }
    SelectObject(dc, bm);
    if (hp && !before)
        old = SelectPalette(dc, hp, 0);
    font = CreateFontA(16, 8, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0, 1, 0x11, "Courier New");
    SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT);
    memset(q, 0, sizeof q);
    k = GetDIBColorTable(dc, 0, 4, q);
    say("== %s, %d bits, usage %d table %d, palette %s%s: table %d %06lX %06lX %06lX %06lX", name,
        bpp, usage, table, p < 0 ? "default" : pals[p].name, p < 0 ? "" : before ? " before" : " after",
        k, *(DWORD *)&q[0], *(DWORD *)&q[1], *(DWORD *)&q[2], *(DWORD *)&q[3]);
    for (i = 0; i < c; i++) {
        BYTE pix[2], txt[2], brush[2];
        COLORREF got;
        HBRUSH b;
        RECT r = {0, 0, 32, 32};
        for (k = 0; k < 2; k++) {
            int y, x;
            BYTE fill = k ? 0xFF : 0;
            memset(bits, fill, bpp * 4 * 32);
            SetPixel(dc, 0, 0, colors[i].c);
            GdiFlush();
            pix[k] = bits[0] >> (8 - bpp);
            got = GetPixel(dc, 0, 0);
            memset(bits, fill, bpp * 4 * 32);
            SetTextColor(dc, colors[i].c);
            TextOutA(dc, 0, 0, "HH", 2);
            GdiFlush();
            /* The value of the first pixel that isn't the fill. */
            txt[k] = 0xEE;
            for (y = 0; y < 32 && txt[k] == 0xEE; y++)
                for (x = 0; x < 32; x++) {
                    int s = 8 - bpp - (x * bpp & 7);
                    BYTE v = bits[y * bpp * 4 + x * bpp / 8] >> s & (n - 1);
                    if (v != (fill & (n - 1))) {
                        txt[k] = v;
                        break;
                    }
                }
            memset(bits, fill, bpp * 4 * 32);
            b = CreateSolidBrush(colors[i].c);
            FillRect(dc, &r, b);
            GdiFlush();
            brush[k] = bits[0] >> (8 - bpp);
            DeleteObject(b);
        }
        wsprintfA(out, "  %s: SetPixel %X %X GetPixel %08lX text %X %X brush %X %X", colors[i].name,
                  pix[0], pix[1], got, txt[0], txt[1], brush[0], brush[1]);
        say("%s nearest %08lX", out, GetNearestColor(dc, colors[i].c));
    }
    if (old)
        SelectPalette(dc, old, 0);
    DeleteDC(dc);
    DeleteObject(bm);
    DeleteObject(font);
    if (hp)
        DeleteObject(hp);
}

static void pass(void)
{
    HDC s = GetDC(0);
    int p;
    say("version=%08lX, %d bits", GetVersion(), GetDeviceCaps(s, BITSPIXEL));
    ReleaseDC(0, s);
    section("Brandish 4", 1, 1, 9, 0, 0);
    for (p = -1; p < 5; p++) {
        section("zeros", 1, 1, 0, p, 0);
        section("identity", 1, 1, 1, p, 0);
        section("reversed", 1, 1, 2, p, 0);
        section("identity", 1, 1, 1, p, 1);
        section("gray", 1, 0, 1, p, 0);
        section("gray reversed", 1, 0, 2, p, 0);
        section("all black", 1, 0, 0, p, 0);
    }
    for (p = -1; p < 3; p++) {
        section("identity", 4, 1, 1, p, 0);
        section("zeros", 4, 1, 0, p, 0);
        section("gray", 4, 0, 1, p, 0);
        section("identity", 8, 1, 1, p, 0);
        section("zeros", 8, 1, 0, p, 0);
        section("gray", 8, 0, 1, p, 0);
    }
}

/* All of it at the display's own depth, then at 16 and 8 bits. */
int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int depths[] = {16, 8};
    DEVMODEA m;
    int i;
    pass();
    for (i = 0; i < 2; i++) {
        memset(&m, 0, sizeof m);
        m.dmSize = sizeof m;
        m.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
        m.dmBitsPerPel = depths[i];
        m.dmPelsWidth = 640;
        m.dmPelsHeight = 480;
        say("ChangeDisplaySettings(%d) = %ld", depths[i], ChangeDisplaySettingsA(&m, 0));
        pass();
    }
    say("done");
    return 0;
}

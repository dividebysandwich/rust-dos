/* COLOUR16.EXE: the 16-bit pixels that GDI makes of the system's colours
   and of grays given as COLORREFs, a solid brush's dither, pattern brushes,
   TransparentBlt's colour and the background colour of a blit to 1 bit.
   Logs C:\COLOUR16.LOG. Run it on a desktop of 16 bits a pixel, or let it
   set one. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HDC screen, to, from;
static HBITMAP sheet;
static WORD got[64 * 64];

static struct {
    BITMAPINFOHEADER h;
    DWORD q[256];
} info;

static void clear(void)
{
    PatBlt(to, 0, 0, 64, 64, WHITENESS);
}

static void read(void)
{
    GdiFlush();
    GetBitmapBits(sheet, sizeof got, got);
}

static void head(int w, int h, int bits)
{
    memset(&info.h, 0, sizeof info.h);
    info.h.biSize = sizeof info.h;
    info.h.biWidth = w;
    info.h.biHeight = h;
    info.h.biPlanes = 1;
    info.h.biBitCount = (WORD)bits;
}

static DWORD quad(COLORREF c)
{
    return (DWORD)GetRValue(c) << 16 | GetGValue(c) << 8 | GetBValue(c);
}

/* One colour by each way that takes it. */
static void ways(COLORREF c)
{
    HPEN p = CreatePen(PS_SOLID, 1, c), was;
    HBRUSH b = CreateSolidBrush(c);
    RECT r;
    BYTE px[4] = {0};
    HBITMAP d, old;
    void *mem;
    clear();
    SetPixel(to, 0, 0, c);
    was = SelectObject(to, p);
    MoveToEx(to, 1, 0, 0);
    LineTo(to, 2, 0);
    DeleteObject(SelectObject(to, was));
    SetRect(&r, 2, 0, 3, 1);
    SetBkColor(to, c);
    ExtTextOut(to, 0, 0, ETO_OPAQUE, &r, "", 0, 0);
    head(1, 1, 8);
    info.q[0] = quad(c);
    StretchDIBits(to, 3, 0, 1, 1, 0, 0, 1, 1, px, (BITMAPINFO *)&info, 0, SRCCOPY);
    head(1, 1, 24);
    *(DWORD *)px = quad(c);
    d = CreateDIBSection(screen, (BITMAPINFO *)&info, 0, &mem, 0, 0);
    memcpy(mem, px, 4);
    old = SelectObject(from, d);
    BitBlt(to, 4, 0, 1, 1, from, 0, 0, SRCCOPY);
    DeleteObject(SelectObject(from, old));
    SetRect(&r, 8, 0, 12, 4);
    FillRect(to, &r, b);
    DeleteObject(b);
    read();
    fprintf(out, "%06lX pixel %04X pen %04X text %04X table %04X 24-bit %04X nearest %06lX brush %04X %04X %04X %04X\n",
            quad(c), got[0], got[1], got[2], got[3], got[4], quad(GetNearestColor(to, c)), got[8],
            got[9], got[64 + 8], got[64 + 9]);
}

/* A solid brush over 8x8 pixels, whose origin is 0,0. */
static void dither(COLORREF c)
{
    HBRUSH b = CreateSolidBrush(c);
    RECT r;
    int x, y;
    SetRect(&r, 0, 0, 16, 16);
    clear();
    FillRect(to, &r, b);
    DeleteObject(b);
    read();
    fprintf(out, "brush %06lX", quad(c));
    for (y = 0; y < 8; ++y) {
        fprintf(out, " |");
        for (x = 0; x < 8; ++x)
            fprintf(out, " %04X", got[64 * y + x]);
    }
    for (x = 0; x < 64; ++x)
        if (got[64 * (x / 8 + 8) + x % 8 + 8] != got[64 * (x / 8) + x % 8])
            break;
    fprintf(out, " | %s\n", x == 64 ? "repeats" : "doesn't repeat");
}

/* An 8x8 pattern of 64 colours, from bits of each depth. */
static void pattern(int bits, int dib)
{
    HBRUSH b;
    HBITMAP d = 0;
    void *mem;
    int x;
    RECT r;
    static struct {
        BITMAPINFOHEADER h;
        BYTE rest[1024 + 256];
    } packed;
    BYTE px[256] = {0};
    head(8, 8, bits);
    for (x = 0; x < 64; ++x) {
        DWORD c = (DWORD)((x * 37 + 11) & 255) << 16 | ((x * 73 + 29) & 255) << 8 | ((x * 151 + 83) & 255);
        int at = (7 - x / 8) * 8 + x % 8;
        info.q[x] = c;
        if (bits == 8)
            px[at] = (BYTE)x;
        else if (bits == 16)
            ((WORD *)px)[at] = (WORD)((x * 40503u + 12345u) & 0x7FFF);
        else if (bits == 24)
            memcpy(px + 3 * at, &c, 3);
        else
            ((DWORD *)px)[at] = c;
    }
    if (dib) {
        packed.h = info.h;
        memcpy(packed.rest, info.q, bits == 8 ? 1024 : 0);
        memcpy(packed.rest + (bits == 8 ? 1024 : 0), px, 8 * bits);
        b = CreateDIBPatternBrushPt(&packed, DIB_RGB_COLORS);
    } else {
        d = CreateDIBSection(screen, (BITMAPINFO *)&info, 0, &mem, 0, 0);
        memcpy(mem, px, 8 * bits);
        b = CreatePatternBrush(d);
    }
    SetRect(&r, 0, 0, 8, 8);
    clear();
    FillRect(to, &r, b);
    DeleteObject(b);
    if (d)
        DeleteObject(d);
    read();
    fprintf(out, "%s pattern of %d bits", dib ? "DIB" : "bitmap", bits);
    for (x = 0; x < 64; ++x)
        fprintf(out, " %04X", got[64 * (x / 8) + x % 8]);
    fprintf(out, "\n");
}

typedef BOOL(WINAPI *blt)(HDC, int, int, int, int, HDC, int, int, int, int, UINT);

/* Which source pixels a TransparentBlt leaves out for the colour `c`: the
   source has a pixel of each green and of each red. */
static void transparent(blt f, COLORREF c)
{
    HBITMAP s = CreateCompatibleBitmap(screen, 64, 2), old;
    static WORD v[128];
    int x;
    for (x = 0; x < 64; ++x) {
        v[x] = (WORD)(x << 5);
        v[64 + x] = (WORD)((x & 31) << 11 | 0x0400);
    }
    SetBitmapBits(s, 256, v);
    old = SelectObject(from, s);
    clear();
    f(to, 0, 0, 64, 2, from, 0, 0, 64, 2, c);
    SelectObject(from, old);
    DeleteObject(s);
    read();
    fprintf(out, "TransparentBlt of %06lX leaves out", quad(c));
    for (x = 0; x < 128; ++x)
        if (got[x] == 0xFFFF || got[x] == 0x7FFF)
            fprintf(out, " %04X", v[x]);
    fprintf(out, "\n");
}

/* Whether an 8-, 4- or 1-bit picture of w x h pixels, of a table with
   `used` entries, is drawn with colours half a step darker ('d') or cut
   off ('c'): its pixels are of entry 1, 3066EA. `how` is the call, and
   `same` leaves the table's other entries black. */
static char kind(int bits, int w, int h, int used, int how, int same)
{
    static BYTE px[64 * 1024];
    HBITMAP d = 0, old = 0;
    void *mem;
    int x;
    head(w, h, bits);
    info.h.biClrUsed = used;
    for (x = 0; x < 256; ++x)
        info.q[x] = same ? 0
                         : (DWORD)((x * 37 + 11) & 255) << 16 | ((x * 73 + 29) & 255) << 8 |
                               ((x * 151 + 83) & 255);
    info.q[1] = 0x3066EA;
    memset(px, bits == 8 ? 1 : bits == 4 ? 0x11 : 0xFF, sizeof px);
    PatBlt(to, 0, 0, 1, 1, WHITENESS);
    if (how < 2) {
        d = CreateDIBSection(screen, (BITMAPINFO *)&info, 0, &mem, 0, 0);
        memcpy(mem, px, ((w * bits + 31) / 32 * 4) * h);
        old = SelectObject(from, d);
    }
    switch (how) {
    case 0: BitBlt(to, 0, 0, w, h, from, 0, 0, SRCCOPY); break;
    case 1: StretchBlt(to, 0, 0, 2 * w, h, from, 0, 0, w, h, SRCCOPY); break;
    case 2: SetDIBitsToDevice(to, 0, 0, w, h, 0, 0, 0, h, px, (BITMAPINFO *)&info, 0); break;
    case 3:
        StretchDIBits(to, 0, 0, w, h, 0, 0, w, h, px, (BITMAPINFO *)&info, 0, SRCCOPY);
        break;
    }
    if (d)
        DeleteObject(SelectObject(from, old));
    GdiFlush();
    GetBitmapBits(sheet, 2, got);
    x = got[0] & 31;
    return (char)(x == 28 ? 'd' : x == 29 ? 'c' : '?');
}

/* The kinds of widths 1 to 320, as runs. */
static void runs(int bits, int h, int used, int how, int same)
{
    int w, first = 1;
    char last = kind(bits, 1, h, used, how, same), k;
    for (w = 2; w <= 321; ++w) {
        k = w > 320 ? 0 : kind(bits, w, h, used, how, same);
        if (k != last) {
            fprintf(out, " %c %d-%d", last, first, w - 1);
            first = w;
            last = k;
        }
    }
    fprintf(out, "\n");
}

static void sizes(void)
{
    static const char *hows[] = {"BitBlt", "StretchBlt x2", "SetDIBitsToDevice", "StretchDIBits"};
    static const int depths[] = {8, 4, 1}, useds[] = {0, 16, 2};
    int d, how, h, same, u;
    for (d = 0; d < 3; ++d)
        for (how = 0; how < 4; ++how)
            for (same = 0; same < 2; ++same)
                for (h = 1; h < 20; h = h == 1 ? 2 : h == 2 ? 5 : h * 3 + 1) {
                    fprintf(out, "%d bits, %s, %s, height %d:", depths[d], hows[how],
                            same ? "black table" : "mixed table", h);
                    runs(depths[d], h, 0, how, same);
                }
    for (u = 0; u < 3; ++u)
        for (h = 1; h < 3; ++h) {
            fprintf(out, "8 bits, StretchDIBits, %d used, height %d:", useds[u], h);
            runs(8, h, useds[u], 3, 0);
        }
}

/* Which pixels of a 16-bit bitmap are 1 in a monochrome one after a BitBlt
   with the background colour `c`: the bitmap has a pixel of each green, of
   each red, and 64 near white. `section` makes it a DIB section, whose
   pixels are 5:5:5. */
static void mono(COLORREF c, int section)
{
    HBITMAP s, m = CreateBitmap(64, 3, 1, 1, 0), olds, oldm;
    HDC one = CreateCompatibleDC(screen);
    static WORD v[192], bits[12];
    void *mem;
    int x, y;
    for (x = 0; x < 64; ++x) {
        v[x] = (WORD)(section ? (x & 31) << 5 : x << 5);
        v[64 + x] = (WORD)((x & 31) << (section ? 10 : 11) | 0x0200);
        v[128 + x] = section ? (WORD)((31 - (x & 3)) << 10 | (31 - (x >> 2 & 3)) << 5 | (31 - (x >> 4)))
                             : (WORD)((31 - (x & 1)) << 11 | (63 - (x >> 1 & 7)) << 5 | (31 - (x >> 4)));
    }
    if (section) {
        head(64, -3, 16);
        s = CreateDIBSection(screen, (BITMAPINFO *)&info, 0, &mem, 0, 0);
        memcpy(mem, v, sizeof v);
    } else {
        s = CreateCompatibleBitmap(screen, 64, 3);
        SetBitmapBits(s, sizeof v, v);
    }
    olds = SelectObject(from, s);
    oldm = SelectObject(one, m);
    SetBkColor(from, c);
    BitBlt(one, 0, 0, 64, 3, from, 0, 0, SRCCOPY);
    GdiFlush();
    GetBitmapBits(m, sizeof bits, bits);
    fprintf(out, "%s to 1 bit, background %06lX, is 1 for", section ? "section" : "bitmap", quad(c));
    for (y = 0; y < 3; ++y)
        for (x = 0; x < 64; ++x)
            if (((BYTE *)bits)[8 * y + x / 8] >> (7 - x % 8) & 1)
                fprintf(out, " %04X", v[64 * y + x]);
    fprintf(out, "\n");
    SetBkColor(from, 0xFFFFFF);
    DeleteObject(SelectObject(from, olds));
    DeleteObject(SelectObject(one, oldm));
    DeleteDC(one);
}

int main(void)
{
    static const COLORREF fixed[] = {
        0x000000, 0x000080, 0x008000, 0x008080, 0x800000, 0x800080, 0x808000, 0xC0C0C0,
        0xC0DCC0, 0xF0CAA6, 0xF0FBFF, 0xA4A0A0, 0x808080, 0x0000FF, 0x00FF00, 0x00FFFF,
        0xFF0000, 0xFF00FF, 0xFFFF00, 0xFFFFFF, 0xC8D0D4, 0xC1C0C0, 0xC0C0C1, 0xBFC0C0,
        0xC0C0BF, 0xC1C1C1, 0x818080, 0x800081, 0x000081, 0x0000C0, 0x00C000, 0xC00000,
        0x808000, 0x808081, 0x7F7F7F, 0xA5A0A0, 0xF1FBFF, 0xC0C000};
    static const COLORREF whites[] = {0xFFFFFF, 0xFFFEFF, 0xFFFDFF, 0xFFFCFF, 0xFFFBFF, 0xFFF8FF,
                                      0xFEFEFE, 0xFBFDFB, 0xF8FCF8, 0xF8F8F8, 0xF7FBF7, 0x000000,
                                      0x010101, 0x040404};
    static const int depths[] = {8, 16, 24, 32};
    DEVMODE m;
    HMODULE ms;
    blt f;
    int x, y;
    out = fopen("C:\\COLOUR16.LOG", "w");
    memset(&m, 0, sizeof m);
    m.dmSize = sizeof m;
    m.dmBitsPerPel = 16;
    m.dmPelsWidth = 640;
    m.dmPelsHeight = 480;
    m.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    fprintf(out, "mode %ld\n", ChangeDisplaySettings(&m, CDS_FULLSCREEN));
    screen = GetDC(0);
    fprintf(out, "depth %d\n", GetDeviceCaps(screen, BITSPIXEL));
    to = CreateCompatibleDC(screen);
    from = CreateCompatibleDC(screen);
    sheet = CreateCompatibleBitmap(screen, 64, 64);
    SelectObject(to, sheet);
    for (x = 0; x < sizeof fixed / sizeof *fixed; ++x)
        ways(fixed[x]);
    fprintf(out, "GetSysColor\n");
    for (x = 0; x < 25; ++x)
        ways(GetSysColor(x));
    fprintf(out, "grays\n");
    for (x = 0; x < 32; ++x)
        ways(RGB(x, x, x));
    for (x = 0; x < 9; ++x)
        dither(RGB(100 + x, 100 + x, 100 + x));
    for (x = 1; x < 8; x += 2) {
        dither(RGB(100 + x, 0, 0));
        dither(RGB(0, 100 + x, 0));
        dither(RGB(0, 0, 100 + x));
    }
    dither(RGB(3, 3, 3));
    dither(RGB(253, 253, 253));
    dither(RGB(212, 208, 200));
    for (x = 0; x < 4; ++x) {
        pattern(depths[x], 0);
        pattern(depths[x], 1);
    }
    sizes();
    ms = LoadLibrary("MSIMG32.DLL");
    f = ms ? (blt)GetProcAddress(ms, "TransparentBlt") : 0;
    fprintf(out, "TransparentBlt %s\n", f ? "found" : "missing");
    if (f)
        for (x = 0; x < 24; ++x)
            transparent(f, RGB(0, 32 + x, 0));
    if (f)
        for (x = 0; x < 24; ++x)
            transparent(f, RGB(32 + x, 132, 0));
    for (y = 0; y < 2; ++y) {
        for (x = 0; x < sizeof whites / sizeof *whites; ++x)
            mono(whites[x], y);
        for (x = 0; x < 24; ++x)
            mono(RGB(0, 32 + x, 0), y);
        for (x = 0; x < 24; ++x)
            mono(RGB(32 + x, y ? 132 : 66, 0), y);
    }
    DeleteDC(from);
    DeleteDC(to);
    ReleaseDC(0, screen);
    ChangeDisplaySettings(0, 0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

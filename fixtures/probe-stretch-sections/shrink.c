/* Whether a StretchBlt that shrinks 4 by 2 pixels to 2 by 1 in
   BLACKONWHITE merges the pixels it leaves out into those it shows, from
   DIB sections of each depth and a bitmap of the screen's format to a
   window, a bitmap and sections, on desktops of 8, 16, 24 and 32 bits.
   README.md says how to run it. */
#include <windows.h>

static HANDLE out;
static char line[400];

static void put(LPCSTR text) {
    DWORD n;
    WriteFile(out, text, lstrlenA(text), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

static LPCSTR kinds[] = {"1", "4", "8", "16 555", "16 565", "24", "32", "bitmap", "window"};
enum { SECTIONS = 7, SCREENS = 7, WND = 8 };

/* A DC with a new 8 by 8 bitmap of a kind, or the window's DC. */
static struct { BITMAPINFOHEADER h; RGBQUAD c[256]; } info;
/* The pixels of the last section, for StretchDIBits. */
static void *pixels;

static HDC make(HDC window, int kind) {
    static const WORD bits[SECTIONS] = {1, 4, 8, 16, 16, 24, 32};
    HDC dc;
    int i, last;
    if (kind == WND) return window;
    dc = CreateCompatibleDC(window);
    if (kind == SCREENS) {
        SelectObject(dc, CreateCompatibleBitmap(window, 8, 8));
        return dc;
    }
    ZeroMemory(&info, sizeof info);
    info.h.biSize = sizeof info.h;
    info.h.biWidth = 8;
    info.h.biHeight = 8;
    info.h.biPlanes = 1;
    info.h.biBitCount = bits[kind];
    if (kind == 4) {
        info.h.biCompression = BI_BITFIELDS;
        ((DWORD *)info.c)[0] = 0xF800;
        ((DWORD *)info.c)[1] = 0x07E0;
        ((DWORD *)info.c)[2] = 0x001F;
    } else if (kind < 3) {
        last = (1 << bits[kind]) - 1;
        for (i = 0; i <= last; i++)
            info.c[i].rgbRed = info.c[i].rgbGreen = info.c[i].rgbBlue = (BYTE)(i * 255 / last);
    }
    SelectObject(dc, CreateDIBSection(window, (BITMAPINFO *)&info, DIB_RGB_COLORS, &pixels, NULL, 0));
    return dc;
}

/* Each target pixel as the source pixels, 0 to 7, that change it when they
   alone turn black in a white source. */
static void one(HDC to, HDC from, int mode, DWORD rop, BOOL back, void *dib) {
    COLORREF white[2], c;
    int k, i;
    char shown[2][10] = {"", ""};
    for (k = -1; k < 8; k++) {
        PatBlt(from, 0, 0, 8, 8, WHITENESS);
        if (k >= 0) PatBlt(from, k % 4, k / 4, 1, 1, BLACKNESS);
        PatBlt(to, 0, 0, 8, 8, WHITENESS);
        SetStretchBltMode(to, mode);
        GdiFlush();
        if (dib)
            StretchDIBits(to, back ? 1 : 0, 0, back ? -2 : 2, 1, 0, 6, 4, 2, dib, (BITMAPINFO *)&info,
                          DIB_RGB_COLORS, rop);
        else
            StretchBlt(to, back ? 1 : 0, 0, back ? -2 : 2, 1, from, 0, 0, 4, 2, rop);
        for (i = 0; i < 2; i++) {
            c = GetPixel(to, i, 0);
            if (k < 0) white[i] = c;
            else if (c != white[i]) wsprintfA(shown[i] + lstrlenA(shown[i]), "%d", k);
        }
    }
    wsprintfA(line + lstrlenA(line), " %s %s", shown[0][0] ? shown[0] : "-", shown[1][0] ? shown[1] : "-");
}

/* The sources of the second part: the first part's, an 8-bit section whose
   table runs from white to black, and the 8-bit pixels as RLE8 codes. */
enum { OTHER = 9, RLE = 10 };

/* An 8 by 8 RLE8 DIB of index 255, but for the pixel k (as `more` counts
   them, from the top row) of index 0. */
static BYTE codes[8 * (8 * 2 + 2) + 2];
static void encode(int k, BYTE all, BYTE odd) {
    BYTE *p = codes;
    int x, y;
    for (y = 7; y >= 0; y--) {
        for (x = 0; x < 8; x++) {
            *p++ = 1;
            *p++ = k >= 0 && x == k % 8 && y == k / 8 ? odd : all;
        }
        *p++ = 0;
        *p++ = 0;
    }
    *p++ = 0;
    *p++ = 1;
}

/* A stretch of the second part: sizes, which sides run back across and
   down, and the mode. */
typedef struct {
    int sw, sh, dw, dh;
    BOOL to_x, from_x, to_y, from_y;
    int mode;
} CASE;

/* As `one`, for the case c: the source pixels count across, then down. In
   WHITEONBLACK one white pixel in a black source. */
static void more(HDC to, HDC from, const CASE *c, void *dib, BOOL rle) {
    COLORREF blank[5], got;
    char shown[5][12];
    BOOL light = c->mode == WHITEONBLACK;
    int k, i, n = c->dw * c->dh;
    for (i = 0; i < n; i++) shown[i][0] = 0;
    for (k = -1; k < c->sw * c->sh; k++) {
        int x = k < 0 ? 0 : k % c->sw, y = k < 0 ? 0 : k / c->sw;
        int tx = c->to_x ? c->dw - 1 : 0, tw = c->to_x ? -c->dw : c->dw;
        int ty = c->to_y ? c->dh - 1 : 0, th = c->to_y ? -c->dh : c->dh;
        int fx = c->from_x ? c->sw - 1 : 0, fw = c->from_x ? -c->sw : c->sw;
        int fy = c->from_y ? c->sh - 1 : 0, fh = c->from_y ? -c->sh : c->sh;
        PatBlt(from, 0, 0, 8, 8, light ? BLACKNESS : WHITENESS);
        if (k >= 0) PatBlt(from, x, y, 1, 1, light ? WHITENESS : BLACKNESS);
        PatBlt(to, 0, 0, 8, 8, light ? BLACKNESS : WHITENESS);
        SetStretchBltMode(to, c->mode);
        GdiFlush();
        if (rle) encode(k < 0 ? k : y * 8 + x, light ? 0 : 255, light ? 255 : 0);
        if (dib)
            StretchDIBits(to, tx, ty, tw, th, fx, 8 - c->sh, fw, c->sh, rle ? codes : dib,
                          (BITMAPINFO *)&info, DIB_RGB_COLORS, SRCCOPY);
        else
            StretchBlt(to, tx, ty, tw, th, from, fx, fy, fw, fh, SRCCOPY);
        for (i = 0; i < n; i++) {
            got = GetPixel(to, i % c->dw, i / c->dw);
            if (k < 0) blank[i] = got;
            else if (got != blank[i]) wsprintfA(shown[i] + lstrlenA(shown[i]), "%d", k);
        }
    }
    for (i = 0; i < n; i++) wsprintfA(line + lstrlenA(line), " %s", shown[i][0] ? shown[i] : "-");
}

/* The second part's lines for one desktop. */
static void part2(HDC dc) {
    static const int sources[] = {2, OTHER, 3, 4, 6, SCREENS, WND, 2 + 16, OTHER + 16, RLE + 16, 3 + 16, 4 + 16, 6 + 16};
    static const int targets[] = {WND, SCREENS, 2, 3, 4, 6};
    static const CASE cases[] = {
        {4, 2, 2, 1, 0, 0, 0, 0, BLACKONWHITE}, {4, 2, 2, 1, 0, 0, 0, 0, WHITEONBLACK},
        {4, 2, 2, 1, 1, 1, 0, 0, BLACKONWHITE}, {4, 2, 2, 1, 0, 1, 0, 0, BLACKONWHITE},
        {2, 4, 1, 2, 0, 0, 1, 0, BLACKONWHITE}, {2, 4, 1, 2, 0, 0, 1, 1, BLACKONWHITE},
        {5, 1, 3, 1, 0, 0, 0, 0, COLORONCOLOR}, {5, 1, 3, 1, 0, 0, 0, 0, BLACKONWHITE},
        {5, 1, 4, 1, 0, 0, 0, 0, COLORONCOLOR}, {5, 1, 4, 1, 0, 0, 0, 0, BLACKONWHITE},
        {4, 1, 2, 2, 0, 0, 0, 0, BLACKONWHITE}, {4, 1, 5, 1, 0, 0, 0, 0, COLORONCOLOR}};
    int s, t, c, i;
    for (t = 0; t < sizeof targets / sizeof targets[0]; t++)
        for (s = 0; s < sizeof sources / sizeof sources[0]; s++) {
            int kind = sources[s] & 15;
            BOOL given = sources[s] > 15;
            HDC to, from;
            void *dib;
            /* Window to window has its own cases in probe-enh-metafile. */
            if (kind == WND && targets[t] == WND) continue;
            to = make(dc, targets[t]);
            from = make(dc, kind >= OTHER ? 2 : kind);
            dib = given ? pixels : NULL;
            if (kind == OTHER) {
                for (i = 0; i < 256; i++)
                    info.c[i].rgbRed = info.c[i].rgbGreen = info.c[i].rgbBlue = (BYTE)(255 - i);
                SetDIBColorTable(from, 0, 256, info.c);
            }
            if (kind == RLE) {
                info.h.biCompression = BI_RLE8;
                info.h.biSizeImage = sizeof codes;
            }
            wsprintfA(line, "more %s%s to %s:", given ? "StretchDIBits " : "",
                      kind == OTHER ? "8 other" : kind == RLE ? "RLE8" : kinds[kind], kinds[targets[t]]);
            for (c = 0; c < sizeof cases / sizeof cases[0]; c++) {
                if (c) lstrcatA(line, ",");
                /* A source running up isn't StretchDIBits' to have. */
                if (given && cases[c].from_y) lstrcatA(line, " none");
                else more(to, from, &cases[c], dib, kind == RLE);
            }
            put(line);
            DeleteDC(from);
            if (to != dc) DeleteDC(to);
        }
}

void start(void) {
    static const int targets[] = {WND, SCREENS, 2, 3, 4, 5, 6};
    static const int depths[] = {8, 16, 24, 32};
    DEVMODEA mode;
    HWND window;
    HDC dc;
    int d, s, t;
    LONG r;
    out = CreateFileA("C:\\PRB\\SHRINK.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    put("COLORONCOLOR | BLACKONWHITE SRCCOPY, SRCAND, NOTSRCCOPY, SRCCOPY with the target running back");
    put("more: 4x2 to 2x1 BLACKONWHITE, WHITEONBLACK, BLACKONWHITE both back, source back, 2x4 to 1x2 target up, "
        "both up, 5x1 to 3x1 COLORONCOLOR, BLACKONWHITE, 5x1 to 4x1 COLORONCOLOR, BLACKONWHITE, "
        "4x1 to 2x2 BLACKONWHITE, 4x1 to 5x1 COLORONCOLOR");
    for (d = 0; d < 4; d++) {
        ZeroMemory(&mode, sizeof mode);
        mode.dmSize = sizeof mode;
        mode.dmPelsWidth = 640;
        mode.dmPelsHeight = 480;
        mode.dmBitsPerPel = depths[d];
        mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        r = ChangeDisplaySettingsA(&mode, CDS_FULLSCREEN);
        if (r) {
            wsprintfA(line, "desktop %d bits: ChangeDisplaySettings %ld", depths[d], r);
            put(line);
            continue;
        }
        Sleep(1500);
        window = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 200, 200, NULL,
                                 NULL, NULL, NULL);
        SetForegroundWindow(window);
        Sleep(500);
        dc = GetDC(window);
        wsprintfA(line, "desktop %d bits", GetDeviceCaps(dc, BITSPIXEL));
        put(line);
        for (t = 0; t < sizeof targets / sizeof targets[0]; t++)
            for (s = 0; s < 2 * SECTIONS + 1; s++) {
                /* The sections, the bitmap, then the sections' pixels by
                   StretchDIBits. */
                int kind = s > SCREENS ? s - SCREENS - 1 : s, m;
                HDC to = make(dc, targets[t]), from = make(dc, kind);
                void *dib = s > SCREENS ? pixels : NULL;
                static const DWORD rops[] = {SRCCOPY, SRCCOPY, SRCAND, NOTSRCCOPY, SRCCOPY};
                wsprintfA(line, "%s%s to %s:", dib ? "StretchDIBits " : "", kinds[kind], kinds[targets[t]]);
                for (m = 0; m < 5; m++) {
                    one(to, from, m ? BLACKONWHITE : COLORONCOLOR, rops[m], m == 4, dib);
                    lstrcatA(line, m == 0 ? " |" : m < 4 ? "," : "");
                }
                put(line);
                DeleteDC(from);
                if (to != dc) DeleteDC(to);
            }
        part2(dc);
        ReleaseDC(window, dc);
        DestroyWindow(window);
    }
    ChangeDisplaySettingsA(NULL, 0);
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}

#pragma function(memset)
void *__cdecl memset(void *p, int c, size_t n) {
    volatile BYTE *b = p;
    while (n--) *b++ = (BYTE)c;
    return p;
}

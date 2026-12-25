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

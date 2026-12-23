#define STRICT
#include <windows.h>
#include <string.h>

typedef HANDLE HDRAWDIB;
typedef HDRAWDIB (FAR PASCAL *PFN_DrawDibOpen)(void);
typedef BOOL (FAR PASCAL *PFN_DrawDibClose)(HDRAWDIB);
typedef BOOL (FAR PASCAL *PFN_DrawDibDraw)(
    HDRAWDIB, HDC, int, int, int, int,
    LPBITMAPINFOHEADER, LPVOID, int, int, int, int, UINT);

static HFILE g_hf;
static char g_line[160];

static void put(LPCSTR s) {
    _lwrite(g_hf, s, lstrlen(s));
}

static void log_px(LPCSTR name, COLORREF c) {
    wsprintf(g_line, "%s: R=%u G=%u B=%u\r\n", name,
             (unsigned)GetRValue(c), (unsigned)GetGValue(c), (unsigned)GetBValue(c));
    put(g_line);
}

int PASCAL WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    HINSTANCE mod;
    PFN_DrawDibOpen pOpen;
    PFN_DrawDibClose pClose;
    PFN_DrawDibDraw pDraw;
    HDC scr, dc;
    HBITMAP bmp, oldbmp;
    HDRAWDIB hdd;
    static BITMAPINFOHEADER bih;
    static unsigned char bits24[16 * 16 * 3];
    int x, y;
    BOOL ok;
    (void)hInst; (void)hPrev; (void)lpCmd; (void)nShow;

    g_hf = _lcreat("C:\\PRB\\PRBDD16.TXT", 0);
    if (g_hf == HFILE_ERROR) return 1;

    mod = LoadLibrary("MSVIDEO.DLL");
    if ((UINT)mod < 32) {
        put("load_failed\r\n");
        _lclose(g_hf);
        return 1;
    }
    pOpen = (PFN_DrawDibOpen)GetProcAddress(mod, "DrawDibOpen");
    pClose = (PFN_DrawDibClose)GetProcAddress(mod, "DrawDibClose");
    pDraw = (PFN_DrawDibDraw)GetProcAddress(mod, "DrawDibDraw");

    scr = GetDC(NULL);
    dc = CreateCompatibleDC(scr);
    bmp = CreateCompatibleBitmap(scr, 32, 32);
    oldbmp = (HBITMAP)SelectObject(dc, bmp);

    memset(&bih, 0, sizeof(bih));
    bih.biSize = sizeof(bih);
    bih.biWidth = 16;
    bih.biHeight = 16;
    bih.biPlanes = 1;
    bih.biBitCount = 24;
    bih.biCompression = BI_RGB;
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            int off = (y * 16 + x) * 3;
            if (y < 8) {
                bits24[off + 0] = 255; bits24[off + 1] = 0; bits24[off + 2] = 0;
            } else {
                bits24[off + 0] = 0; bits24[off + 1] = 0; bits24[off + 2] = 255;
            }
        }
    }

    hdd = pOpen();
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 0, 16, 8, 0);
    wsprintf(g_line, "w16_dd_bu24_ysrc0_ok=%d\r\n", (int)ok);
    put(g_line);
    log_px("w16_dd_bu24_ysrc0", GetPixel(dc, 4, 4));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, 0);
    wsprintf(g_line, "w16_dd_bu24_ysrc8_ok=%d\r\n", (int)ok);
    put(g_line);
    log_px("w16_dd_bu24_ysrc8", GetPixel(dc, 4, 4));

    pClose(hdd);
    SelectObject(dc, oldbmp);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(NULL, scr);
    FreeLibrary(mod);
    put("done\r\n");
    _lclose(g_hf);
    return 0;
}

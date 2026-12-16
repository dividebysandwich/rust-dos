#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef HANDLE HDRAWDIB;
typedef HDRAWDIB (WINAPI *PFN_DrawDibOpen)(void);
typedef BOOL (WINAPI *PFN_DrawDibClose)(HDRAWDIB);
typedef BOOL (WINAPI *PFN_DrawDibDraw)(
    HDRAWDIB, HDC, int, int, int, int,
    LPBITMAPINFOHEADER, LPVOID, int, int, int, int, UINT);

#define DDF_UPDATE_VAL    0x0002
#define DDF_SAME_HDC_VAL  0x0004
#define DDF_SAME_DRAW_VAL 0x0008

static void log_px(FILE *f, const char *name, COLORREF c) {
    fprintf(f, "%s: R=%u G=%u B=%u\n", name,
            (unsigned)GetRValue(c), (unsigned)GetGValue(c), (unsigned)GetBValue(c));
}

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    HMODULE mod;
    PFN_DrawDibOpen pOpen;
    PFN_DrawDibClose pClose;
    PFN_DrawDibDraw pDraw;
    FILE *f;
    HDC scr, dc;
    HBITMAP bmp, oldbmp;
    HDRAWDIB hdd, hdd_cram;
    BITMAPINFOHEADER bih, bih_short;
    unsigned char bits24[16 * 16 * 3];
    unsigned char bits_short[16 * 8 * 3];
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD pal[256];
    } bi8, bi_cram;
    unsigned char bits8[16 * 16];
    unsigned char cram_frame[34];
    int x, y, i;
    BOOL ok;
    (void)hInst; (void)hPrev; (void)lpCmd; (void)nShow;

    f = fopen("C:\\PRB\\PRBDD.TXT", "w");
    if (!f) return 1;

    mod = LoadLibraryA("MSVFW32.DLL");
    pOpen = (PFN_DrawDibOpen)GetProcAddress(mod, "DrawDibOpen");
    pClose = (PFN_DrawDibClose)GetProcAddress(mod, "DrawDibClose");
    pDraw = (PFN_DrawDibDraw)GetProcAddress(mod, "DrawDibDraw");

    scr = GetDC(NULL);
    dc = CreateCompatibleDC(scr);
    bmp = CreateCompatibleBitmap(scr, 32, 32);
    oldbmp = (HBITMAP)SelectObject(dc, bmp);

    /* Bottom-up 24-bit 16x16: bottom 8 rows = BLUE, top 8 rows = RED. */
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

    /* Bottom-up 24-bit 16x8: bottom 4 rows = RED, top 4 rows = GREEN. */
    bih_short = bih;
    bih_short.biHeight = 8;
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 16; x++) {
            int off = (y * 16 + x) * 3;
            if (y < 4) {
                bits_short[off + 0] = 0; bits_short[off + 1] = 0; bits_short[off + 2] = 255;
            } else {
                bits_short[off + 0] = 0; bits_short[off + 1] = 255; bits_short[off + 2] = 0;
            }
        }
    }

    /* Reference: StretchDIBits with ySrc=0, dySrc=8 draws bottom (BLUE). */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    StretchDIBits(dc, 0, 0, 16, 8, 0, 0, 16, 8, bits24, (BITMAPINFO *)&bih, DIB_RGB_COLORS, SRCCOPY);
    log_px(f, "stretchdib_bu24_ysrc0", GetPixel(dc, 4, 4));

    hdd = pOpen();

    /* DrawDibDraw full bottom-up 24-bit */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    fprintf(f, "dd_bu24_full_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_full_top", GetPixel(dc, 4, 2));
    log_px(f, "dd_bu24_full_bot", GetPixel(dc, 4, 12));

    /* DrawDibDraw bottom-up 24-bit sub-rects: ySrc=0, ySrc=8, ySrc=4 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 0, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc0_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc0", GetPixel(dc, 4, 4));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc8_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc8", GetPixel(dc, 4, 4));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 4, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc4_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc4_r1", GetPixel(dc, 4, 1));
    log_px(f, "dd_bu24_ysrc4_r6", GetPixel(dc, 4, 6));

    /* Bottom-up 8-bit palettized: index 1 = RED, index 2 = BLUE */
    memset(&bi8, 0, sizeof(bi8));
    bi8.h.biSize = sizeof(BITMAPINFOHEADER);
    bi8.h.biWidth = 16;
    bi8.h.biHeight = 16;
    bi8.h.biPlanes = 1;
    bi8.h.biBitCount = 8;
    bi8.h.biCompression = BI_RGB;
    bi8.h.biClrUsed = 256;
    bi8.pal[1].rgbRed = 255;
    bi8.pal[2].rgbBlue = 255;
    for (y = 0; y < 16; y++) {
        memset(&bits8[y * 16], (y < 8) ? 2 : 1, 16);
    }
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bi8.h, bits8, 0, 0, 16, 8, 0);
    fprintf(f, "dd_bu8_ysrc0_ok=%d\n", (int)ok);
    log_px(f, "dd_bu8_ysrc0", GetPixel(dc, 4, 4));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bi8.h, bits8, 0, 8, 16, 8, 0);
    fprintf(f, "dd_bu8_ysrc8_ok=%d\n", (int)ok);
    log_px(f, "dd_bu8_ysrc8", GetPixel(dc, 4, 4));

    /* All -1 sizes at ySrc=0 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, -1, -1, &bih, bits24, 0, 0, -1, -1, 0);
    fprintf(f, "dd_bu24_neg1_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_neg1_top", GetPixel(dc, 4, 2));
    log_px(f, "dd_bu24_neg1_bot", GetPixel(dc, 4, 12));

    /* DDF_SAME_HDC with a shorter 16x8 DIB uses the new DIB's height (8);
       DDF_SAME_DRAW keeps the cached 16x16 height (16). */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 4, &bih_short, bits_short, 0, 0, 16, 4, DDF_SAME_HDC_VAL);
    fprintf(f, "same_hdc_short_ys0_ok=%d\n", (int)ok);
    log_px(f, "same_hdc_short_ys0", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 4, &bih_short, bits_short, 0, 4, 16, 4, DDF_SAME_HDC_VAL);
    fprintf(f, "same_hdc_short_ys4_ok=%d\n", (int)ok);
    log_px(f, "same_hdc_short_ys4", GetPixel(dc, 4, 2));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 4, &bih_short, bits_short, 0, 8, 16, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_short_ys8_ok=%d\n", (int)ok);
    log_px(f, "same_draw_short_ys8", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 4, &bih_short, bits_short, 0, 0, 16, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_short_ys0_ok=%d\n", (int)ok);
    log_px(f, "same_draw_short_ys0", GetPixel(dc, 4, 2));

    /* DDF_UPDATE after ySrc=8, dySrc=8 with explicit ySrc=8 vs ySrc=0 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, 0);
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, NULL, NULL, 0, 0, 16, 8, DDF_UPDATE_VAL);
    fprintf(f, "update_ys0_ok=%d\n", (int)ok);
    log_px(f, "update_ys0", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, NULL, NULL, 0, 8, 16, 8, DDF_UPDATE_VAL);
    fprintf(f, "update_ys8_ok=%d\n", (int)ok);
    log_px(f, "update_ys8", GetPixel(dc, 4, 4));

    /* Compressed 16-bit Microsoft Video 1 (CRAM) 16x16 keyframe:
       bottom 8 blocks = BLUE, top 8 blocks = RED. */
    bi_cram = bi8;
    bi_cram.h.biBitCount = 16;
    bi_cram.h.biClrUsed = 0;
    bi_cram.h.biCompression = 0x4D415243; /* 'CRAM' */
    bi_cram.h.biSizeImage = 34;
    for (i = 0; i < 8; i++) {
        cram_frame[2 * i] = 0x1F;
        cram_frame[2 * i + 1] = 0x80;
    }
    for (i = 8; i < 16; i++) {
        cram_frame[2 * i] = 0x00;
        cram_frame[2 * i + 1] = 0xFC;
    }
    cram_frame[32] = 0;
    cram_frame[33] = 0;
    hdd_cram = pOpen();
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_cram, dc, 0, 0, 16, 16, &bi_cram.h, cram_frame, 0, 0, 16, 16, 0);
    fprintf(f, "cram16_full_ok=%d\n", (int)ok);
    log_px(f, "cram16_full_top", GetPixel(dc, 4, 2));
    log_px(f, "cram16_full_bot", GetPixel(dc, 4, 12));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_cram, dc, 0, 0, 16, 8, &bi_cram.h, cram_frame, 0, 0, 16, 8, 0);
    fprintf(f, "cram16_ys0_ok=%d\n", (int)ok);
    log_px(f, "cram16_ys0", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_cram, dc, 0, 0, 16, 8, &bi_cram.h, cram_frame, 0, 8, 16, 8, 0);
    fprintf(f, "cram16_ys8_ok=%d\n", (int)ok);
    log_px(f, "cram16_ys8", GetPixel(dc, 4, 4));
    pClose(hdd_cram);

    pClose(hdd);
    SelectObject(dc, oldbmp);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(NULL, scr);
    FreeLibrary(mod);
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}

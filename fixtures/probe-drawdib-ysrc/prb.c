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
#define DDF_DONTDRAW_VAL  0x0010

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
    HDRAWDIB hdd, hdd_cram, hdd_td;
    BITMAPINFOHEADER bih, bih_12x8, bih_td;
    unsigned char bits24[16 * 16 * 3];
    unsigned char bits4q[16 * 16 * 3];
    struct {
        unsigned char bits[12 * 8 * 3];
        unsigned char guard[12 * 16 * 3];
    } short_buf;
    struct {
        unsigned char pre[16 * 16 * 3];
        unsigned char bits[16 * 16 * 3];
        unsigned char post[16 * 16 * 3];
    } td_buf;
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

    /* 16x16 bottom-up 24-bit DIB:
       bottom 8 rows (y=0..7 in memory) = BLUE (B=255),
       top 8 rows (y=8..15 in memory) = RED (R=255). */
    memset(&bih, 0, sizeof(bih));
    bih.biSize = sizeof(BITMAPINFOHEADER);
    bih.biWidth = 16;
    bih.biHeight = 16;
    bih.biPlanes = 1;
    bih.biBitCount = 24;
    bih.biCompression = BI_RGB;
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            unsigned char *p = &bits24[(y * 16 + x) * 3];
            p[0] = (y < 8) ? 255 : 0;
            p[1] = 0;
            p[2] = (y >= 8) ? 255 : 0;
        }
    }

    /* 16x16 4-quadrant bottom-up 24-bit DIB:
       TL = RED, TR = GREEN, BL = BLUE, BR = YELLOW (R=255, G=255). */
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            unsigned char *p = &bits4q[(y * 16 + x) * 3];
            if (y >= 8 && x < 8)      { p[0] = 0;   p[1] = 0;   p[2] = 255; } /* TL RED */
            else if (y >= 8)          { p[0] = 0;   p[1] = 255; p[2] = 0;   } /* TR GREEN */
            else if (x < 8)           { p[0] = 255; p[1] = 0;   p[2] = 0;   } /* BL BLUE */
            else                      { p[0] = 0;   p[1] = 255; p[2] = 255; } /* BR YELLOW */
        }
    }

    /* 12x8 bottom-up 24-bit DIB (stride 36, 4-byte aligned):
       bottom 4 rows = RED, top 4 rows = GREEN; guard after = CYAN (B=255,G=255). */
    memset(&bih_12x8, 0, sizeof(bih_12x8));
    bih_12x8.biSize = sizeof(BITMAPINFOHEADER);
    bih_12x8.biWidth = 12;
    bih_12x8.biHeight = 8;
    bih_12x8.biPlanes = 1;
    bih_12x8.biBitCount = 24;
    bih_12x8.biCompression = BI_RGB;
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 12; x++) {
            unsigned char *p = &short_buf.bits[(y * 12 + x) * 3];
            p[0] = 0;
            p[1] = (y >= 4) ? 255 : 0;
            p[2] = (y < 4) ? 255 : 0;
        }
    }
    for (i = 0; i < 12 * 16; i++) {
        short_buf.guard[i * 3 + 0] = 255;
        short_buf.guard[i * 3 + 1] = 255;
        short_buf.guard[i * 3 + 2] = 0;
    }

    /* StretchDIBits reference: ySrc=0, dySrc=8 -> bottom half (BLUE) */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    StretchDIBits(dc, 0, 0, 16, 8, 0, 0, 16, 8,
                  bits24, (BITMAPINFO *)&bih, DIB_RGB_COLORS, SRCCOPY);
    log_px(f, "stretchdib_bu24_ysrc0", GetPixel(dc, 4, 4));

    hdd = pOpen();

    /* 24-bit bottom-up: full, ySrc=0, ySrc=8, ySrc=4 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    fprintf(f, "dd_bu24_full_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_full_top", GetPixel(dc, 4, 2));
    log_px(f, "dd_bu24_full_bot", GetPixel(dc, 4, 12));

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

    /* 8-bit palettized bottom-up: palette 1=RED, 2=BLUE */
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

    /* DDF_SAME_HDC with a 12x8 DIB after 16x16 setup (on WHITE dc),
       then -1 sizes, then immediately DDF_SAME_DRAW (no intervening flags=0). */
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 12, 4, &bih_12x8, short_buf.bits, 0, 0, 12, 4, DDF_SAME_HDC_VAL);
    fprintf(f, "same_hdc_12x8_ys0_ok=%d\n", (int)ok);
    log_px(f, "same_hdc_12x8_ys0", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 12, 4, &bih_12x8, short_buf.bits, 0, 4, 12, 4, DDF_SAME_HDC_VAL);
    fprintf(f, "same_hdc_12x8_ys4_ok=%d\n", (int)ok);
    log_px(f, "same_hdc_12x8_ys4", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, -1, -1, &bih_12x8, short_buf.bits, 0, 0, -1, -1, DDF_SAME_HDC_VAL);
    fprintf(f, "same_hdc_12x8_neg1_ok=%d\n", (int)ok);
    log_px(f, "same_hdc_12x8_neg1_10_2", GetPixel(dc, 10, 2));
    log_px(f, "same_hdc_12x8_neg1_14_2", GetPixel(dc, 14, 2));
    log_px(f, "same_hdc_12x8_neg1_4_6", GetPixel(dc, 4, 6));
    log_px(f, "same_hdc_12x8_neg1_4_10", GetPixel(dc, 4, 10));
    /* Immediately DDF_SAME_DRAW after DDF_SAME_HDC (12x8): cached size 12x8 or 16x16? */
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 12, 4, &bih_12x8, short_buf.bits, 0, 0, 12, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_after_hdc_ys0_ok=%d\n", (int)ok);
    log_px(f, "same_draw_after_hdc_ys0", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 12, 4, &bih_12x8, short_buf.bits, 0, 4, 12, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_after_hdc_ys4_ok=%d\n", (int)ok);
    log_px(f, "same_draw_after_hdc_ys4", GetPixel(dc, 4, 2));

    /* DDF_SAME_DRAW right after 16x16 setup: test -1 first (before any 12x4 call) */
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, -1, -1, &bih_12x8, short_buf.bits, 0, 0, -1, -1, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_12x8_neg1_first_ok=%d\n", (int)ok);
    log_px(f, "same_draw_12x8_neg1_first_4_2", GetPixel(dc, 4, 2));
    log_px(f, "same_draw_12x8_neg1_first_4_6", GetPixel(dc, 4, 6));
    log_px(f, "same_draw_12x8_neg1_first_14_2", GetPixel(dc, 14, 2));
    log_px(f, "same_draw_12x8_neg1_first_4_10", GetPixel(dc, 4, 10));
    log_px(f, "same_draw_12x8_neg1_first_4_14", GetPixel(dc, 4, 14));

    /* DDF_SAME_DRAW right after 16x16 setup with 12x8 DIB on WHITE dc + CYAN guard */
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 12, 4, &bih_12x8, short_buf.bits, 0, 8, 12, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_12x8_ys8_ok=%d\n", (int)ok);
    log_px(f, "same_draw_12x8_ys8", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 12, 4, &bih_12x8, short_buf.bits, 0, 12, 12, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_12x8_ys12_ok=%d\n", (int)ok);
    log_px(f, "same_draw_12x8_ys12", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 12, 4, &bih_12x8, short_buf.bits, 0, 0, 12, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_12x8_ys0_ok=%d\n", (int)ok);
    log_px(f, "same_draw_12x8_ys0", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, -1, -1, &bih_12x8, short_buf.bits, 0, 0, -1, -1, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_12x8_neg1_ok=%d\n", (int)ok);
    log_px(f, "same_draw_12x8_neg1_4_2", GetPixel(dc, 4, 2));
    log_px(f, "same_draw_12x8_neg1_4_6", GetPixel(dc, 4, 6));
    log_px(f, "same_draw_12x8_neg1_14_2", GetPixel(dc, 14, 2));
    log_px(f, "same_draw_12x8_neg1_4_10", GetPixel(dc, 4, 10));
    log_px(f, "same_draw_12x8_neg1_4_14", GetPixel(dc, 4, 14));

    /* DDF_UPDATE tests on 4-quadrant DIB: draw BR (8,8,8,8 = YELLOW), then DDF_UPDATE */
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    pDraw(hdd, dc, 0, 0, 8, 8, &bih, bits4q, 8, 8, 8, 8, 0);
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 8, 8, NULL, NULL, 0, 0, 8, 8, DDF_UPDATE_VAL);
    fprintf(f, "upd_4q_diffsrc_ok=%d\n", (int)ok);
    log_px(f, "upd_4q_diffsrc", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "upd_4q_zeros_ok=%d\n", (int)ok);
    log_px(f, "upd_4q_zeros_4_4", GetPixel(dc, 4, 4));
    log_px(f, "upd_4q_zeros_12_12", GetPixel(dc, 12, 12));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 16, NULL, NULL, 0, 0, 16, 16, DDF_UPDATE_VAL);
    fprintf(f, "upd_4q_bigdst_ok=%d\n", (int)ok);
    log_px(f, "upd_4q_bigdst_4_4", GetPixel(dc, 4, 4));
    log_px(f, "upd_4q_bigdst_12_12", GetPixel(dc, 12, 12));
    /* DDF_DONTDRAW (TL = RED) followed by DDF_UPDATE */
    pDraw(hdd, dc, 0, 0, 8, 8, &bih, bits4q, 0, 0, 8, 8, DDF_DONTDRAW_VAL);
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "upd_after_dontdraw_ok=%d\n", (int)ok);
    log_px(f, "upd_after_dontdraw", GetPixel(dc, 4, 4));
    /* DDF_UPDATE destination origin (xDst, yDst): draw BR at (8,8,8,8), then update at (0,0) and (16,0) */
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    pDraw(hdd, dc, 8, 8, 8, 8, &bih, bits4q, 8, 8, 8, 8, 0);
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 0, 0, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "upd_org_0_0_ok=%d\n", (int)ok);
    log_px(f, "upd_org_0_0_4_4", GetPixel(dc, 4, 4));
    log_px(f, "upd_org_0_0_12_12", GetPixel(dc, 12, 12));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd, dc, 16, 0, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "upd_org_16_0_ok=%d\n", (int)ok);
    log_px(f, "upd_org_16_0_4_4", GetPixel(dc, 4, 4));
    log_px(f, "upd_org_16_0_12_12", GetPixel(dc, 12, 12));
    log_px(f, "upd_org_16_0_20_4", GetPixel(dc, 20, 4));

    /* Top-down DIB (biHeight = -16): pre=YELLOW, bits top 8=GREEN, bot 8=MAGENTA, post=CYAN */
    memset(&bih_td, 0, sizeof(bih_td));
    bih_td.biSize = sizeof(BITMAPINFOHEADER);
    bih_td.biWidth = 16;
    bih_td.biHeight = -16;
    bih_td.biPlanes = 1;
    bih_td.biBitCount = 24;
    bih_td.biCompression = BI_RGB;
    for (i = 0; i < 16 * 16; i++) {
        td_buf.pre[i * 3 + 0] = 0; td_buf.pre[i * 3 + 1] = 255; td_buf.pre[i * 3 + 2] = 255;
        td_buf.post[i * 3 + 0] = 255; td_buf.post[i * 3 + 1] = 255; td_buf.post[i * 3 + 2] = 0;
    }
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            unsigned char *p = &td_buf.bits[(y * 16 + x) * 3];
            if (y < 8) { p[0] = 0; p[1] = 255; p[2] = 0; }       /* top 8 = GREEN */
            else       { p[0] = 255; p[1] = 0; p[2] = 255; }     /* bot 8 = MAGENTA */
        }
    }
    hdd_td = pOpen();
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd_td, dc, 0, 0, 16, 16, &bih_td, td_buf.bits, 0, 0, 16, 16, 0);
    fprintf(f, "td24_full_ok=%d\n", (int)ok);
    log_px(f, "td24_full_top", GetPixel(dc, 4, 2));
    log_px(f, "td24_full_bot", GetPixel(dc, 4, 12));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd_td, dc, 0, 0, 16, 8, &bih_td, td_buf.bits, 0, 0, 16, 8, 0);
    fprintf(f, "td24_ys0_ok=%d\n", (int)ok);
    log_px(f, "td24_ys0", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd_td, dc, 0, 0, 16, 8, &bih_td, td_buf.bits, 0, 8, 16, 8, 0);
    fprintf(f, "td24_ys8_ok=%d\n", (int)ok);
    log_px(f, "td24_ys8", GetPixel(dc, 4, 4));
    pClose(hdd_td);

    /* Compressed 16-bit Microsoft Video 1 (CRAM) 16x16 keyframe + 4-quadrant DDF_UPDATE */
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
    /* 4-quadrant 16x16 CRAM frame (4x4 blocks, bottom-up):
       rows 0..1 cols 0..1 = BL BLUE (0x801F), cols 2..3 = BR YELLOW (0xFFE0),
       rows 2..3 cols 0..1 = TL RED  (0xFC00), cols 2..3 = TR GREEN  (0x83E0). */
    for (y = 0; y < 4; y++) {
        for (x = 0; x < 4; x++) {
            unsigned short c;
            int bi_idx = y * 4 + x;
            if (y < 2 && x < 2)      c = 0x801F; /* BL BLUE */
            else if (y < 2)          c = 0xFFE0; /* BR YELLOW */
            else if (x < 2)          c = 0xFC00; /* TL RED */
            else                     c = 0x83E0; /* TR GREEN */
            cram_frame[2 * bi_idx]     = (unsigned char)(c & 0xFF);
            cram_frame[2 * bi_idx + 1] = (unsigned char)(c >> 8);
        }
    }
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    pDraw(hdd_cram, dc, 0, 0, 8, 8, &bi_cram.h, cram_frame, 8, 8, 8, 8, 0);
    log_px(f, "cram4q_br_draw", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd_cram, dc, 0, 0, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "cram4q_upd_zeros_ok=%d\n", (int)ok);
    log_px(f, "cram4q_upd_zeros_4_4", GetPixel(dc, 4, 4));
    log_px(f, "cram4q_upd_zeros_12_4", GetPixel(dc, 12, 4));
    log_px(f, "cram4q_upd_zeros_4_12", GetPixel(dc, 4, 12));
    log_px(f, "cram4q_upd_zeros_12_12", GetPixel(dc, 12, 12));
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd_cram, dc, 0, 0, 16, 16, NULL, NULL, 8, 8, 8, 8, DDF_UPDATE_VAL);
    fprintf(f, "cram4q_upd_args_ok=%d\n", (int)ok);
    log_px(f, "cram4q_upd_args_4_4", GetPixel(dc, 4, 4));
    log_px(f, "cram4q_upd_args_12_12", GetPixel(dc, 12, 12));
    /* DDF_DONTDRAW on CRAM (TR = GREEN at (8,0,8,8)) -> DDF_UPDATE */
    pDraw(hdd_cram, dc, 0, 0, 8, 8, &bi_cram.h, cram_frame, 8, 0, 8, 8, DDF_DONTDRAW_VAL);
    PatBlt(dc, 0, 0, 32, 32, WHITENESS);
    ok = pDraw(hdd_cram, dc, 0, 0, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "cram4q_upd_dontdraw_ok=%d\n", (int)ok);
    log_px(f, "cram4q_upd_dontdraw_4_4", GetPixel(dc, 4, 4));
    log_px(f, "cram4q_upd_dontdraw_12_4", GetPixel(dc, 12, 4));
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

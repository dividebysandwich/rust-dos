#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef HANDLE HDRAWDIB;
typedef HDRAWDIB (WINAPI *PFN_DrawDibOpen)(void);
typedef BOOL (WINAPI *PFN_DrawDibClose)(HDRAWDIB);
typedef BOOL (WINAPI *PFN_DrawDibBegin)(
    HDRAWDIB, HDC, int, int, LPBITMAPINFOHEADER, int, int, UINT);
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
    PFN_DrawDibBegin pBegin;
    PFN_DrawDibDraw pDraw;
    FILE *f;
    HDC scr, dc;
    HBITMAP bmp, oldbmp;
    HDRAWDIB hdd, hdd_td, hdd_msvc;
    BITMAPINFOHEADER bih, bih_short, bih_td;
    unsigned char bits24[16 * 16 * 3];
    unsigned char bits_q[16 * 16 * 3];
    unsigned char bits_short[16 * 8 * 3];
    unsigned char bits_td[16 * 16 * 3];
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD pal[256];
    } bi8, bi_msvc;
    unsigned char bits8[16 * 16];
    unsigned char msvc_frame[34];
    int x, y, i;
    BOOL ok;
    (void)hInst; (void)hPrev; (void)lpCmd; (void)nShow;

    f = fopen("C:\\PRB\\PRBDD.TXT", "w");
    if (!f) return 1;

    mod = LoadLibraryA("MSVFW32.DLL");
    pOpen = (PFN_DrawDibOpen)GetProcAddress(mod, "DrawDibOpen");
    pClose = (PFN_DrawDibClose)GetProcAddress(mod, "DrawDibClose");
    pBegin = (PFN_DrawDibBegin)GetProcAddress(mod, "DrawDibBegin");
    pDraw = (PFN_DrawDibDraw)GetProcAddress(mod, "DrawDibDraw");

    scr = GetDC(NULL);
    dc = CreateCompatibleDC(scr);
    bmp = CreateCompatibleBitmap(scr, 32, 32);
    oldbmp = (HBITMAP)SelectObject(dc, bmp);

    /* Bottom-up 24-bit 16x16: rows 0..7 in memory (bottom visually) = BLUE (0,0,255),
       rows 8..15 in memory (top visually) = RED (255,0,0). */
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

    /* 4-quadrant bottom-up 24-bit 16x16:
       top-left=RED, top-right=GREEN, bot-left=BLUE, bot-right=YELLOW. */
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            int off = (y * 16 + x) * 3;
            if (y >= 8 && x < 8) {
                bits_q[off + 0] = 0; bits_q[off + 1] = 0; bits_q[off + 2] = 255; /* RED */
            } else if (y >= 8 && x >= 8) {
                bits_q[off + 0] = 0; bits_q[off + 1] = 255; bits_q[off + 2] = 0; /* GREEN */
            } else if (y < 8 && x < 8) {
                bits_q[off + 0] = 255; bits_q[off + 1] = 0; bits_q[off + 2] = 0; /* BLUE */
            } else {
                bits_q[off + 0] = 0; bits_q[off + 1] = 255; bits_q[off + 2] = 255; /* YELLOW */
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
                bits_short[off + 0] = 0; bits_short[off + 1] = 0; bits_short[off + 2] = 255; /* RED */
            } else {
                bits_short[off + 0] = 0; bits_short[off + 1] = 255; bits_short[off + 2] = 0; /* GREEN */
            }
        }
    }

    /* Reference: StretchDIBits with ySrc=0, dySrc=8 */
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

    /* DrawDibDraw bottom-up 24-bit sub-rect ySrc=0, dySrc=8 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 0, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc0_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc0", GetPixel(dc, 4, 4));

    /* DrawDibDraw bottom-up 24-bit sub-rect ySrc=8, dySrc=8 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc8_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc8", GetPixel(dc, 4, 4));

    /* DrawDibDraw bottom-up 24-bit sub-rect ySrc=4, dySrc=8 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 4, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc4_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc4_r1", GetPixel(dc, 4, 1));
    log_px(f, "dd_bu24_ysrc4_r6", GetPixel(dc, 4, 6));

    /* DrawDibDraw bottom-up 8-bit palettized: index 1 = RED, index 2 = BLUE */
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

    /* All -1 sizes */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, -1, -1, &bih, bits24, 0, 0, -1, -1, 0);
    fprintf(f, "dd_bu24_neg1_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_neg1_top", GetPixel(dc, 4, 2));
    log_px(f, "dd_bu24_neg1_bot", GetPixel(dc, 4, 12));

    /* Independent per-axis -1 tests on 4-quadrant DIB */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 8, 16, &bih, bits_q, 0, 0, 8, -1, 0);
    fprintf(f, "neg1_dys_only_ok=%d\n", (int)ok);
    log_px(f, "neg1_dys_only_tl", GetPixel(dc, 4, 2));
    log_px(f, "neg1_dys_only_bl", GetPixel(dc, 4, 12));
    log_px(f, "neg1_dys_only_tr", GetPixel(dc, 12, 2));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits_q, 0, 0, -1, 8, 0);
    fprintf(f, "neg1_dxs_only_ok=%d\n", (int)ok);
    log_px(f, "neg1_dxs_only_tl", GetPixel(dc, 4, 4));
    log_px(f, "neg1_dxs_only_tr", GetPixel(dc, 12, 4));
    log_px(f, "neg1_dxs_only_bl", GetPixel(dc, 4, 12));

    /* Partial src (8x8) with dxDst=-1, dyDst=-1: does dst become 8x8 or 16x16? */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, -1, -1, &bih, bits_q, 0, 0, 8, 8, 0);
    fprintf(f, "neg1_dst_both_partial_ok=%d\n", (int)ok);
    log_px(f, "neg1_dst_both_4_4", GetPixel(dc, 4, 4));
    log_px(f, "neg1_dst_both_12_4", GetPixel(dc, 12, 4));
    log_px(f, "neg1_dst_both_4_12", GetPixel(dc, 4, 12));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, -1, &bih, bits_q, 0, 0, 8, 8, 0);
    fprintf(f, "neg1_dyd_only_partial_ok=%d\n", (int)ok);
    log_px(f, "neg1_dyd_only_4_4", GetPixel(dc, 4, 4));
    log_px(f, "neg1_dyd_only_12_4", GetPixel(dc, 12, 4));
    log_px(f, "neg1_dyd_only_4_12", GetPixel(dc, 4, 12));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, -1, 16, &bih, bits_q, 0, 0, 8, 8, 0);
    fprintf(f, "neg1_dxd_only_partial_ok=%d\n", (int)ok);
    log_px(f, "neg1_dxd_only_4_4", GetPixel(dc, 4, 4));
    log_px(f, "neg1_dxd_only_12_4", GetPixel(dc, 12, 4));
    log_px(f, "neg1_dxd_only_4_12", GetPixel(dc, 4, 12));

    /* Distinguish dxDst=-1 setting dyDst vs 1:1 clip on a 2-band 8x8 source (ySrc=4..11 of bits24: top 4 RED, bot 4 BLUE) */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, -1, 4, &bih, bits24, 0, 4, 8, 8, 0);
    fprintf(f, "neg1_dxd_dyd4_ok=%d\n", (int)ok);
    log_px(f, "neg1_dxd_dyd4_4_1", GetPixel(dc, 4, 1));
    log_px(f, "neg1_dxd_dyd4_4_3", GetPixel(dc, 4, 3));
    log_px(f, "neg1_dxd_dyd4_7_1", GetPixel(dc, 7, 1));
    log_px(f, "neg1_dxd_dyd4_8_1", GetPixel(dc, 8, 1));
    log_px(f, "neg1_dxd_dyd4_4_5", GetPixel(dc, 4, 5));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, -1, 12, &bih, bits24, 0, 4, 8, 8, 0);
    fprintf(f, "neg1_dxd_dyd12_ok=%d\n", (int)ok);
    log_px(f, "neg1_dxd_dyd12_4_1", GetPixel(dc, 4, 1));
    log_px(f, "neg1_dxd_dyd12_4_7", GetPixel(dc, 4, 7));
    log_px(f, "neg1_dxd_dyd12_4_8", GetPixel(dc, 4, 8));
    log_px(f, "neg1_dxd_dyd12_4_10", GetPixel(dc, 4, 10));

    /* Non-zero xSrc / ySrc with dxSrc=-1 / dySrc=-1 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 8, 8, &bih, bits_q, 8, 0, -1, 8, 0);
    fprintf(f, "neg1_dxs_xs8_ok=%d\n", (int)ok);
    log_px(f, "neg1_dxs_xs8_4_4", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 8, 8, &bih, bits_q, 0, 8, 8, -1, 0);
    fprintf(f, "neg1_dys_ys8_ok=%d\n", (int)ok);
    log_px(f, "neg1_dys_ys8_4_4", GetPixel(dc, 4, 4));

    /* DDF_SAME_HDC (0x0004), DDF_SAME_DRAW (0x0008), DDF_UPDATE (0x0002) with shorter 16x8 DIB */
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

    /* DDF_SAME_DRAW with same 16x16 DIB, shorter 16x8 DIB, combined with DDF_SAME_HDC, and on a second DC */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_16_ys8_ok=%d\n", (int)ok);
    log_px(f, "same_draw_16_ys8", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 4, &bih_short, bits_short, 0, 8, 16, 4, DDF_SAME_DRAW_VAL);
    fprintf(f, "same_draw_short_ys8_ok=%d\n", (int)ok);
    log_px(f, "same_draw_short_ys8", GetPixel(dc, 4, 2));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 4, &bih_short, bits_short, 0, 0, 16, 4, DDF_SAME_DRAW_VAL | DDF_SAME_HDC_VAL);
    fprintf(f, "same_draw_hdc_short_ys0_ok=%d\n", (int)ok);
    log_px(f, "same_draw_hdc_short_ys0", GetPixel(dc, 4, 2));
    {
        HDC dc2 = CreateCompatibleDC(scr);
        HBITMAP b2 = CreateCompatibleBitmap(scr, 32, 32);
        HBITMAP o2 = (HBITMAP)SelectObject(dc2, b2);
        PatBlt(dc2, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd, dc2, 0, 0, 16, 4, &bih_short, bits_short, 0, 0, 16, 4, DDF_SAME_DRAW_VAL);
        fprintf(f, "same_draw_dc2_ys0_ok=%d\n", (int)ok);
        log_px(f, "same_draw_dc2_ys0", GetPixel(dc2, 4, 2));
        SelectObject(dc2, o2);
        DeleteObject(b2);
        DeleteDC(dc2);
    }

    /* DDF_UPDATE: after full 16x16, after ys=8, with moved (8,8) + 0 sizes (DrawDibUpdate), and after DDF_DONTDRAW */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, NULL, NULL, 0, 8, 16, 8, DDF_UPDATE_VAL);
    fprintf(f, "update_after_full_ok=%d\n", (int)ok);
    log_px(f, "update_after_full_4_4", GetPixel(dc, 4, 4));
    log_px(f, "update_after_full_4_12", GetPixel(dc, 4, 12));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, 0);
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 8, 8, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "update_moved_ok=%d\n", (int)ok);
    log_px(f, "update_moved_4_4", GetPixel(dc, 4, 4));
    log_px(f, "update_moved_12_12", GetPixel(dc, 12, 12));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 0, 16, 8, DDF_DONTDRAW_VAL);
    ok = pDraw(hdd, dc, 8, 8, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "update_after_dontdraw_ok=%d\n", (int)ok);
    log_px(f, "update_after_dontdraw_12_12", GetPixel(dc, 12, 12));

    /* Fresh HDRAWDIB for top-down 24-bit DIB (biHeight = -16):
       rows 0..7 in memory (top visually) = GREEN, rows 8..15 (bottom) = YELLOW. */
    bih_td = bih;
    bih_td.biHeight = -16;
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            int off = (y * 16 + x) * 3;
            if (y < 8) {
                bits_td[off + 0] = 0; bits_td[off + 1] = 255; bits_td[off + 2] = 0; /* GREEN */
            } else {
                bits_td[off + 0] = 0; bits_td[off + 1] = 255; bits_td[off + 2] = 255; /* YELLOW */
            }
        }
    }
    hdd_td = pOpen();
    ok = pBegin(hdd_td, dc, 16, 16, &bih_td, 16, 16, 0);
    fprintf(f, "td_fresh_begin_ok=%d\n", (int)ok);
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_td, dc, 0, 0, 16, 16, &bih_td, bits_td, 0, 0, 16, 16, 0);
    fprintf(f, "td_fresh_full_ok=%d\n", (int)ok);
    log_px(f, "td_fresh_full_top", GetPixel(dc, 4, 2));
    log_px(f, "td_fresh_full_bot", GetPixel(dc, 4, 12));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_td, dc, 0, 0, 16, 8, &bih_td, bits_td, 0, 0, 16, 8, 0);
    fprintf(f, "td_fresh_ys0_ok=%d\n", (int)ok);
    log_px(f, "td_fresh_ys0", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_td, dc, 0, 0, 16, 8, &bih_td, bits_td, 0, 8, 16, 8, 0);
    fprintf(f, "td_fresh_ys8_ok=%d\n", (int)ok);
    log_px(f, "td_fresh_ys8", GetPixel(dc, 4, 4));
    pClose(hdd_td);

    /* Compressed 16-bit Microsoft Video 1 (CRAM) 16x16 keyframe:
       bottom 8 blocks = RGB555 BLUE (0x801F -> 1F 80), top 8 blocks = RGB555 RED (0xFC00 -> 00 FC). */
    bi_msvc = bi8;
    bi_msvc.h.biBitCount = 16;
    bi_msvc.h.biClrUsed = 0;
    bi_msvc.h.biCompression = 0x4D415243; /* 'CRAM' */
    bi_msvc.h.biSizeImage = 34;
    for (i = 0; i < 8; i++) {
        msvc_frame[2 * i] = 0x1F;
        msvc_frame[2 * i + 1] = 0x80;
    }
    for (i = 8; i < 16; i++) {
        msvc_frame[2 * i] = 0x00;
        msvc_frame[2 * i + 1] = 0xFC;
    }
    msvc_frame[32] = 0;
    msvc_frame[33] = 0;
    hdd_msvc = pOpen();
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_msvc, dc, 0, 0, 16, 16, &bi_msvc.h, msvc_frame, 0, 0, 16, 16, 0);
    fprintf(f, "cram16_full_ok=%d\n", (int)ok);
    log_px(f, "cram16_full_top", GetPixel(dc, 4, 2));
    log_px(f, "cram16_full_bot", GetPixel(dc, 4, 12));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi_msvc.h, msvc_frame, 0, 0, 16, 8, 0);
    fprintf(f, "cram16_ys0_ok=%d\n", (int)ok);
    log_px(f, "cram16_ys0", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi_msvc.h, msvc_frame, 0, 8, 16, 8, 0);
    fprintf(f, "cram16_ys8_ok=%d\n", (int)ok);
    log_px(f, "cram16_ys8", GetPixel(dc, 4, 4));
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd_msvc, dc, 8, 8, 0, 0, NULL, NULL, 0, 0, 0, 0, DDF_UPDATE_VAL);
    fprintf(f, "cram16_update_ok=%d\n", (int)ok);
    log_px(f, "cram16_update_12_12", GetPixel(dc, 12, 12));
    pClose(hdd_msvc);

    /* Compressed BI_RLE8 16x16: bottom 8 rows = index 2 (BLUE), top 8 rows = index 1 (RED). */
    {
        unsigned char rle[66];
        int p = 0;
        bi_msvc = bi8;
        bi_msvc.h.biCompression = BI_RLE8;
        bi_msvc.h.biSizeImage = 66;
        for (y = 0; y < 16; y++) {
            rle[p++] = 16;
            rle[p++] = (y < 8) ? 2 : 1;
            rle[p++] = 0;
            rle[p++] = 0;
        }
        rle[p++] = 0;
        rle[p++] = 1;
        hdd_msvc = pOpen();
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 16, &bi_msvc.h, rle, 0, 0, 16, 16, 0);
        fprintf(f, "rle8_full_ok=%d\n", (int)ok);
        log_px(f, "rle8_full_top", GetPixel(dc, 4, 2));
        log_px(f, "rle8_full_bot", GetPixel(dc, 4, 12));
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi_msvc.h, rle, 0, 0, 16, 8, 0);
        fprintf(f, "rle8_ys0_ok=%d\n", (int)ok);
        log_px(f, "rle8_ys0", GetPixel(dc, 4, 4));
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi_msvc.h, rle, 0, 8, 16, 8, 0);
        fprintf(f, "rle8_ys8_ok=%d\n", (int)ok);
        log_px(f, "rle8_ys8", GetPixel(dc, 4, 4));
        /* BI_RLE8 with biSizeImage = 0 */
        bi_msvc.h.biSizeImage = 0;
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi_msvc.h, rle, 0, 0, 16, 8, 0);
        fprintf(f, "rle8_sz0_ok=%d\n", (int)ok);
        log_px(f, "rle8_sz0", GetPixel(dc, 4, 4));
        pClose(hdd_msvc);
    }

    /* BI_RLE4 16x16: bottom 8 rows = index 2 (BLUE), top 8 rows = index 1 (RED) */
    {
        unsigned char rle4[66];
        int p = 0;
        bi_msvc = bi8;
        bi_msvc.h.biBitCount = 4;
        bi_msvc.h.biClrUsed = 16;
        bi_msvc.h.biCompression = BI_RLE4;
        bi_msvc.h.biSizeImage = 66;
        for (y = 0; y < 16; y++) {
            rle4[p++] = 16;
            rle4[p++] = (y < 8) ? 0x22 : 0x11;
            rle4[p++] = 0;
            rle4[p++] = 0;
        }
        rle4[p++] = 0;
        rle4[p++] = 1;
        hdd_msvc = pOpen();
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi_msvc.h, rle4, 0, 0, 16, 8, 0);
        fprintf(f, "rle4_ys0_ok=%d\n", (int)ok);
        log_px(f, "rle4_ys0", GetPixel(dc, 4, 4));
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi_msvc.h, rle4, 0, 8, 16, 8, 0);
        fprintf(f, "rle4_ys8_ok=%d\n", (int)ok);
        log_px(f, "rle4_ys8", GetPixel(dc, 4, 4));
        pClose(hdd_msvc);
    }

    /* BI_BITFIELDS 16-bit RGB565 16x16: bottom 8 rows = BLUE (0x001F), top 8 rows = RED (0xF800) */
    {
        struct { BITMAPINFOHEADER h; DWORD masks[3]; } bi565;
        unsigned short bits565[16 * 16];
        memset(&bi565, 0, sizeof(bi565));
        bi565.h.biSize = sizeof(BITMAPINFOHEADER);
        bi565.h.biWidth = 16;
        bi565.h.biHeight = 16;
        bi565.h.biPlanes = 1;
        bi565.h.biBitCount = 16;
        bi565.h.biCompression = BI_BITFIELDS;
        bi565.masks[0] = 0xF800;
        bi565.masks[1] = 0x07E0;
        bi565.masks[2] = 0x001F;
        for (y = 0; y < 16; y++) {
            for (x = 0; x < 16; x++) {
                bits565[y * 16 + x] = (y < 8) ? 0x001F : 0xF800;
            }
        }
        hdd_msvc = pOpen();
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi565.h, bits565, 0, 0, 16, 8, 0);
        fprintf(f, "bf565_ys0_ok=%d\n", (int)ok);
        log_px(f, "bf565_ys0", GetPixel(dc, 4, 4));
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        ok = pDraw(hdd_msvc, dc, 0, 0, 16, 8, &bi565.h, bits565, 0, 8, 16, 8, 0);
        fprintf(f, "bf565_ys8_ok=%d\n", (int)ok);
        log_px(f, "bf565_ys8", GetPixel(dc, 4, 4));
        pClose(hdd_msvc);
    }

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

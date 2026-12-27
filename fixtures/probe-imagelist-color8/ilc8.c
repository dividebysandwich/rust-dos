/*
 * Windows 98 SE probe for COMCTL32 ImageList_Create(ILC_COLOR*) color tables,
 * custom DIB color-table adoption/re-adoption/survival across rebuilds,
 * ImageList_BeginDrag, ImageList_Draw palette handling, and
 * ImageList_Copy(ILCF_SWAP).
 *
 * Built with MSVC x86 without the C runtime (/O1 /GS- /Oi- /SUBSYSTEM:WINDOWS,4.0;
 * PE OS/subsystem version patched to 4.0 for Windows 98 SE).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>

#ifndef ILC_PALETTE
#define ILC_PALETTE 0x0800
#endif

static HANDLE g_file = INVALID_HANDLE_VALUE;
static char g_buf[4096];
static DWORD g_len = 0;

static void flush_out(void) {
    if (g_len > 0 && g_file != INVALID_HANDLE_VALUE) {
        DWORD wrote = 0;
        WriteFile(g_file, g_buf, g_len, &wrote, NULL);
        g_len = 0;
    }
}

static void put_ch(char c) {
    if (g_len >= sizeof(g_buf)) flush_out();
    g_buf[g_len++] = c;
}

static void put_str(const char *s) {
    while (*s) put_ch(*s++);
}

static void put_hex(DWORD v, int digits) {
    static const char H[] = "0123456789ABCDEF";
    int i;
    for (i = (digits - 1) * 4; i >= 0; i -= 4) {
        put_ch(H[(v >> i) & 0xF]);
    }
}

static void put_u32(DWORD v) {
    char tmp[16];
    int n = 0;
    if (v == 0) { put_ch('0'); return; }
    while (v > 0) { tmp[n++] = (char)('0' + (v % 10)); v /= 10; }
    while (n > 0) put_ch(tmp[--n]);
}

static void put_nl(void) {
    put_ch('\r');
    put_ch('\n');
    flush_out();
}

static void zmem(void *p, DWORD n) {
    BYTE *b = (BYTE *)p;
    while (n--) *b++ = 0;
}

#ifdef _MSC_VER
#pragma function(memset)
void * __cdecl memset(void *dst, int val, size_t count) {
    BYTE *p = (BYTE *)dst;
    while (count--) *p++ = (BYTE)val;
    return dst;
}
#pragma function(memcpy)
void * __cdecl memcpy(void *dst, const void *src, size_t count) {
    BYTE *d = (BYTE *)dst;
    const BYTE *s = (const BYTE *)src;
    while (count--) *d++ = *s++;
    return dst;
}
#endif

static UINT read_dib_ct(HDC memdc, HBITMAP hbm, RGBQUAD ct[256]) {
    DIBSECTION ds;
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD c[256];
    } bmi;
    UINT got;
    int i;
    zmem(ct, sizeof(RGBQUAD) * 256);
    {
        HGDIOBJ old = SelectObject(memdc, hbm);
        if (old) {
            got = GetDIBColorTable(memdc, 0, 256, ct);
            SelectObject(memdc, old);
            if (got > 0) return got;
        }
    }
    zmem(&ds, sizeof(ds));
    if (GetObjectA(hbm, sizeof(ds), &ds) != sizeof(ds) || ds.dsBmih.biBitCount > 8) {
        return 0;
    }
    zmem(&bmi, sizeof(bmi));
    bmi.h.biSize = sizeof(BITMAPINFOHEADER);
    bmi.h.biWidth = ds.dsBm.bmWidth;
    bmi.h.biHeight = ds.dsBmih.biHeight;
    bmi.h.biPlanes = 1;
    bmi.h.biBitCount = ds.dsBmih.biBitCount;
    if (GetDIBits(memdc, hbm, 0, (UINT)(ds.dsBm.bmHeight < 0 ? -ds.dsBm.bmHeight : ds.dsBm.bmHeight),
                  NULL, (BITMAPINFO *)&bmi, DIB_RGB_COLORS)) {
        int n = 1 << ds.dsBmih.biBitCount;
        for (i = 0; i < n; i++) ct[i] = bmi.c[i];
        return (UINT)n;
    }
    return 0;
}

static void dump_ct(const char *label, HDC memdc, HBITMAP hbm, int nshow) {
    RGBQUAD ct[256];
    UINT got = read_dib_ct(memdc, hbm, ct);
    int i;
    put_str(label);
    put_str(" ct_got=");
    put_u32(got);
    if (got > 0 && nshow > 0) {
        int lim = (int)got < nshow ? (int)got : nshow;
        put_str(" [");
        for (i = 0; i < lim; i++) {
            DWORD q = ((DWORD)ct[i].rgbRed << 16) | ((DWORD)ct[i].rgbGreen << 8) | (DWORD)ct[i].rgbBlue;
            if (i > 0) put_ch(' ');
            put_hex(q, 6);
        }
        put_ch(']');
    }
    put_nl();
}

static void dump_ct_all(const char *label, HDC memdc, HBITMAP hbm) {
    RGBQUAD ct[256];
    UINT got = read_dib_ct(memdc, hbm, ct);
    int i;
    put_str(label);
    put_str(" ct_got=");
    put_u32(got);
    put_nl();
    for (i = 0; i < (int)got; i++) {
        DWORD q = ((DWORD)ct[i].rgbRed << 16) | ((DWORD)ct[i].rgbGreen << 8) | (DWORD)ct[i].rgbBlue;
        if ((i % 8) == 0) {
            put_str("  ");
            put_hex((DWORD)i, 2);
            put_str(":");
        }
        put_ch(' ');
        put_hex(q, 6);
        if ((i % 8) == 7 || i == (int)got - 1) put_nl();
    }
}

static void dump_il(const char *label, HIMAGELIST himl, HDC memdc, int nshow) {
    IMAGEINFO ii;
    DIBSECTION ds;
    int objret;
    put_str(label);
    if (!himl) {
        put_str(" himl=0");
        put_nl();
        return;
    }
    zmem(&ii, sizeof(ii));
    if (!ImageList_GetImageInfo(himl, 0, &ii)) {
        put_str(" himl!=0 getinfo=0 count=");
        put_u32((DWORD)ImageList_GetImageCount(himl));
        put_nl();
        return;
    }
    zmem(&ds, sizeof(ds));
    objret = GetObjectA(ii.hbmImage, sizeof(ds), &ds);
    put_str(" himl!=0 obj=");
    put_u32((DWORD)objret);
    put_str(" bmBpp=");
    put_u32((DWORD)ds.dsBm.bmBitsPixel);
    put_str(" biBpp=");
    put_u32((DWORD)ds.dsBmih.biBitCount);
    put_str(" w=");
    put_u32((DWORD)ds.dsBm.bmWidth);
    put_str(" h=");
    put_u32((DWORD)ds.dsBm.bmHeight);
    put_nl();
    if (ds.dsBm.bmBits && ds.dsBmih.biBitCount <= 8 && nshow > 0) {
        dump_ct("  ", memdc, ii.hbmImage, nshow);
    }
}

static void dump_il_all(const char *label, HIMAGELIST himl, HDC memdc) {
    IMAGEINFO ii;
    if (!himl || !ImageList_GetImageInfo(himl, 0, &ii)) {
        put_str(label);
        put_str(" no_info");
        put_nl();
        return;
    }
    dump_ct_all(label, memdc, ii.hbmImage);
}

static void dump_px(const char *label, HIMAGELIST himl, HDC memdc, int idx) {
    IMAGEINFO ii;
    BYTE raw0 = 0xFF, raw1 = 0xFF;
    DWORD c0 = 0xFFFFFF, c1 = 0xFFFFFF;
    DIBSECTION ds;
    RGBQUAD ct[256];
    UINT got = 0;
    if (!himl || !ImageList_GetImageInfo(himl, idx, &ii)) {
        put_str(label);
        put_str(" no_info");
        put_nl();
        return;
    }
    zmem(&ds, sizeof(ds));
    GetObjectA(ii.hbmImage, sizeof(ds), &ds);
    if (ds.dsBm.bmBits && ds.dsBmih.biBitCount == 8) {
        BYTE *base = (BYTE *)ds.dsBm.bmBits;
        int stride = (ds.dsBm.bmWidth + 3) & ~3;
        int y = (ds.dsBmih.biHeight > 0) ? (ds.dsBm.bmHeight - 1 - ii.rcImage.top) : ii.rcImage.top;
        raw0 = base[y * stride + ii.rcImage.left];
        raw1 = base[y * stride + ii.rcImage.left + 1];
        got = read_dib_ct(memdc, ii.hbmImage, ct);
        if (got == 256) {
            c0 = ((DWORD)ct[raw0].rgbRed << 16) | ((DWORD)ct[raw0].rgbGreen << 8) | (DWORD)ct[raw0].rgbBlue;
            c1 = ((DWORD)ct[raw1].rgbRed << 16) | ((DWORD)ct[raw1].rgbGreen << 8) | (DWORD)ct[raw1].rgbBlue;
        }
    }
    {
        BITMAPINFO bmi;
        BYTE *db = NULL;
        HBITMAP d24;
        HDC ddc = CreateCompatibleDC(memdc);
        HGDIOBJ old;
        COLORREF g0, g1;
        zmem(&bmi, sizeof(bmi));
        bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        bmi.bmiHeader.biWidth = 4;
        bmi.bmiHeader.biHeight = -4;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 24;
        d24 = CreateDIBSection(memdc, &bmi, DIB_RGB_COLORS, (void **)&db, NULL, 0);
        if (db) zmem(db, 4 * 4 * 3);
        old = SelectObject(ddc, d24);
        ImageList_Draw(himl, idx, ddc, 0, 0, ILD_NORMAL);
        g0 = GetPixel(ddc, 0, 0);
        g1 = GetPixel(ddc, 1, 0);
        SelectObject(ddc, old);
        DeleteObject(d24);
        DeleteDC(ddc);
        put_str(label);
        put_str(" raw="); put_hex(raw0, 2); put_ch(','); put_hex(raw1, 2);
        put_str(" ct_rgb="); put_hex(c0, 6); put_ch(','); put_hex(c1, 6);
        put_str(" draw_bgr="); put_hex(g0, 6); put_ch(','); put_hex(g1, 6);
        put_nl();
    }
}

static HBITMAP make_dib8_sz(HDC dc, int w, int h, DWORD seed, DWORD clr_used, BYTE **out_bits, BYTE p0, BYTE p1) {
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD c[256];
    } bmi;
    int i, n = clr_used ? (int)clr_used : 256;
    HBITMAP hbm;
    BYTE *bits = NULL;
    zmem(&bmi, sizeof(bmi));
    bmi.h.biSize = sizeof(BITMAPINFOHEADER);
    bmi.h.biWidth = w;
    bmi.h.biHeight = -h;
    bmi.h.biPlanes = 1;
    bmi.h.biBitCount = 8;
    bmi.h.biClrUsed = clr_used;
    for (i = 0; i < n; i++) {
        bmi.c[i].rgbRed = (BYTE)((i * 7 + seed * 31 + 13) & 0xFF);
        bmi.c[i].rgbGreen = (BYTE)((i * 11 + seed * 17 + 41) & 0xFF);
        bmi.c[i].rgbBlue = (BYTE)((i * 13 + seed * 53 + 73) & 0xFF);
    }
    if (seed == 1) {
        bmi.c[0].rgbRed = 0x01; bmi.c[0].rgbGreen = 0x02; bmi.c[0].rgbBlue = 0x03;
        bmi.c[1].rgbRed = 0x12; bmi.c[1].rgbGreen = 0x34; bmi.c[1].rgbBlue = 0x56;
        bmi.c[2].rgbRed = 0xFE; bmi.c[2].rgbGreen = 0xDC; bmi.c[2].rgbBlue = 0xBA;
        if (n > 17) {
            bmi.c[17].rgbRed = 0xAB; bmi.c[17].rgbGreen = 0xCD; bmi.c[17].rgbBlue = 0xEF;
        }
    } else if (seed == 2) {
        bmi.c[0].rgbRed = 0xF1; bmi.c[0].rgbGreen = 0xE2; bmi.c[0].rgbBlue = 0xD3;
        bmi.c[1].rgbRed = 0x24; bmi.c[1].rgbGreen = 0x68; bmi.c[1].rgbBlue = 0xAC;
        bmi.c[2].rgbRed = 0x11; bmi.c[2].rgbGreen = 0xEE; bmi.c[2].rgbBlue = 0x77;
        if (n > 17) {
            bmi.c[17].rgbRed = 0x55; bmi.c[17].rgbGreen = 0x22; bmi.c[17].rgbBlue = 0x88;
        }
    }
    hbm = CreateDIBSection(dc, (BITMAPINFO *)&bmi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    if (bits) {
        int stride = (w + 3) & ~3;
        for (i = 0; i < stride * h; i++) bits[i] = p0;
        if (w > 1) bits[1] = p1;
    }
    if (out_bits) *out_bits = bits;
    return hbm;
}

static HBITMAP make_dib4(HDC dc, DWORD seed) {
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD c[16];
    } bmi;
    int i;
    BYTE *bits = NULL;
    HBITMAP hbm;
    zmem(&bmi, sizeof(bmi));
    bmi.h.biSize = sizeof(BITMAPINFOHEADER);
    bmi.h.biWidth = 4;
    bmi.h.biHeight = -4;
    bmi.h.biPlanes = 1;
    bmi.h.biBitCount = 4;
    for (i = 0; i < 16; i++) {
        bmi.c[i].rgbRed = (BYTE)((i * 15 + seed * 29 + 7) & 0xFF);
        bmi.c[i].rgbGreen = (BYTE)((i * 19 + seed * 13 + 31) & 0xFF);
        bmi.c[i].rgbBlue = (BYTE)((i * 23 + seed * 41 + 59) & 0xFF);
    }
    bmi.c[0].rgbRed = 0x0A; bmi.c[0].rgbGreen = 0x1B; bmi.c[0].rgbBlue = 0x2C;
    bmi.c[1].rgbRed = 0xDE; bmi.c[1].rgbGreen = 0xAD; bmi.c[1].rgbBlue = 0xBE;
    hbm = CreateDIBSection(dc, (BITMAPINFO *)&bmi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    if (bits) {
        for (i = 0; i < 16; i++) bits[i] = 0x10;
    }
    return hbm;
}

static HBITMAP make_dib1(HDC dc) {
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD c[2];
    } bmi;
    BYTE *bits = NULL;
    HBITMAP hbm;
    zmem(&bmi, sizeof(bmi));
    bmi.h.biSize = sizeof(BITMAPINFOHEADER);
    bmi.h.biWidth = 4;
    bmi.h.biHeight = -4;
    bmi.h.biPlanes = 1;
    bmi.h.biBitCount = 1;
    bmi.c[0].rgbRed = 0x12; bmi.c[0].rgbGreen = 0x34; bmi.c[0].rgbBlue = 0x56;
    bmi.c[1].rgbRed = 0xFE; bmi.c[1].rgbGreen = 0xDC; bmi.c[1].rgbBlue = 0xBA;
    hbm = CreateDIBSection(dc, (BITMAPINFO *)&bmi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    if (bits) zmem(bits, 16);
    return hbm;
}

static HBITMAP make_dib24_sz(HDC dc, int w, int h, COLORREF c0, COLORREF c1) {
    BITMAPINFO bmi;
    BYTE *bits = NULL;
    HBITMAP hbm;
    HDC tmp;
    HGDIOBJ old;
    zmem(&bmi, sizeof(bmi));
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 24;
    hbm = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    tmp = CreateCompatibleDC(dc);
    old = SelectObject(tmp, hbm);
    SetPixel(tmp, 0, 0, c0);
    SetPixel(tmp, 1, 0, c1);
    SelectObject(tmp, old);
    DeleteDC(tmp);
    return hbm;
}

static HBITMAP make_mono_fill(int w, int h, BYTE v) {
    BYTE bits[32];
    int i;
    for (i = 0; i < 32; i++) bits[i] = v;
    return CreateBitmap(w, h, 1, 1, bits);
}

static void dump_getdibits_mono(const char *label, HDC screen, int bpp) {
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD c[256];
    } bmi;
    HBITMAP mono;
    int got, i;
    BYTE px[4];
    zmem(&bmi, sizeof(bmi));
    bmi.h.biSize = sizeof(BITMAPINFOHEADER);
    bmi.h.biWidth = 1;
    bmi.h.biHeight = 1;
    bmi.h.biPlanes = 1;
    bmi.h.biBitCount = (WORD)bpp;
    mono = CreateBitmap(1, 1, 1, 1, NULL);
    got = GetDIBits(screen, mono, 0, 1, px, (BITMAPINFO *)&bmi, DIB_RGB_COLORS);
    DeleteObject(mono);
    put_str(label);
    put_str(" ret="); put_u32((DWORD)got);
    put_str(" clrUsed="); put_u32(bmi.h.biClrUsed);
    put_nl();
    for (i = 0; i < (1 << bpp); i++) {
        DWORD q = ((DWORD)bmi.c[i].rgbRed << 16) | ((DWORD)bmi.c[i].rgbGreen << 8) | (DWORD)bmi.c[i].rgbBlue;
        if ((i % 8) == 0) {
            put_str("  "); put_hex((DWORD)i, 2); put_str(":");
        }
        put_ch(' '); put_hex(q, 6);
        if ((i % 8) == 7 || i == (1 << bpp) - 1) put_nl();
    }
}

static void probe_all_even_flags(HDC memdc, HBITMAP seed24) {
    DWORD f;
    put_str("=== ALL EVEN FLAGS (0x00..0xFE) ACCEPTED ===");
    put_nl();
    for (f = 0; f <= 0xFE; f += 2) {
        HIMAGELIST himl = ImageList_Create(4, 4, f, 2, 4);
        if (himl) {
            IMAGEINFO ii;
            DIBSECTION ds;
            int objret;
            zmem(&ii, sizeof(ii));
            if (!ImageList_GetImageInfo(himl, 0, &ii)) {
                ImageList_Add(himl, seed24, NULL);
                ImageList_GetImageInfo(himl, 0, &ii);
            }
            zmem(&ds, sizeof(ds));
            objret = GetObjectA(ii.hbmImage, sizeof(ds), &ds);
            put_str("  FLAG 0x"); put_hex(f, 2);
            put_str(" obj="); put_u32((DWORD)objret);
            put_str(" bmBpp="); put_u32((DWORD)ds.dsBm.bmBitsPixel);
            put_str(" biBpp="); put_u32((DWORD)ds.dsBmih.biBitCount);
            put_nl();
            ImageList_Destroy(himl);
        }
    }
}

static void probe_create_tables(HDC memdc, HBITMAP seed24) {
    HIMAGELIST himl;
    himl = ImageList_Create(4, 4, ILC_COLOR, 2, 4);
    ImageList_Add(himl, seed24, NULL);
    dump_il_all("CREATE_ILC_COLOR", himl, memdc);
    ImageList_Destroy(himl);

    himl = ImageList_Create(4, 4, ILC_COLOR4, 2, 4);
    ImageList_Add(himl, seed24, NULL);
    dump_il_all("CREATE_ILC_COLOR4", himl, memdc);
    ImageList_Destroy(himl);

    himl = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(himl, seed24, NULL);
    dump_il_all("CREATE_ILC_COLOR8", himl, memdc);
    ImageList_Destroy(himl);
}

static void probe_lifecycle(HDC screen, HDC memdc) {
    BYTE *b8 = NULL, *b8b = NULL, *b8_8 = NULL, *b8_16 = NULL;
    HBITMAP src8 = make_dib8_sz(screen, 4, 4, 1, 0, &b8, 17, 2);
    HBITMAP src8b = make_dib8_sz(screen, 4, 4, 2, 0, &b8b, 17, 2);
    HBITMAP src8b_8 = make_dib8_sz(screen, 8, 8, 2, 0, &b8_8, 17, 2);
    HBITMAP src8_16 = make_dib8_sz(screen, 4, 4, 1, 16, &b8_16, 1, 2);
    HBITMAP src4 = make_dib4(screen, 1);
    HBITMAP src4b = make_dib4(screen, 2);
    HBITMAP src1 = make_dib1(screen);
    HBITMAP src24 = make_dib24_sz(screen, 4, 4, RGB(0x66, 0x99, 0x33), RGB(0x12, 0x34, 0x56));
    HBITMAP src24_8 = make_dib24_sz(screen, 8, 8, RGB(0x66, 0x99, 0x33), RGB(0x12, 0x34, 0x56));
    HBITMAP src24b = make_dib24_sz(screen, 4, 4, RGB(0x20, 0x40, 0x60), RGB(0xAA, 0x55, 0x11));
    HBITMAP m0 = make_mono_fill(4, 4, 0x00);
    HBITMAP m1 = make_mono_fill(4, 4, 0xFF);
    HIMAGELIST il, dup;
    int i;

    put_str("=== LIFECYCLE TESTS ==="); put_nl();
    dump_ct("src8_ct", memdc, src8, 4);
    dump_ct("src8b_ct", memdc, src8b, 4);

    /* Test A: Add(src8) -> Add(src8b) x3 (expand) -> Remove(1) -> SetImageCount(12) -> Duplicate -> Remove(-1) -> Add(src24) */
    il = ImageList_Create(4, 4, ILC_COLOR8, 1, 4);
    ImageList_Add(il, src8, NULL);
    dump_il("A.after_add1", il, memdc, 4);
    dump_px("A.px0_after_add1", il, memdc, 0);
    ImageList_Add(il, src8b, NULL);
    dump_il("A.after_add2", il, memdc, 4);
    dump_px("A.px1_after_add2", il, memdc, 1);
    ImageList_Add(il, src8b, NULL);
    ImageList_Add(il, src8b, NULL);
    dump_il("A.after_expand", il, memdc, 4);
    ImageList_Remove(il, 1);
    dump_il("A.after_remove1", il, memdc, 4);
    ImageList_SetImageCount(il, 12);
    dump_il("A.after_setcount12", il, memdc, 4);
    dup = ImageList_Duplicate(il);
    dump_il("A.duplicate", dup, memdc, 4);
    ImageList_Destroy(dup);
    ImageList_Remove(il, -1);
    ImageList_Add(il, src24, NULL);
    dump_il("A.after_remove_all_add24", il, memdc, 4);
    ImageList_Destroy(il);

    /* Test B: AddMasked(src8) first */
    il = ImageList_Create(4, 4, ILC_COLOR8 | ILC_MASK, 1, 4);
    ImageList_AddMasked(il, src8, RGB(0xFE, 0xDC, 0xBA));
    dump_il("B.after_addmasked", il, memdc, 4);
    dump_px("B.px0", il, memdc, 0);
    ImageList_Destroy(il);

    /* Test C: Add(src24) first then Add(src8) */
    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src24, NULL);
    dump_il("C.after_add24", il, memdc, 4);
    dump_px("C.px0_24", il, memdc, 0);
    ImageList_Add(il, src8, NULL);
    dump_il("C.after_add8", il, memdc, 4);
    dump_px("C.px1_8", il, memdc, 1);
    ImageList_Destroy(il);

    /* Test D: Add(src8) then Replace(0, src8b) */
    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_Replace(il, 0, src8b, NULL);
    dump_il("D.after_replace8b", il, memdc, 4);
    dump_px("D.px0", il, memdc, 0);
    ImageList_Destroy(il);

    /* Test E: ILC_COLOR8|ILC_PALETTE Add(src8) */
    il = ImageList_Create(4, 4, ILC_COLOR8 | ILC_PALETTE, 2, 4);
    ImageList_Add(il, src8, NULL);
    dump_il("E.after_add8", il, memdc, 4);
    dump_px("E.px0", il, memdc, 0);
    ImageList_Destroy(il);

    /* Test F: ImageList_Draw onto 8-bit DIB and screen DC with realized palette */
    {
        struct { WORD v; WORD n; PALETTEENTRY e[256]; } lp;
        HPALETTE hpal, oldp;
        HBITMAP dst8, olddst;
        HDC dst_dc = CreateCompatibleDC(screen);
        BYTE *db = NULL;
        lp.v = 0x0300;
        lp.n = 256;
        for (i = 0; i < 256; i++) {
            lp.e[i].peRed = (BYTE)i;
            lp.e[i].peGreen = (BYTE)(255 - i);
            lp.e[i].peBlue = 0x40;
            lp.e[i].peFlags = 0;
        }
        lp.e[10].peRed = 0x66; lp.e[10].peGreen = 0x99; lp.e[10].peBlue = 0x33;
        lp.e[11].peRed = 0x12; lp.e[11].peGreen = 0x34; lp.e[11].peBlue = 0x56;
        hpal = CreatePalette((LOGPALETTE *)&lp);
        dst8 = make_dib8_sz(screen, 4, 4, 1, 0, &db, 0, 0);
        olddst = (HBITMAP)SelectObject(dst_dc, dst8);
        oldp = SelectPalette(dst_dc, hpal, FALSE);
        RealizePalette(dst_dc);

        il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
        ImageList_Add(il, src24, NULL);
        ImageList_Draw(il, 0, dst_dc, 0, 0, ILD_NORMAL);
        put_str("F.draw_on_dib8_with_pal px0="); put_hex(GetPixel(dst_dc, 0, 0), 6);
        put_str(" idx0="); put_hex(db ? db[0] : 0xFF, 2); put_nl();
        {
            HDC sdc = GetDC(NULL);
            HPALETTE sp = SelectPalette(sdc, hpal, FALSE);
            RealizePalette(sdc);
            ImageList_Draw(il, 0, sdc, 0, 0, ILD_NORMAL);
            put_str("F.draw_on_screen px0="); put_hex(GetPixel(sdc, 0, 0), 6); put_nl();
            SelectPalette(sdc, sp, FALSE);
            ReleaseDC(NULL, sdc);
        }
        ImageList_Destroy(il);
        SelectPalette(dst_dc, oldp, FALSE);
        SelectObject(dst_dc, olddst);
        DeleteObject(dst8);
        DeleteObject(hpal);
        DeleteDC(dst_dc);
    }

    /* Test G: ImageList_Copy(ILCF_SWAP) between two distinct lists */
    {
        HIMAGELIST a = ImageList_Create(4, 4, ILC_COLOR8 | ILC_MASK, 2, 4);
        HIMAGELIST b = ImageList_Create(4, 4, ILC_COLOR8 | ILC_MASK, 2, 4);
        ImageList_Add(a, src24, m0);
        ImageList_Add(b, src24b, m1);
        ImageList_Copy(a, 0, b, 0, ILCF_SWAP);
        dump_px("G.a_after", a, memdc, 0);
        dump_px("G.b_after", b, memdc, 0);
        ImageList_Destroy(a);
        ImageList_Destroy(b);
    }

    /* Test H: ImageList_SetIconSize color table survival */
    put_str("=== TEST H: SetIconSize ==="); put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_SetIconSize(il, 8, 8);
    ImageList_Add(il, src24_8, NULL);
    dump_il("H1.seticonsize_add24", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_SetIconSize(il, 8, 8);
    ImageList_Add(il, src8b_8, NULL);
    dump_il("H2.seticonsize_add8b", il, memdc, 4);
    ImageList_Destroy(il);

    /* Test I: Re-adoption when cur returns to 0 */
    put_str("=== TEST I: cur==0 re-adoption ==="); put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_Remove(il, -1);
    ImageList_Add(il, src8b, NULL);
    dump_il("I1.add8_rmall_add8b", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_Remove(il, 0);
    ImageList_Add(il, src8b, NULL);
    dump_il("I2.add8_rm0_add8b", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_Remove(il, 0);
    ImageList_Add(il, src24, NULL);
    dump_il("I3.add8_rm0_add24", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src24, NULL);
    ImageList_Remove(il, 0);
    ImageList_Add(il, src8, NULL);
    dump_il("I4.add24_rm0_add8", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src24, NULL);
    ImageList_Remove(il, -1);
    ImageList_Add(il, src8, NULL);
    dump_il("I5.add24_rmall_add8", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_SetImageCount(il, 0);
    ImageList_Add(il, src8b, NULL);
    dump_il("I6.add8_setcnt0_add8b", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    ImageList_SetImageCount(il, 0);
    ImageList_Add(il, src24, NULL);
    dump_il("I7.add8_setcnt0_add24", il, memdc, 4);
    ImageList_Destroy(il);

    /* Test J: biClrUsed / depth edge cases and ILC_COLOR4 / ILC_COLOR adoption */
    put_str("=== TEST J: biClrUsed & depths ==="); put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8_16, NULL);
    dump_il("J1.ilc8_add_dib8_clrused16", il, memdc, 20);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src4, NULL);
    dump_il("J2.ilc8_add_dib4", il, memdc, 20);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src1, NULL);
    dump_il("J3.ilc8_add_dib1", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR4, 1, 4);
    ImageList_Add(il, src4, NULL);
    dump_il("J4.ilc4_add_dib4", il, memdc, 4);
    ImageList_Add(il, src4b, NULL);
    ImageList_Add(il, src4b, NULL);
    ImageList_Add(il, src4b, NULL);
    dump_il("J4.ilc4_after_expand", il, memdc, 4);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR, 1, 4);
    ImageList_Add(il, src4, NULL);
    dump_il("J5.ilc0_add_dib4", il, memdc, 4);
    ImageList_Destroy(il);

    /* Test K: ImageList_BeginDrag color table survival */
    put_str("=== TEST K: BeginDrag ==="); put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8 | ILC_MASK, 2, 4);
    ImageList_Add(il, src8, m0);
    if (ImageList_BeginDrag(il, 0, 0, 0)) {
        HIMAGELIST drag_il = ImageList_GetDragImage(NULL, NULL);
        dump_il("K.drag_il", drag_il, memdc, 4);
        ImageList_EndDrag();
    } else {
        put_str("K.drag_il failed"); put_nl();
    }
    ImageList_Destroy(il);

    /* Test L: src8 (256 colors) and src1 (2 colors) added to empty ILC_COLOR4 */
    put_str("=== TEST L: ILC_COLOR4 + src8/src1 ==="); put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR4, 2, 4);
    ImageList_Add(il, src8, NULL);
    dump_il("L1.ilc4_add_dib8", il, memdc, 16);
    ImageList_Destroy(il);

    il = ImageList_Create(4, 4, ILC_COLOR4, 2, 4);
    ImageList_Add(il, src1, NULL);
    dump_il("L2.ilc4_add_dib1", il, memdc, 4);
    ImageList_Destroy(il);

    /* Test M: default-table DIB added, emptied, then custom DIB (one-shot vs table compare) */
    put_str("=== TEST M: default-table DIB then custom ==="); put_nl();
    {
        HIMAGELIST ref4 = ImageList_Create(4, 4, ILC_COLOR4, 2, 4);
        HIMAGELIST ref8 = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
        IMAGEINFO ii4, ii8;
        struct { BITMAPINFOHEADER h; RGBQUAD c[16]; } bmi4d;
        struct { BITMAPINFOHEADER h; RGBQUAD c[256]; } bmi8d;
        HBITMAP d4_def, d8_def;
        BYTE *bp = NULL;
        ImageList_Add(ref4, src24, NULL);
        ImageList_Add(ref8, src24, NULL);
        ImageList_GetImageInfo(ref4, 0, &ii4);
        ImageList_GetImageInfo(ref8, 0, &ii8);
        zmem(&bmi4d, sizeof(bmi4d));
        bmi4d.h.biSize = sizeof(BITMAPINFOHEADER);
        bmi4d.h.biWidth = 4; bmi4d.h.biHeight = -4; bmi4d.h.biPlanes = 1; bmi4d.h.biBitCount = 4;
        {
            RGBQUAD tmp[256];
            read_dib_ct(memdc, ii4.hbmImage, tmp);
            for (i = 0; i < 16; i++) bmi4d.c[i] = tmp[i];
        }
        zmem(&bmi8d, sizeof(bmi8d));
        bmi8d.h.biSize = sizeof(BITMAPINFOHEADER);
        bmi8d.h.biWidth = 4; bmi8d.h.biHeight = -4; bmi8d.h.biPlanes = 1; bmi8d.h.biBitCount = 8;
        read_dib_ct(memdc, ii8.hbmImage, bmi8d.c);
        ImageList_Destroy(ref4);
        ImageList_Destroy(ref8);

        d4_def = CreateDIBSection(screen, (BITMAPINFO *)&bmi4d, DIB_RGB_COLORS, (void **)&bp, NULL, 0);
        if (bp) zmem(bp, 16);
        d8_def = CreateDIBSection(screen, (BITMAPINFO *)&bmi8d, DIB_RGB_COLORS, (void **)&bp, NULL, 0);
        if (bp) zmem(bp, 16);

        il = ImageList_Create(4, 4, ILC_COLOR4, 2, 4);
        ImageList_Add(il, d4_def, NULL);
        ImageList_Remove(il, 0);
        ImageList_Add(il, src4, NULL);
        dump_il("M1.ilc4_def_rm0_add4", il, memdc, 4);
        ImageList_Destroy(il);

        il = ImageList_Create(4, 4, ILC_COLOR4, 2, 4);
        ImageList_Add(il, d4_def, NULL);
        ImageList_Remove(il, -1);
        ImageList_Add(il, src4, NULL);
        dump_il("M2.ilc4_def_rmall_add4", il, memdc, 4);
        ImageList_Destroy(il);

        il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
        ImageList_Add(il, d8_def, NULL);
        ImageList_Remove(il, 0);
        ImageList_Add(il, src8, NULL);
        dump_il("M3.ilc8_def_rm0_add8", il, memdc, 4);
        ImageList_Destroy(il);

        il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
        ImageList_Add(il, d8_def, NULL);
        ImageList_Remove(il, -1);
        ImageList_Add(il, src8, NULL);
        dump_il("M4.ilc8_def_rmall_add8", il, memdc, 4);
        ImageList_Destroy(il);

        DeleteObject(d8_def);
        DeleteObject(d4_def);
    }

    DeleteObject(m1);
    DeleteObject(m0);
    DeleteObject(src24b);
    DeleteObject(src24_8);
    DeleteObject(src24);
    DeleteObject(src1);
    DeleteObject(src4b);
    DeleteObject(src4);
    DeleteObject(src8_16);
    DeleteObject(src8b_8);
    DeleteObject(src8b);
    DeleteObject(src8);
}

void __stdcall entry(void) {
    HDC screen, memdc;
    HBITMAP seed24;
    DWORD ver;
    int bpp;

    InitCommonControls();

    g_file = CreateFileA("C:\\ILC8\\ILC8.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                         CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (g_file == INVALID_HANDLE_VALUE) {
        g_file = CreateFileA("ILC8.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                             CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    }

    ver = GetVersion();
    screen = GetDC(NULL);
    memdc = CreateCompatibleDC(screen);
    bpp = GetDeviceCaps(screen, BITSPIXEL);

    put_str("GetVersion=0x"); put_hex(ver, 8);
    put_str(" BITSPIXEL="); put_u32((DWORD)bpp);
    put_nl();

    dump_getdibits_mono("GETDIBITS_MONO_4", screen, 4);
    dump_getdibits_mono("GETDIBITS_MONO_8", screen, 8);

    seed24 = make_dib24_sz(screen, 4, 4, RGB(0x66, 0x99, 0x33), RGB(0x12, 0x34, 0x56));

    probe_all_even_flags(memdc, seed24);
    probe_create_tables(memdc, seed24);
    probe_lifecycle(screen, memdc);

    DeleteObject(seed24);
    DeleteDC(memdc);
    ReleaseDC(NULL, screen);

    put_str("done"); put_nl();
    if (g_file != INVALID_HANDLE_VALUE) CloseHandle(g_file);
    ExitProcess(0);
}

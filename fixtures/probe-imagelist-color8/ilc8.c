/*
 * Windows 98 SE probe for COMCTL32 ImageList_Create(ILC_COLOR*) color tables,
 * custom 8-bit DIB section adoption/preservation across rebuilds,
 * ImageList_Draw palette handling, and ImageList_Copy(ILCF_SWAP).
 *
 * Built with MSVC x86 without the C runtime (/GS- /SUBSYSTEM:WINDOWS,4.0).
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
    /* Try GetDIBColorTable first (works if not selected elsewhere). */
    {
        HGDIOBJ old = SelectObject(memdc, hbm);
        if (old) {
            got = GetDIBColorTable(memdc, 0, 256, ct);
            SelectObject(memdc, old);
            if (got > 0) return got;
        }
    }
    /* Otherwise use GetDIBits with NULL bits (works when hbm is selected in ImageList's DC). */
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
        /* Try empty list: still check via raw? GetImageInfo fails if count == 0 */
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
    put_str(" bits=");
    put_hex((DWORD)ds.dsBm.bmBits, 8);
    put_nl();
    if (ds.dsBm.bmBits && ds.dsBmih.biBitCount == 8 && nshow > 0) {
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
    /* Also verify via ImageList_Draw into a 24-bit DIBSection (never touches selection of hbmImage). */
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

static HBITMAP make_dib8(HDC dc, DWORD seed, BYTE **out_bits, BYTE p0, BYTE p1) {
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD c[256];
    } bmi;
    int i;
    HBITMAP hbm;
    BYTE *bits = NULL;
    zmem(&bmi, sizeof(bmi));
    bmi.h.biSize = sizeof(BITMAPINFOHEADER);
    bmi.h.biWidth = 4;
    bmi.h.biHeight = -4; /* top-down */
    bmi.h.biPlanes = 1;
    bmi.h.biBitCount = 8;
    for (i = 0; i < 256; i++) {
        /* Distinct non-halftone RGB values */
        bmi.c[i].rgbRed = (BYTE)((i * 7 + seed * 31 + 13) & 0xFF);
        bmi.c[i].rgbGreen = (BYTE)((i * 11 + seed * 17 + 41) & 0xFF);
        bmi.c[i].rgbBlue = (BYTE)((i * 13 + seed * 53 + 73) & 0xFF);
    }
    if (seed == 1) {
        bmi.c[0].rgbRed = 0x01; bmi.c[0].rgbGreen = 0x02; bmi.c[0].rgbBlue = 0x03;
        bmi.c[1].rgbRed = 0x12; bmi.c[1].rgbGreen = 0x34; bmi.c[1].rgbBlue = 0x56;
        bmi.c[2].rgbRed = 0xFE; bmi.c[2].rgbGreen = 0xDC; bmi.c[2].rgbBlue = 0xBA;
        bmi.c[17].rgbRed = 0xAB; bmi.c[17].rgbGreen = 0xCD; bmi.c[17].rgbBlue = 0xEF;
        bmi.c[200].rgbRed = 0x33; bmi.c[200].rgbGreen = 0x66; bmi.c[200].rgbBlue = 0x99;
    } else if (seed == 2) {
        bmi.c[0].rgbRed = 0xF1; bmi.c[0].rgbGreen = 0xE2; bmi.c[0].rgbBlue = 0xD3;
        bmi.c[1].rgbRed = 0x24; bmi.c[1].rgbGreen = 0x68; bmi.c[1].rgbBlue = 0xAC;
        bmi.c[2].rgbRed = 0x11; bmi.c[2].rgbGreen = 0xEE; bmi.c[2].rgbBlue = 0x77;
        bmi.c[17].rgbRed = 0x55; bmi.c[17].rgbGreen = 0x22; bmi.c[17].rgbBlue = 0x88;
    }
    hbm = CreateDIBSection(dc, (BITMAPINFO *)&bmi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    if (bits) {
        for (i = 0; i < 16; i++) bits[i] = p0;
        bits[1] = p1;
    }
    if (out_bits) *out_bits = bits;
    return hbm;
}

static HBITMAP make_dib24(HDC dc, COLORREF c0, COLORREF c1) {
    BITMAPINFO bmi;
    BYTE *bits = NULL;
    HBITMAP hbm;
    HDC tmp;
    HGDIOBJ old;
    zmem(&bmi, sizeof(bmi));
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = 4;
    bmi.bmiHeader.biHeight = -4;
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
    put_str(" ret=");
    put_u32((DWORD)got);
    put_str(" clrUsed=");
    put_u32(bmi.h.biClrUsed);
    put_nl();
    for (i = 0; i < (1 << bpp); i++) {
        DWORD q = ((DWORD)bmi.c[i].rgbRed << 16) | ((DWORD)bmi.c[i].rgbGreen << 8) | (DWORD)bmi.c[i].rgbBlue;
        if ((i % 8) == 0) {
            put_str("  ");
            put_hex((DWORD)i, 2);
            put_str(":");
        }
        put_ch(' ');
        put_hex(q, 6);
        if ((i % 8) == 7 || i == (1 << bpp) - 1) put_nl();
    }
}

/*
 * Check initial color table of ImageList_Create by temporarily adding a 24-bit
 * image (only if ImageList_GetImageInfo(0) fails on an empty list).
 */
static void probe_create_flag(const char *name, DWORD flags, HDC memdc, HBITMAP seed24, int dump_all) {
    HIMAGELIST himl = ImageList_Create(4, 4, flags, 2, 4);
    IMAGEINFO ii;
    int added = 0;
    put_str("CREATE ");
    put_str(name);
    put_str(" flags=0x");
    put_hex(flags, 4);
    if (!himl) {
        put_str(" -> NULL");
        put_nl();
        return;
    }
    zmem(&ii, sizeof(ii));
    if (!ImageList_GetImageInfo(himl, 0, &ii)) {
        ImageList_Add(himl, seed24, NULL);
        added = 1;
    }
    put_str(" added=");
    put_u32((DWORD)added);
    put_nl();
    dump_il(" ", himl, memdc, 12);
    if (dump_all) {
        dump_il_all("  FULL", himl, memdc);
    }
    ImageList_Destroy(himl);
}

static void probe_ilc_color8_lifecycle(HDC screen, HDC memdc) {
    BYTE *b8 = NULL, *b8b = NULL;
    HBITMAP src8 = make_dib8(screen, 1, &b8, 17, 2);
    HBITMAP src8b = make_dib8(screen, 2, &b8b, 17, 2);
    HBITMAP src24 = make_dib24(screen, RGB(0x66, 0x99, 0x33), RGB(0x12, 0x34, 0x56));
    HBITMAP src24b = make_dib24(screen, RGB(0x20, 0x40, 0x60), RGB(0xAA, 0x55, 0x11));
    HBITMAP m0 = make_mono_fill(4, 4, 0x00);
    HIMAGELIST il, dup;
    int i;

    put_str("=== LIFECYCLE TESTS ===");
    put_nl();

    /* Check source DIBs directly */
    dump_ct("src8_ct", memdc, src8, 4);
    dump_ct("src8b_ct", memdc, src8b, 4);

    /* Test A: ILC_COLOR8, Add(src8) first, then Add(src8b), then expand past initial=1 */
    put_str("--- Test A: Add(src8) then Add(src8b) x3 (expand) ---");
    put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8, 1, 4);
    ImageList_Add(il, src8, NULL);
    dump_il("A.after_add1", il, memdc, 20);
    dump_px("A.px0_after_add1", il, memdc, 0);
    ImageList_Add(il, src8b, NULL);
    dump_il("A.after_add2", il, memdc, 20);
    dump_px("A.px0_after_add2", il, memdc, 0);
    dump_px("A.px1_after_add2", il, memdc, 1);
    ImageList_Add(il, src8b, NULL);
    ImageList_Add(il, src8b, NULL);
    dump_il("A.after_expand", il, memdc, 20);
    dump_px("A.px0_after_expand", il, memdc, 0);
    ImageList_Remove(il, 1);
    dump_il("A.after_remove1", il, memdc, 20);
    ImageList_SetImageCount(il, 12);
    dump_il("A.after_setcount12", il, memdc, 20);
    dup = ImageList_Duplicate(il);
    dump_il("A.duplicate", dup, memdc, 20);
    ImageList_Destroy(dup);
    ImageList_Remove(il, -1);
    ImageList_Add(il, src24, NULL);
    dump_il("A.after_remove_all_add24", il, memdc, 20);
    ImageList_SetIconSize(il, 8, 8);
    dump_il("A.after_seticonsize", il, memdc, 20);
    ImageList_Destroy(il);

    /* Test B: ILC_COLOR8, AddMasked(src8, clr) first */
    put_str("--- Test B: AddMasked(src8) first ---");
    put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8 | ILC_MASK, 1, 4);
    ImageList_AddMasked(il, src8, RGB(0xFE, 0xDC, 0xBA));
    dump_il("B.after_addmasked", il, memdc, 20);
    dump_px("B.px0", il, memdc, 0);
    ImageList_Destroy(il);

    /* Test C: ILC_COLOR8, Add(src24) first, then Add(src8) */
    put_str("--- Test C: Add(src24) first then Add(src8) ---");
    put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src24, NULL);
    dump_il("C.after_add24", il, memdc, 20);
    dump_px("C.px0_24", il, memdc, 0);
    ImageList_Add(il, src8, NULL);
    dump_il("C.after_add8", il, memdc, 20);
    dump_px("C.px1_8", il, memdc, 1);
    ImageList_Destroy(il);

    /* Test D: ILC_COLOR8, Add(src8) first, then Replace(0, src8b) */
    put_str("--- Test D: Add(src8) then Replace(0, src8b) ---");
    put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
    ImageList_Add(il, src8, NULL);
    dump_il("D.after_add8", il, memdc, 20);
    ImageList_Replace(il, 0, src8b, NULL);
    dump_il("D.after_replace8b", il, memdc, 20);
    dump_px("D.px0", il, memdc, 0);
    ImageList_Destroy(il);

    /* Test E: ILC_COLOR8 | ILC_PALETTE, Add(src8) first */
    put_str("--- Test E: ILC_COLOR8|ILC_PALETTE Add(src8) ---");
    put_nl();
    il = ImageList_Create(4, 4, ILC_COLOR8 | ILC_PALETTE, 2, 4);
    dump_il("E.empty", il, memdc, 20);
    if (il) {
        ImageList_Add(il, src8, NULL);
        dump_il("E.after_add8", il, memdc, 20);
        dump_px("E.px0", il, memdc, 0);
        ImageList_Destroy(il);
    }

    /* Test F: ImageList_Draw onto 8-bit DIB with realized custom palette */
    put_str("--- Test F: ImageList_Draw palette check ---");
    put_nl();
    {
        struct { WORD v; WORD n; PALETTEENTRY e[256]; } lp;
        HPALETTE hpal, oldp;
        HBITMAP dst8, olddst;
        HDC dst_dc = CreateCompatibleDC(screen);
        BYTE *db = NULL;
        COLORREF p_got;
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
        dst8 = make_dib8(screen, 1, &db, 0, 0);
        olddst = (HBITMAP)SelectObject(dst_dc, dst8);
        oldp = SelectPalette(dst_dc, hpal, FALSE);
        RealizePalette(dst_dc);

        il = ImageList_Create(4, 4, ILC_COLOR8, 2, 4);
        ImageList_Add(il, src24, NULL);
        ImageList_Draw(il, 0, dst_dc, 0, 0, ILD_NORMAL);
        p_got = GetPixel(dst_dc, 0, 0);
        put_str("F.draw_on_dib8_with_pal px0=");
        put_hex(p_got, 6);
        put_str(" idx0=");
        put_hex(db ? db[0] : 0xFF, 2);
        put_nl();

        /* Also draw onto real screen DC with palette */
        {
            HDC sdc = GetDC(NULL);
            HPALETTE sp = SelectPalette(sdc, hpal, FALSE);
            RealizePalette(sdc);
            ImageList_Draw(il, 0, sdc, 0, 0, ILD_NORMAL);
            put_str("F.draw_on_screen px0=");
            put_hex(GetPixel(sdc, 0, 0), 6);
            put_nl();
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

    /* Test G: ImageList_Copy(ILCF_SWAP) with masks */
    put_str("--- Test G: ImageList_Copy ILCF_SWAP ---");
    put_nl();
    {
        HIMAGELIST a = ImageList_Create(4, 4, ILC_COLOR8 | ILC_MASK, 2, 4);
        HIMAGELIST b = ImageList_Create(4, 4, ILC_COLOR8 | ILC_MASK, 2, 4);
        HBITMAP m1 = make_mono_fill(4, 4, 0xFF);
        ImageList_Add(a, src24, m0);  /* mask 0 (opaque), color 0x339966 */
        ImageList_Add(b, src24b, m1); /* mask 1 (transparent), color 0x604020 */
        dump_px("G.a_before", a, memdc, 0);
        dump_px("G.b_before", b, memdc, 0);
        ImageList_Copy(a, 0, b, 0, ILCF_SWAP);
        dump_px("G.a_after", a, memdc, 0);
        dump_px("G.b_after", b, memdc, 0);
        {
            BITMAPINFO bmi;
            BYTE *db = NULL;
            HBITMAP d24;
            HDC ddc = CreateCompatibleDC(memdc);
            HGDIOBJ old;
            zmem(&bmi, sizeof(bmi));
            bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
            bmi.bmiHeader.biWidth = 4;
            bmi.bmiHeader.biHeight = -4;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 24;
            d24 = CreateDIBSection(memdc, &bmi, DIB_RGB_COLORS, (void **)&db, NULL, 0);
            old = SelectObject(ddc, d24);
            SetTextColor(ddc, RGB(0, 0, 0));
            SetBkColor(ddc, RGB(255, 255, 255));
            ImageList_Draw(a, 0, ddc, 0, 0, ILD_MASK);
            put_str("G.mask_a="); put_hex(GetPixel(ddc, 0, 0), 6);
            ImageList_Draw(b, 0, ddc, 0, 0, ILD_MASK);
            put_str(" mask_b="); put_hex(GetPixel(ddc, 0, 0), 6);
            SelectObject(ddc, old);
            DeleteObject(d24);
            DeleteDC(ddc);
            put_nl();
        }
        DeleteObject(m1);
        ImageList_Destroy(a);
        ImageList_Destroy(b);
    }

    DeleteObject(m0);
    DeleteObject(src24b);
    DeleteObject(src24);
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

    seed24 = make_dib24(screen, RGB(0x66, 0x99, 0x33), RGB(0x12, 0x34, 0x56));

    probe_create_flag("ILC_COLOR",    0x0000, memdc, seed24, 0);
    probe_create_flag("ILC_COLOR4",   0x0004, memdc, seed24, 1);
    probe_create_flag("ILC_COLOR8",   0x0008, memdc, seed24, 1);
    probe_create_flag("ILC_COLOR16",  0x0010, memdc, seed24, 0);
    probe_create_flag("ILC_COLOR24",  0x0018, memdc, seed24, 0);
    probe_create_flag("ILC_COLOR32",  0x0020, memdc, seed24, 0);
    probe_create_flag("ILC_COLORDDB", 0x00FE, memdc, seed24, 0);
    probe_create_flag("INVALID_02",   0x0002, memdc, seed24, 0);
    probe_create_flag("INVALID_06",   0x0006, memdc, seed24, 0);
    probe_create_flag("INVALID_0A",   0x000A, memdc, seed24, 0);
    probe_create_flag("INVALID_0E",   0x000E, memdc, seed24, 0);
    probe_create_flag("INVALID_12",   0x0012, memdc, seed24, 0);
    probe_create_flag("INVALID_16",   0x0016, memdc, seed24, 0);

    probe_ilc_color8_lifecycle(screen, memdc);

    DeleteObject(seed24);
    DeleteDC(memdc);
    ReleaseDC(NULL, screen);

    put_str("done");
    put_nl();
    if (g_file != INVALID_HANDLE_VALUE) CloseHandle(g_file);
    ExitProcess(0);
}

/* DRAW16.EXE: what the other programs here leave out on a 16-bit display:
   GradientFill and AlphaBlend, blits from the window to 1 bit, flood fills,
   raster operations with a colour table, DIB sections as targets, icons,
   text, TransparentBlt from other formats, a GIF that OLE loads, and films
   of 8 and 16 bits by DrawDib and MCI. Runs C:\BITS16.EXE (bits16.c) at its end, if it is there. Logs
   C:\DRAW16.LOG. */
#include <windows.h>
#include <mmsystem.h>
#include <vfw.h>
#include <ole2.h>
#include <olectl.h>
#include <stdio.h>

static FILE *out;
static HWND wnd;
static HDC window, sheet, from;
static HBITMAP bits;
static WORD got[64 * 64];

static struct {
    BITMAPINFOHEADER h;
    DWORD q[256];
} info;

static const DWORD quads[] = {0x808080, 0x3066EA, 0xFFFFFF, 0x040404, 0x070707, 0xC0C0C0,
                              0x123456, 0x84C6FB};
#define QUADS 8

static COLORREF ref(DWORD q)
{
    return RGB(q >> 16 & 255, q >> 8 & 255, q & 255);
}

static void head(int w, int h, int bpp)
{
    memset(&info, 0, sizeof info);
    info.h.biSize = sizeof info.h;
    info.h.biWidth = w;
    info.h.biHeight = h;
    info.h.biPlanes = 1;
    info.h.biBitCount = (WORD)bpp;
}

/* 5:6:5 masks for the 16-bit head. */
static void masks(void)
{
    info.h.biCompression = BI_BITFIELDS;
    info.q[0] = 0xF800;
    info.q[1] = 0x07E0;
    info.q[2] = 0x001F;
}

static HBITMAP section(void **mem)
{
    return CreateDIBSection(window, (BITMAPINFO *)&info, 0, mem, 0, 0);
}

/* A picture of the 8 colours, 8x2 pixels: an 8-bit one has them in its
   table, a deeper one in its pixels, 16 as 5:6:5 or 5:5:5. */
static HBITMAP picture(int bpp, int six)
{
    HBITMAP d;
    BYTE *mem;
    int x, y, row;
    head(8, 2, bpp);
    if (bpp == 16 && six)
        masks();
    if (bpp == 8)
        for (x = 0; x < QUADS; ++x)
            info.q[x] = quads[x];
    d = section((void **)&mem);
    row = (8 * bpp / 8 + 3) & ~3;
    for (y = 0; y < 2; ++y)
        for (x = 0; x < QUADS; ++x) {
            DWORD q = quads[x];
            if (bpp == 8)
                mem[y * row + x] = (BYTE)x;
            else if (bpp == 16)
                ((WORD *)(mem + y * row))[x] =
                    six ? (WORD)((q >> 8 & 0xF800) | (q >> 5 & 0x7E0) | (q >> 3 & 31))
                        : (WORD)((q >> 9 & 0x7C00) | (q >> 6 & 0x3E0) | (q >> 3 & 31));
            else
                memcpy(mem + y * row + x * bpp / 8, &q, bpp / 8);
        }
    return d;
}

/* The pixels of w x h of `dc` at x, y, through a compatible bitmap. */
static void show(const char *what, HDC dc, int x, int y, int w, int h)
{
    HDC to = CreateCompatibleDC(window);
    HBITMAP b = CreateCompatibleBitmap(window, w, h), old = SelectObject(to, b);
    int i;
    BitBlt(to, 0, 0, w, h, dc, x, y, SRCCOPY);
    GdiFlush();
    GetBitmapBits(b, sizeof got, got);
    fprintf(out, "%s:", what);
    for (i = 0; i < w * h; ++i)
        fprintf(out, "%s %04X", i && i % w == 0 ? " |" : "", got[i]);
    fprintf(out, "\n");
    fflush(out);
    DeleteObject(SelectObject(to, old));
    DeleteDC(to);
}

/* 16-bit pixels put on `dc` as they are. */
static void put(HDC dc, int x, int y, int w, int h, const WORD *v)
{
    HDC s = CreateCompatibleDC(window);
    HBITMAP b = CreateCompatibleBitmap(window, w, h), old = SelectObject(s, b);
    SetBitmapBits(b, 2 * w * h, v);
    BitBlt(dc, x, y, w, h, s, 0, 0, SRCCOPY);
    DeleteObject(SelectObject(s, old));
    DeleteDC(s);
}

static void mono(int x, int y, COLORREF back);

typedef BOOL(WINAPI *gradf)(HDC, void *, ULONG, void *, ULONG, ULONG);
typedef BOOL(WINAPI *alphaf)(HDC, int, int, int, int, HDC, int, int, int, int, DWORD);
typedef BOOL(WINAPI *transf)(HDC, int, int, int, int, HDC, int, int, int, int, UINT);

typedef struct {
    LONG x, y;
    WORD r, g, b, a;
} vertex;

static void gradient(gradf f, HDC dc, const char *name, int mode, int x, int y, WORD a, WORD b)
{
    static const char *modes[] = {"", " vertical", " triangle"};
    vertex v[3];
    ULONG r[3] = {0, 1, 2};
    char what[80];
    v[0].x = x;
    v[0].y = y;
    v[1].x = x + 16;
    v[1].y = y + 4;
    v[0].r = v[0].g = v[0].b = a;
    v[1].r = v[1].g = v[1].b = b;
    v[0].a = v[1].a = 0;
    if (mode == 2) {
        /* Its right angle is at the bottom left. */
        v[2] = v[0];
        v[2].y = v[1].y = y + 16;
    }
    PatBlt(dc, 0, 0, 64, 64, BLACKNESS);
    f(dc, v, mode == 2 ? 3 : 2, r, 1, mode);
    sprintf(what, "GradientFill%s %04X to %04X, %s, at %d,%d", modes[mode], a, b, name, x, y);
    show(what, dc, x, mode == 2 ? y + 10 : y, mode == 2 ? 8 : 16, 4);
}

static void alpha(alphaf f, HDC dc, const char *name, int bpp, int six, DWORD blend)
{
    HBITMAP p = picture(bpp, six), old = SelectObject(from, p);
    static const WORD under[] = {0x8410, 0x1234, 0xFFFF, 0x0000, 0x0821, 0xC618, 0x7BEF, 0xF81F};
    char what[80];
    put(dc, 0, 0, 8, 1, under);
    f(dc, 0, 0, 8, 1, from, 0, 0, 8, 1, blend);
    sprintf(what, "AlphaBlend %08lX of %d bits%s, %s", blend, bpp, six ? " 5:6:5" : "", name);
    show(what, dc, 0, 0, 8, 1);
    DeleteObject(SelectObject(from, old));
}

static void transparent(transf f, HDC dc, const char *name, int bpp, int six, DWORD q)
{
    HBITMAP p = picture(bpp, six), old = SelectObject(from, p);
    char what[80];
    static const WORD under[] = {0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001};
    put(dc, 0, 0, 8, 1, under);
    f(dc, 0, 0, 8, 1, from, 0, 0, 8, 1, ref(q));
    sprintf(what, "TransparentBlt %06lX of %d bits%s, %s", q, bpp, six ? " 5:6:5" : "", name);
    show(what, dc, 0, 0, 8, 1);
    DeleteObject(SelectObject(from, old));
}

/* TransparentBlt from 1 and 4 bits: a monochrome bitmap with the DC's text
   and background colours, and sections with a table. */
static void transparent_few(transf f, HDC dc, const char *name)
{
    static const char *whats[] = {"a monochrome bitmap", "a 1-bit section", "a 4-bit section"};
    static const WORD under[] = {0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001};
    static const BYTE one[] = {0x55, 0}, four[] = {0x01, 0x23, 0x45, 0x67};
    static const DWORD keys[] = {0x010203, 0xC0C0C0, 0xFFFFFF, 0x000000};
    int i, k, x, r;
    for (i = 0; i < 12; ++i) {
        HBITMAP p, old;
        DWORD last;
        BYTE *mem;
        char what[80];
        k = i / 4;
        if (k == 0) {
            p = CreateBitmap(8, 1, 1, 1, one);
        } else {
            head(8, 1, k == 1 ? 1 : 4);
            for (x = 0; x < (k == 1 ? 2 : QUADS); ++x)
                info.q[x] = quads[k == 1 ? 5 * x : x];
            p = section((void **)&mem);
            memcpy(mem, k == 1 ? one : four, k == 1 ? 1 : 4);
        }
        old = SelectObject(from, p);
        SetTextColor(from, ref(quads[0]));
        SetBkColor(from, ref(quads[5]));
        put(dc, 0, 0, 8, 1, under);
        SetLastError(7);
        r = f(dc, 0, 0, 8, 1, from, 0, 0, 8, 1, ref(keys[i % 4]));
        last = GetLastError();
        sprintf(what, "TransparentBlt %06lX of %s, %s: %d last %lu", keys[i % 4], whats[k], name, r, last);
        show(what, dc, 0, 0, 8, 1);
        SetTextColor(from, 0);
        SetBkColor(from, 0xFFFFFF);
        DeleteObject(SelectObject(from, old));
    }
}

/* A GIF of the 8 colours, that OleLoadPicture loads and Render draws. */
static void gif(HDC dc, const char *name)
{
    static const BYTE tail[] = {0x2C, 0, 0, 0, 0, 8, 0, 1, 0, 0, 3, 6, 0x08, 0x21, 0x83, 0x54, 0x76, 0x09, 0, 0x3B};
    HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, 13 + 24 + sizeof tail);
    BYTE *p = GlobalLock(g);
    IStream *st = 0;
    IPicture *pic = 0;
    HRESULT hr;
    OLE_HANDLE b = 0;
    OLE_XSIZE_HIMETRIC w = 0;
    OLE_YSIZE_HIMETRIC h = 0;
    BITMAP bm;
    int i;
    memcpy(p, "GIF87a\10\0\1\0\xF2\0\0", 13);
    for (i = 0; i < QUADS; ++i) {
        p[13 + 3 * i] = (BYTE)(quads[i] >> 16);
        p[14 + 3 * i] = (BYTE)(quads[i] >> 8);
        p[15 + 3 * i] = (BYTE)quads[i];
    }
    memcpy(p + 13 + 24, tail, sizeof tail);
    GlobalUnlock(g);
    CreateStreamOnHGlobal(g, TRUE, &st);
    hr = OleLoadPicture(st, 0, FALSE, &IID_IPicture, (void **)&pic);
    fprintf(out, "OleLoadPicture of a GIF %08lX", hr);
    if (pic) {
        memset(&bm, 0, sizeof bm);
        pic->lpVtbl->get_Handle(pic, &b);
        GetObject((HBITMAP)b, sizeof bm, &bm);
        pic->lpVtbl->get_Width(pic, &w);
        pic->lpVtbl->get_Height(pic, &h);
        fprintf(out, ", %ldx%ld of %d bits\n", bm.bmWidth, bm.bmHeight, bm.bmBitsPixel);
        PatBlt(dc, 0, 0, 8, 2, BLACKNESS);
        pic->lpVtbl->Render(pic, dc, 0, 0, 8, 1, 0, h, w, -h, 0);
        show(name, dc, 0, 0, 8, 1);
        pic->lpVtbl->Release(pic);
    } else {
        fprintf(out, "\n");
    }
    st->lpVtbl->Release(st);
}

/* TransparentBlt with the window as the source: a pixel of each green. */
static void transparent_window(transf f, COLORREF c)
{
    WORD v[64];
    int x;
    for (x = 0; x < 64; ++x)
        v[x] = (WORD)(x << 5 | (x > 59 ? 0xF81F : 0));
    put(window, 0, 0, 64, 1, v);
    PatBlt(sheet, 0, 0, 64, 1, WHITENESS);
    for (x = 0; x < 64; ++x)
        v[x] = 1;
    put(sheet, 0, 0, 64, 1, v);
    f(sheet, 0, 0, 64, 1, window, 0, 0, 64, 1, c);
    fprintf(out, "color %06lX, ", c);
    show("TransparentBlt from the window", sheet, 0, 0, 64, 1);
}

static void msimg(void)
{
    HMODULE m = LoadLibrary("MSIMG32.DLL");
    gradf g = (gradf)GetProcAddress(m, "GradientFill");
    alphaf a = (alphaf)GetProcAddress(m, "AlphaBlend");
    transf t = (transf)GetProcAddress(m, "TransparentBlt");
    static const DWORD keys[] = {0xFFFFFF, 0x808080, 0x3066EA, 0x123456};
    int i;
    for (i = 0; i < 2; ++i) {
        HDC dc = i ? sheet : window;
        const char *name = i ? "bitmap" : "window";
        gradient(g, dc, name, 0, 0, 0, 0x8400, 0x8400);
        gradient(g, dc, name, 0, 1, 0, 0x8400, 0x8400);
        gradient(g, dc, name, 0, 0, 1, 0x8400, 0x8400);
        gradient(g, dc, name, 0, 3, 2, 0x8400, 0x8400);
        gradient(g, dc, name, 0, 0, 0, 0x0000, 0xFF00);
        gradient(g, dc, name, 0, 0, 0, 0x3000, 0x5000);
        gradient(g, dc, name, 1, 0, 0, 0x8400, 0x8400);
        gradient(g, dc, name, 1, 0, 0, 0x3000, 0x5000);
        gradient(g, dc, name, 2, 0, 0, 0x8400, 0x8400);
        SetViewportOrgEx(dc, 1, 0, 0);
        fprintf(out, "viewport origin 1,0: ");
        gradient(g, dc, name, 0, 0, 0, 0x8400, 0x8400);
        fprintf(out, "viewport origin 1,0: ");
        gradient(g, dc, name, 2, 0, 0, 0x8400, 0x8400);
        SetViewportOrgEx(dc, 0, 0, 0);
        alpha(a, dc, name, 32, 0, 0x00800000);
        alpha(a, dc, name, 32, 0, 0x00FF0000);
        alpha(a, dc, name, 16, 0, 0x00800000);
        alpha(a, dc, name, 16, 1, 0x00400000);
        alpha(a, dc, name, 8, 0, 0x00800000);
        alpha(a, dc, name, 8, 0, 0x00FF0000);
    }
    SetWindowPos(wnd, HWND_TOPMOST, 41, 42, 0, 0, SWP_NOSIZE);
    UpdateWindow(wnd);
    gradient(g, window, "window at 41,42", 0, 0, 0, 0x8400, 0x8400);
    gradient(g, window, "window at 41,42", 1, 0, 0, 0x8400, 0x8400);
    gradient(g, window, "window at 41,42", 2, 0, 0, 0x8400, 0x8400);
    fprintf(out, "at 41,42, ");
    mono(0, 0, 0xFFFFFF);
    fprintf(out, "at 41,42, ");
    mono(1, 0, 0xFFFFFF);
    SetWindowPos(wnd, HWND_TOPMOST, 40, 40, 0, 0, SWP_NOSIZE);
    UpdateWindow(wnd);
    for (i = 0; i < 4; ++i) {
        transparent(t, window, "window", 8, 0, keys[i]);
        transparent(t, sheet, "bitmap", 8, 0, keys[i]);
        transparent(t, sheet, "bitmap", 16, 0, keys[i]);
        transparent(t, sheet, "bitmap", 16, 1, keys[i]);
        transparent(t, sheet, "bitmap", 24, 0, keys[i]);
        transparent(t, window, "window", 32, 0, keys[i]);
        transparent_window(t, ref(keys[i]));
    }
    transparent_few(t, window, "window");
    transparent_few(t, sheet, "bitmap");
    transparent_window(t, RGB(0, 128, 0));
    transparent_window(t, RGB(0, 132, 0));
}

/* 64 greens from the window at x, y to 1 bit: to a monochrome bitmap, and
   to a 1-bit section of black and white. */
static void mono(int x, int y, COLORREF back)
{
    WORD v[64];
    HDC dc = CreateCompatibleDC(window);
    HBITMAP b, old;
    BYTE *mem, *p;
    int i, k;
    for (i = 0; i < 64; ++i)
        v[i] = (WORD)(i << 5 | (i & 1 ? 0x0800 : 0));
    for (k = 0; k < 3; ++k) {
        HDC src = k == 2 ? sheet : window;
        BYTE plain[8];
        put(src, 0, 0, 64, 64, got);
        PatBlt(src, 0, 0, 64, 64, BLACKNESS);
        put(src, x, y, 64 - x, 1, v);
        SetBkColor(src, back);
        if (k == 0) {
            b = CreateBitmap(64, 1, 1, 1, 0);
        } else {
            head(64, 1, 1);
            info.q[1] = 0xFFFFFF;
            b = section((void **)&mem);
        }
        old = SelectObject(dc, b);
        BitBlt(dc, 0, 0, 64 - x, 1, src, x, y, SRCCOPY);
        GdiFlush();
        if (k == 0) {
            GetBitmapBits(b, 8, plain);
            p = plain;
        } else {
            p = mem;
        }
        fprintf(out, "%s at %d,%d to a 1-bit %s, background %06lX:", k == 2 ? "bitmap" : "window", x, y,
                k ? "section" : "bitmap", back);
        for (i = 0; i < 8; ++i)
            fprintf(out, " %02X", p[i]);
        fprintf(out, "\n");
        SetBkColor(src, 0xFFFFFF);
        DeleteObject(SelectObject(dc, old));
    }
    DeleteDC(dc);
}

/* A box outlined in `q` by a pen, a table's colour or 24-bit pixels, and
   filled out to it or, for a surface fill, filled over. */
static void flood(HDC dc, const char *name, DWORD q)
{
    static const char *hows[] = {"pen", "8-bit", "24-bit"};
    int how, type;
    HBRUSH red = CreateSolidBrush(RGB(255, 0, 0)), was;
    for (how = 0; how < 3; ++how)
        for (type = 0; type < 2; ++type) {
            BYTE px[64 * 3];
            int x, r;
            PatBlt(dc, 0, 0, 24, 24, WHITENESS);
            head(16, 1, how == 1 ? 8 : 24);
            memset(px, 0, sizeof px);
            info.q[0] = q;
            if (how == 2)
                for (x = 0; x < 16; ++x)
                    memcpy(px + 3 * x, &q, 3);
            if (how == 0) {
                HPEN p = CreatePen(PS_SOLID, 1, ref(q)), old = SelectObject(dc, p);
                HBRUSH ob = SelectObject(dc, GetStockObject(NULL_BRUSH));
                Rectangle(dc, 2, 2, 18, 18);
                SelectObject(dc, ob);
                DeleteObject(SelectObject(dc, old));
            } else {
                StretchDIBits(dc, 2, 2, 16, 1, 0, 0, 16, 1, px, (BITMAPINFO *)&info, 0, SRCCOPY);
                StretchDIBits(dc, 2, 17, 16, 1, 0, 0, 16, 1, px, (BITMAPINFO *)&info, 0, SRCCOPY);
                StretchDIBits(dc, 2, 2, 1, 16, 0, 0, 1, 1, px, (BITMAPINFO *)&info, 0, SRCCOPY);
                StretchDIBits(dc, 17, 2, 1, 16, 0, 0, 1, 1, px, (BITMAPINFO *)&info, 0, SRCCOPY);
            }
            was = SelectObject(dc, red);
            r = ExtFloodFill(dc, type ? 2 : 8, type ? 2 : 8, ref(q), type);
            SelectObject(dc, was);
            fprintf(out, "ExtFloodFill type %d of %06lX by %s, %s: %d inside %06lX edge %06lX outside %06lX\n",
                    type, q, hows[how], name, r, GetPixel(dc, 9, 9), GetPixel(dc, 2, 2),
                    GetPixel(dc, 0, 0));
        }
    DeleteObject(red);
}

static void rops(HDC dc, const char *name)
{
    static const DWORD ops[] = {SRCINVERT, NOTSRCCOPY, SRCAND, SRCPAINT, SRCERASE, NOTSRCERASE};
    static const int depths[] = {8, 24, 16};
    static const WORD under[] = {0x8410, 0x1234, 0xFFFF, 0x0000, 0x0821, 0xC618, 0x7BEF, 0xF81F};
    int d, o;
    for (d = 0; d < 3; ++d)
        for (o = 0; o < 6; ++o) {
            HBITMAP p = picture(depths[d], 0), old = SelectObject(from, p);
            char what[80];
            WORD two[16];
            memcpy(two, under, 16);
            memcpy(two + 8, under, 16);
            put(dc, 0, 0, 8, 2, two);
            BitBlt(dc, 0, 0, 8, 2, from, 0, 0, ops[o]);
            sprintf(what, "BitBlt %08lX of %d bits, %s", ops[o], depths[d], name);
            show(what, dc, 0, 0, 8, 1);
            DeleteObject(SelectObject(from, old));
        }
}

/* Every source into sections of 5:5:5, 5:6:5 and 32 bits, and the colours
   back from them. */
static void sections(void)
{
    static const int depths[] = {8, 16, 16, 24, 32};
    static const char *names[] = {"5:5:5", "5:6:5", "32 bits"};
    HDC dc = CreateCompatibleDC(window);
    int t, s, i;
    for (t = 0; t < 3; ++t) {
        HBITMAP b, old;
        BYTE *mem;
        head(8, 2, t == 2 ? 32 : 16);
        if (t == 1)
            masks();
        b = section((void **)&mem);
        old = SelectObject(dc, b);
        for (s = 0; s < 5; ++s) {
            HBITMAP p = picture(depths[s], s == 2), was;
            DIBSECTION ds;
            int k;
            for (k = 0; k < 2; ++k) {
                memset(mem, 0, t == 2 ? 64 : 32);
                if (k) {
                    GetObject(p, sizeof ds, &ds);
                    SelectObject(dc, old);
                    SetDIBits(window, b, 0, 2, ds.dsBm.bmBits, (BITMAPINFO *)&info, 0);
                    SelectObject(dc, b);
                } else {
                    was = SelectObject(from, p);
                    BitBlt(dc, 0, 0, 8, 2, from, 0, 0, SRCCOPY);
                    SelectObject(from, was);
                }
                GdiFlush();
                fprintf(out, "%s of %d bits%s into a section of %s:", k ? "SetDIBits" : "BitBlt",
                        depths[s], s == 2 ? " 5:6:5" : "", names[t]);
                for (i = 0; i < 8; ++i)
                    fprintf(out, t == 2 ? " %08lX" : " %04lX",
                            t == 2 ? ((DWORD *)mem)[i] : ((WORD *)mem)[i]);
                fprintf(out, "\n");
            }
            DeleteObject(p);
        }
        fprintf(out, "section of %s, SetPixel and GetNearestColor:", names[t]);
        for (i = 0; i < QUADS; ++i) {
            fprintf(out, " %06lX", SetPixel(dc, i, 0, ref(quads[i])));
            fprintf(out, " %06lX", GetNearestColor(dc, ref(quads[i])));
        }
        fprintf(out, "\n");
        DeleteObject(SelectObject(dc, old));
    }
    DeleteDC(dc);
}

/* Patterns of 16-bit bits on 32-bit pixels. */
static void patterns(void)
{
    HDC dc = CreateCompatibleDC(window);
    HBITMAP b, old;
    DWORD *mem;
    int six, x, y;
    for (six = 0; six < 2; ++six) {
        HBITMAP d;
        HBRUSH br, was;
        WORD *v;
        head(8, 8, 16);
        if (six)
            masks();
        d = section((void **)&v);
        for (y = 0; y < 8; ++y)
            for (x = 0; x < 8; ++x)
                v[8 * y + x] = (WORD)(x == 0 ? (six ? 0xFFFF : 0x7FFF) : x * 0x0421 + (x & 1 ? 0x4210 : 0));
        br = CreatePatternBrush(d);
        head(8, 8, 32);
        b = section((void **)&mem);
        old = SelectObject(dc, b);
        was = SelectObject(dc, br);
        PatBlt(dc, 0, 0, 8, 8, PATCOPY);
        SelectObject(dc, was);
        GdiFlush();
        fprintf(out, "pattern of %s on 32 bits:", six ? "5:6:5" : "5:5:5");
        for (x = 0; x < 8; ++x)
            fprintf(out, " %04X=%08lX", v[x], mem[x]);
        fprintf(out, "\n");
        DeleteObject(br);
        DeleteObject(d);
        DeleteObject(SelectObject(dc, old));
    }
    DeleteDC(dc);
}

/* An icon of 32x32 whose columns have the 8 colours, from bits as a
   resource has them. */
static void icons(HDC dc, const char *name)
{
    static const int depths[] = {8, 16, 24, 32};
    static BYTE res[40 + 1024 + 32 * 32 * 4 + 128];
    int d, x, y;
    for (d = 0; d < 4; ++d) {
        int bpp = depths[d], row = 32 * bpp / 8, table = bpp == 8 ? 1024 : 0;
        BITMAPINFOHEADER *h = (BITMAPINFOHEADER *)res;
        HICON icon;
        char what[60];
        memset(res, 0, sizeof res);
        h->biSize = 40;
        h->biWidth = 32;
        h->biHeight = 64;
        h->biPlanes = 1;
        h->biBitCount = (WORD)bpp;
        if (table)
            for (x = 0; x < QUADS; ++x)
                ((DWORD *)(res + 40))[x] = quads[x];
        for (y = 0; y < 32; ++y)
            for (x = 0; x < 32; ++x) {
                DWORD q = quads[x & 7];
                BYTE *p = res + 40 + table + y * row + x * bpp / 8;
                if (bpp == 8)
                    *p = (BYTE)(x & 7);
                else if (bpp == 16)
                    *(WORD *)p = (WORD)((q >> 9 & 0x7C00) | (q >> 6 & 0x3E0) | (q >> 3 & 31));
                else
                    memcpy(p, &q, bpp / 8);
            }
        icon = CreateIconFromResourceEx(res, 40 + table + 32 * row + 128, TRUE, 0x30000, 32, 32, 0);
        PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
        DrawIconEx(dc, 0, 0, icon, 32, 32, 0, 0, DI_NORMAL);
        sprintf(what, "icon of %d bits%s, %s", bpp, icon ? "" : " (none)", name);
        show(what, dc, 0, 4, 8, 1);
        DestroyIcon(icon);
    }
}

/* The colours that a letter's pixels have. */
static void text(HDC dc, const char *name)
{
    HFONT f = CreateFont(40, 0, 0, 0, FW_BOLD, 0, 0, 0, ANSI_CHARSET, 0, 0, NONANTIALIASED_QUALITY, 0, "Arial");
    HFONT was = SelectObject(dc, f);
    int i, x, y;
    for (i = 0; i < QUADS; ++i) {
        HDC to = CreateCompatibleDC(window);
        HBITMAP b = CreateCompatibleBitmap(window, 40, 40), old = SelectObject(to, b);
        PatBlt(dc, 0, 0, 64, 64, BLACKNESS);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, ref(quads[i]));
        TextOut(dc, 0, 0, "H", 1);
        SetBkMode(dc, OPAQUE);
        BitBlt(to, 0, 0, 40, 40, dc, 0, 0, SRCCOPY);
        GdiFlush();
        GetBitmapBits(b, sizeof got, got);
        fprintf(out, "text %06lX, %s:", quads[i], name);
        x = 0;
        for (y = 0; y < 1600; ++y)
            if (got[y] != x) {
                fprintf(out, " %04X", got[y]);
                x = got[y];
                if (x)
                    break;
            }
        fprintf(out, "\n");
        DeleteObject(SelectObject(to, old));
        DeleteDC(to);
    }
    SetTextColor(dc, 0);
    DeleteObject(SelectObject(dc, was));
}

/* The 16-bit pixels of a compatible bitmap by GetDIBits. */
static void back(void)
{
    static const WORD v[] = {0x8410, 0x1234, 0xFFFF, 0x0821, 0xFFDF, 0xC618, 0x7BEF, 0x0020};
    HBITMAP b = CreateCompatibleBitmap(window, 8, 1);
    BYTE px[64];
    int i, k;
    SetBitmapBits(b, 16, v);
    for (k = 0; k < 4; ++k) {
        static const int bpp[] = {24, 16, 16, 32};
        head(8, 1, bpp[k]);
        if (k == 2)
            masks();
        memset(px, 0, sizeof px);
        GetDIBits(window, b, 0, 1, px, (BITMAPINFO *)&info, 0);
        fprintf(out, "GetDIBits at %d bits%s:", bpp[k], k == 2 ? " 5:6:5" : "");
        for (i = 0; i < 8; ++i) {
            DWORD q = 0;
            memcpy(&q, px + i * bpp[k] / 8, bpp[k] / 8);
            fprintf(out, " %04X=%0*lX", v[i], bpp[k] / 4, q);
        }
        fprintf(out, "\n");
    }
    DeleteObject(b);
}

/* A frame of 64x64 pixels, the 8 colours in columns that start at `first`:
   its size. */
static int frame(BYTE *px, int kind, int first)
{
    int x, y, n = 0;
    for (y = 0; y < 64; ++y) {
        for (x = 0; x < 64; ++x) {
            DWORD q = quads[(x + first) & 7];
            if (kind == 2) {
                *(WORD *)(px + n) = (WORD)((q >> 9 & 0x7C00) | (q >> 6 & 0x3E0) | (q >> 3 & 31));
                n += 2;
            } else {
                if (kind == 1)
                    px[n++] = 1;
                px[n++] = (BYTE)((x + first) & 7);
            }
        }
        if (kind == 1) {
            px[n++] = 0;
            px[n++] = y == 63;
        }
    }
    return n;
}

/* A picture of 8 bits, RLE8 or 16 bits by DrawDibDraw, and frames of an
   AVI file that MCI draws and plays, each of other colours. */
static void video(int kind)
{
    static const char *kinds[] = {"8 bits", "RLE8", "16 bits"};
    static BYTE px[64 * 64 * 2 + 256];
    static HMODULE v, a;
    int x, y, r, size;
    HANDLE h;
    char what[120], answer[80];
    typedef HANDLE(WINAPI * openf)(void);
    typedef BOOL(WINAPI * drawf)(HANDLE, HDC, int, int, int, int, void *, void *, int, int, int, int, UINT);
    typedef HRESULT(WINAPI * fopenf)(PAVIFILE *, LPCSTR, UINT, CLSID *);
    typedef HRESULT(WINAPI * streamf)(PAVIFILE, PAVISTREAM *, AVISTREAMINFO *);
    typedef HRESULT(WINAPI * formatf)(PAVISTREAM, LONG, void *, LONG);
    typedef HRESULT(WINAPI * writef)(PAVISTREAM, LONG, LONG, void *, LONG, DWORD, LONG *, LONG *);
    typedef ULONG(WINAPI * freef)(void *);
    AVISTREAMINFO si;
    PAVIFILE file = 0;
    PAVISTREAM stream = 0;
    if (!v) {
        v = LoadLibrary("MSVFW32.DLL");
        a = LoadLibrary("AVIFIL32.DLL");
        ((void(WINAPI *)(void))GetProcAddress(a, "AVIFileInit"))();
    }
    head(64, 64, kind == 2 ? 16 : 8);
    size = frame(px, kind, 0);
    info.h.biSizeImage = size;
    if (kind == 1)
        info.h.biCompression = BI_RLE8;
    if (kind != 2) {
        info.h.biClrUsed = 256;
        for (x = 0; x < QUADS; ++x)
            info.q[x] = quads[x];
    }
    h = ((openf)GetProcAddress(v, "DrawDibOpen"))();
    for (y = kind == 1 ? 64 : 1; y < 65; y = y == 1 ? 64 : 65) {
        PatBlt(window, 0, 0, 64, 64, BLACKNESS);
        r = ((drawf)GetProcAddress(v, "DrawDibDraw"))(h, window, 0, 0, 64, y, &info, px, 0, 0, 64, y, 0);
        sprintf(what, "DrawDibDraw of %s, height %d: %d", kinds[kind], y, r);
        show(what, window, 0, 0, 8, 1);
    }
    DeleteFile("C:\\DRAW16.AVI");
    r = ((fopenf)GetProcAddress(a, "AVIFileOpenA"))(&file, "C:\\DRAW16.AVI", OF_CREATE | OF_WRITE, 0);
    memset(&si, 0, sizeof si);
    si.fccType = streamtypeVIDEO;
    si.fccHandler = kind == 1 ? mmioFOURCC('M', 'R', 'L', 'E') : 0;
    si.dwScale = 1;
    si.dwRate = 2;
    si.dwSuggestedBufferSize = sizeof px;
    SetRect(&si.rcFrame, 0, 0, 64, 64);
    ((streamf)GetProcAddress(a, "AVIFileCreateStreamA"))(file, &stream, &si);
    ((formatf)GetProcAddress(a, "AVIStreamSetFormat"))(stream, 0, &info, kind == 2 ? 40 : sizeof info);
    for (x = 0; x < 8; ++x) {
        size = frame(px, kind, x);
        ((writef)GetProcAddress(a, "AVIStreamWrite"))(stream, x, 1, px, size, AVIIF_KEYFRAME, 0, 0);
    }
    ((freef)GetProcAddress(a, "AVIStreamRelease"))(stream);
    ((freef)GetProcAddress(a, "AVIFileRelease"))(file);
    fprintf(out, "AVI file of %s %08X\n", kinds[kind], r);
    for (y = 0; y < 2; ++y) {
        const char *type = y ? "MPEGVideo" : "avivideo";
        HDC s;
        sprintf(what, "open C:\\DRAW16.AVI type %s alias a parent %u style child", type, (unsigned)wnd);
        r = mciSendString(what, answer, 80, 0);
        fprintf(out, "%s: open %d", type, r);
        PatBlt(window, 0, 0, 64, 64, BLACKNESS);
        sprintf(what, "update a hdc %u wait", (unsigned)window);
        r = mciSendString(what, answer, 80, 0);
        fprintf(out, " update %d\n", r);
        sprintf(what, "%s's frame of %s", type, kinds[kind]);
        show(what, window, 0, 0, 8, 1);
        PatBlt(window, 0, 0, 64, 64, BLACKNESS);
        mciSendString("window a state show", 0, 0, 0);
        for (x = 0; x < 2; ++x) {
            mciSendString(x ? "put a destination at 0 0 48 64" : "put a destination at 0 0 64 64", 0, 0, 0);
            r = mciSendString(x ? "play a from 2 to 5 wait" : "play a from 0 to 3 wait", answer, 80, 0);
            sprintf(what, "%s's frame of %s played%s: %d", type, kinds[kind], x ? " at 48x64" : "", r);
            s = GetDC(0);
            show(what, s, 40, 40, 16, 1);
            ReleaseDC(0, s);
        }
        mciSendString("close a", 0, 0, 0);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show_)
{
    DEVMODE dm;
    WNDCLASS wc;
    MSG m;
    int i;
    FILE *f;
    char line[200];
    out = fopen("C:\\DRAW16.LOG", "w");
    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmBitsPerPel = 16;
    dm.dmPelsWidth = 640;
    dm.dmPelsHeight = 480;
    dm.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    fprintf(out, "mode %ld\n", ChangeDisplaySettings(&dm, 0));
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = DefWindowProc;
    wc.style = CS_OWNDC;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "Draw16";
    RegisterClass(&wc);
    wnd = CreateWindowEx(WS_EX_TOPMOST, "Draw16", "", WS_POPUP | WS_VISIBLE, 40, 40, 64, 64, 0, 0, inst, 0);
    UpdateWindow(wnd);
    SetCursorPos(400, 400);
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    window = GetDC(wnd);
    fprintf(out, "%d bits\n", GetDeviceCaps(window, BITSPIXEL));
    sheet = CreateCompatibleDC(window);
    from = CreateCompatibleDC(window);
    bits = CreateCompatibleBitmap(window, 64, 64);
    SelectObject(sheet, bits);
    msimg();
    mono(0, 0, 0xFFFFFF);
    mono(1, 0, 0xFFFFFF);
    mono(0, 1, 0xFFFFFF);
    mono(0, 0, RGB(0, 128, 0));
    for (i = 0; i < 3; ++i) {
        flood(window, "window", quads[i]);
        flood(sheet, "bitmap", quads[i]);
    }
    rops(window, "window");
    rops(sheet, "bitmap");
    sections();
    patterns();
    icons(window, "window");
    icons(sheet, "bitmap");
    text(window, "window");
    text(sheet, "bitmap");
    back();
    OleInitialize(0);
    gif(window, "the GIF, window");
    gif(sheet, "the GIF, bitmap");
    for (i = 0; i < 3; ++i)
        video(i);
    fflush(out);
    DeleteFile("C:\\BITS16.LOG");
    if (WinExec("C:\\BITS16.EXE", SW_SHOW) > 31)
        for (i = 0; i < 50; ++i) {
            Sleep(200);
            while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
                DispatchMessage(&m);
        }
    f = fopen("C:\\BITS16.LOG", "r");
    while (f && fgets(line, sizeof line, f))
        fprintf(out, "Win16 %s", line);
    if (f)
        fclose(f);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

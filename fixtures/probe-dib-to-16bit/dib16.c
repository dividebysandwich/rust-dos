/* DIB16.EXE: the 16-bit pixels that GDI makes of the colours of an 8-bit
   and a 24-bit bitmap, on a DirectDraw surface's DC and on a bitmap
   compatible with the screen. Logs C:\DIB16.LOG. */
#include <windows.h>
#include <ddraw.h>
#include <stdio.h>
#include <string.h>

static FILE *out;

/* A 256x4 bitmap file: grays, then reds, greens and blues of 0 to 255. */
static void make(const char *name, int bits)
{
    BITMAPFILEHEADER f = {0};
    BITMAPINFOHEADER h = {0};
    FILE *o = fopen(name, "wb");
    int x, y, colours = bits == 8 ? 256 : 0;
    h.biSize = sizeof h;
    h.biWidth = 256;
    h.biHeight = 4;
    h.biPlanes = 1;
    h.biBitCount = (WORD)bits;
    f.bfType = 0x4D42;
    f.bfOffBits = sizeof f + sizeof h + 4 * colours;
    f.bfSize = f.bfOffBits + 256 * 4 * bits / 8;
    fwrite(&f, sizeof f, 1, o);
    fwrite(&h, sizeof h, 1, o);
    for (x = 0; x < colours; ++x) {
        BYTE q[4];
        q[0] = q[1] = q[2] = (BYTE)x;
        q[3] = 0;
        fwrite(q, 4, 1, o);
    }
    for (y = 3; y >= 0; --y)
        for (x = 0; x < 256; ++x) {
            BYTE p[3];
            p[0] = (BYTE)(y == 0 || y == 3 ? x : 0);
            p[1] = (BYTE)(y == 0 || y == 2 ? x : 0);
            p[2] = (BYTE)(y == 0 || y == 1 ? x : 0);
            if (bits == 8)
                p[0] = (BYTE)x;
            fwrite(p, bits / 8, 1, o);
        }
    fclose(o);
}

/* A line of 256 pixels, in full the first time only. */
static void row(const char *what, const WORD *p)
{
    static WORD kept[64][256];
    static char names[64][60];
    static int count;
    int x;
    for (x = 0; x < count; ++x)
        if (!memcmp(kept[x], p, 512)) {
            fprintf(out, "%s: as %s\n", what, names[x]);
            return;
        }
    if (count < 64) {
        memcpy(kept[count], p, 512);
        strcpy(names[count++], what);
    }
    fprintf(out, "%s\n", what);
    for (x = 0; x < 256; ++x)
        fprintf(out, "%04X%s", p[x], x % 16 == 15 ? "\n" : " ");
}

static void copy(HDC to, HDC from, int how)
{
    if (how)
        BitBlt(to, 0, 0, 256, 4, from, 0, 0, SRCCOPY);
    else
        StretchBlt(to, 0, 0, 256, 4, from, 0, 0, 256, 4, SRCCOPY);
}

/* The colour of entry x in the second part, as 0x00RRGGBB. */
static DWORD colour(int x)
{
    return (DWORD)((x * 37 + 11) & 255) << 16 | ((x * 73 + 29) & 255) << 8 | ((x * 151 + 83) & 255);
}

static struct {
    BITMAPINFOHEADER h;
    DWORD q[256];
} info;

static WORD got[1024];

/* A line of the 256 pixels that `to`'s bitmap has now, which it clears. */
static void result(HBITMAP b, HDC to, const char *what)
{
    GdiFlush();
    GetBitmapBits(b, 512, got);
    row(what, got);
    PatBlt(to, 0, 0, 512, 1, WHITENESS);
}

/* Each call that takes a colour table's pixels, into a bitmap compatible
   with the screen. Pixel x is of colour(x): at 4 and 1 bits a pixel, the
   calls run for each 16 or 2 of them. */
static void calls(int bits)
{
    HDC screen = GetDC(0), to = CreateCompatibleDC(screen), from = CreateCompatibleDC(screen);
    HBITMAP b = CreateCompatibleBitmap(screen, 512, 1), old = SelectObject(to, b);
    int n = 1 << bits, at, x, call;
    static const char *names[] = {"BitBlt", "StretchBlt x2", "SetDIBitsToDevice", "StretchDIBits",
                                  "StretchDIBits x2", "SetDIBits", "CreateDIBitmap"};
    PatBlt(to, 0, 0, 512, 1, WHITENESS);
    for (call = 0; call < 7; ++call) {
        char what[100];
        static WORD line[512];
        for (at = 0; at < 256; at += n) {
            static BYTE px[256];
            void *mem;
            HBITMAP d, was;
            memset(&info.h, 0, sizeof info.h);
            info.h.biSize = sizeof info.h;
            info.h.biWidth = n < 32 ? 32 : n;
            info.h.biHeight = 1;
            info.h.biPlanes = 1;
            info.h.biBitCount = (WORD)bits;
            memset(px, 0, sizeof px);
            for (x = 0; x < n; ++x) {
                info.q[x] = colour(at + x);
                px[x * bits / 8] |= (BYTE)(x << (8 - bits - x * bits % 8));
            }
            d = CreateDIBSection(screen, (BITMAPINFO *)&info, DIB_RGB_COLORS, &mem, 0, 0);
            memcpy(mem, px, bits == 8 ? 256 : 16);
            was = SelectObject(from, d);
            PatBlt(to, 0, 0, 512, 1, WHITENESS);
            switch (call) {
            case 0: BitBlt(to, 0, 0, n, 1, from, 0, 0, SRCCOPY); break;
            case 1: StretchBlt(to, 0, 0, 2 * n, 1, from, 0, 0, n, 1, SRCCOPY); break;
            case 2:
                SetDIBitsToDevice(to, 0, 0, n, 1, 0, 0, 0, 1, px, (BITMAPINFO *)&info, 0);
                break;
            case 3:
                StretchDIBits(to, 0, 0, n, 1, 0, 0, n, 1, px, (BITMAPINFO *)&info, 0, SRCCOPY);
                break;
            case 4:
                StretchDIBits(to, 0, 0, 2 * n, 1, 0, 0, n, 1, px, (BITMAPINFO *)&info, 0, SRCCOPY);
                break;
            case 5: {
                HBITMAP c = CreateCompatibleBitmap(screen, info.h.biWidth, 1);
                SetDIBits(screen, c, 0, 1, px, (BITMAPINFO *)&info, 0);
                SelectObject(from, c);
                BitBlt(to, 0, 0, n, 1, from, 0, 0, SRCCOPY);
                SelectObject(from, d);
                DeleteObject(c);
                break;
            }
            case 6: {
                HBITMAP c = CreateDIBitmap(screen, &info.h, CBM_INIT, px, (BITMAPINFO *)&info, 0);
                SelectObject(from, c);
                BitBlt(to, 0, 0, n, 1, from, 0, 0, SRCCOPY);
                SelectObject(from, d);
                DeleteObject(c);
                break;
            }
            }
            GdiFlush();
            GetBitmapBits(b, 1024, got);
            for (x = 0; x < n; ++x)
                line[at + x] = got[call == 1 || call == 4 ? 2 * x : x];
            SelectObject(from, was);
            DeleteObject(d);
        }
        sprintf(what, "%d bits, %s", bits, names[call]);
        row(what, line);
    }
    SelectObject(to, old);
    DeleteObject(b);
    DeleteDC(from);
    DeleteDC(to);
    ReleaseDC(0, screen);
}

/* The same colours given as COLORREFs. */
static void plain(void)
{
    HDC screen = GetDC(0), to = CreateCompatibleDC(screen);
    HBITMAP b = CreateCompatibleBitmap(screen, 512, 1), old = SelectObject(to, b);
    int x;
    PatBlt(to, 0, 0, 512, 1, WHITENESS);
    for (x = 0; x < 256; ++x) {
        DWORD c = colour(x);
        SetPixel(to, x, 0, RGB(c >> 16, c >> 8, c));
    }
    result(b, to, "SetPixel");
    for (x = 0; x < 256; ++x) {
        DWORD c = colour(x);
        HBRUSH h = CreateSolidBrush(RGB(c >> 16, c >> 8, c));
        RECT r;
        SetRect(&r, x, 0, x + 1, 1);
        FillRect(to, &r, h);
        DeleteObject(h);
    }
    result(b, to, "solid brush");
    SelectObject(to, old);
    DeleteObject(b);
    DeleteDC(to);
    ReleaseDC(0, screen);
}

static void line32(const char *what, const DWORD *p, int n)
{
    static DWORD last[256];
    int x;
    if (n == 256 && !memcmp(last, p, sizeof last)) {
        fprintf(out, "%s: as the one above\n", what);
        return;
    }
    if (n == 256)
        memcpy(last, p, sizeof last);
    fprintf(out, "%s\n", what);
    for (x = 0; x < n; ++x)
        fprintf(out, "%06lX%s", p[x] & 0xFFFFFF, x % 8 == 7 ? "\n" : " ");
}

/* What the display's pixels read back as: each value of a channel alone,
   then 128 mixed values. */
static void back(int green_bits)
{
    HDC screen = GetDC(0), from = CreateCompatibleDC(screen), to = CreateCompatibleDC(screen);
    HBITMAP b = CreateCompatibleBitmap(screen, 256, 1), d;
    static WORD v[256];
    static DWORD read[256];
    void *mem;
    int x, n = 0, greens = 1 << green_bits;
    for (x = 0; x < 32; ++x)
        v[n++] = (WORD)(x << (5 + green_bits));
    for (x = 0; x < greens; ++x)
        v[n++] = (WORD)(x << 5);
    for (x = 0; x < 32; ++x)
        v[n++] = (WORD)x;
    for (x = 0; n < 256; ++x)
        v[n++] = (WORD)((x * 40503u + 12345u) & (green_bits == 6 ? 0xFFFF : 0x7FFF));
    SetBitmapBits(b, 512, v);
    SelectObject(from, b);
    row("pixels read back", v);
    for (x = 0; x < 256; ++x)
        read[x] = GetPixel(from, x, 0);
    line32("GetPixel (BGR)", read, 256);
    for (x = 0; x < 256; ++x)
        SetPixel(from, x, 0, read[x]);
    GetBitmapBits(b, 512, got);
    row("GetPixel, then SetPixel", got);
    SetBitmapBits(b, 512, v);
    memset(&info.h, 0, sizeof info.h);
    info.h.biSize = sizeof info.h;
    info.h.biWidth = 256;
    info.h.biHeight = 1;
    info.h.biPlanes = 1;
    info.h.biBitCount = 32;
    d = CreateDIBSection(screen, (BITMAPINFO *)&info, DIB_RGB_COLORS, &mem, 0, 0);
    SelectObject(to, d);
    BitBlt(to, 0, 0, 256, 1, from, 0, 0, SRCCOPY);
    GdiFlush();
    line32("BitBlt to 32 bits (RGB)", mem, 256);
    DeleteDC(from);
    from = CreateCompatibleDC(screen);
    memset(read, 0, sizeof read);
    GetDIBits(from, b, 0, 1, read, (BITMAPINFO *)&info, DIB_RGB_COLORS);
    line32("GetDIBits at 32 bits (RGB)", read, 256);
    DeleteDC(from);
    DeleteDC(to);
    DeleteObject(d);
    DeleteObject(b);
    ReleaseDC(0, screen);
}

/* colour(x) as a pen, as a text's background, and as both colours of a
   1-bit bitmap's blit. */
static void more(void)
{
    HDC screen = GetDC(0), to = CreateCompatibleDC(screen), from = CreateCompatibleDC(screen);
    HBITMAP b = CreateCompatibleBitmap(screen, 512, 1), m = CreateBitmap(2, 1, 1, 1, 0);
    static DWORD read[256];
    int x;
    SelectObject(to, b);
    SelectObject(from, m);
    PatBlt(from, 0, 0, 1, 1, BLACKNESS);
    PatBlt(from, 1, 0, 1, 1, WHITENESS);
    PatBlt(to, 0, 0, 512, 1, WHITENESS);
#define C(x) RGB(colour(x) >> 16, colour(x) >> 8, colour(x))
    for (x = 0; x < 256; ++x) {
        HPEN p = CreatePen(PS_SOLID, 1, C(x)), was = SelectObject(to, p);
        MoveToEx(to, x, 0, 0);
        LineTo(to, x + 1, 0);
        DeleteObject(SelectObject(to, was));
    }
    result(b, to, "pen");
    for (x = 0; x < 256; ++x) {
        RECT r;
        SetRect(&r, x, 0, x + 1, 1);
        SetBkColor(to, C(x));
        ExtTextOut(to, 0, 0, ETO_OPAQUE, &r, "", 0, 0);
    }
    result(b, to, "text background");
    for (x = 0; x < 256; x += 2) {
        SetTextColor(to, C(x));
        SetBkColor(to, C(x + 1));
        BitBlt(to, x, 0, 2, 1, from, 0, 0, SRCCOPY);
    }
    result(b, to, "1-bit bitmap's blit");
    for (x = 0; x < 256; ++x)
        read[x] = GetNearestColor(to, C(x));
    line32("GetNearestColor (BGR)", read, 256);
    for (x = 0; x < 256; ++x)
        read[x] = SetPixel(to, x, 0, C(x));
    line32("SetPixel's result (BGR)", read, 256);
    DeleteDC(from);
    DeleteDC(to);
    DeleteObject(m);
    DeleteObject(b);
    ReleaseDC(0, screen);
}

/* Bits of 5:5:5, 5:6:5, 24 and 32 bits a pixel into a bitmap of the
   display's, and into sections of 5:5:5 and 5:6:5 by the calls that take
   a colour table's bits or a COLORREF. */
static void formats(void)
{
    static struct {
        BITMAPINFOHEADER h;
        DWORD m[3];
    } i;
    static WORD v[256];
    static BYTE deep[1024];
    static const char *names[] = {"5:5:5", "5:6:5", "24 bits", "32 bits"};
    HDC screen = GetDC(0), to = CreateCompatibleDC(screen), from = CreateCompatibleDC(screen);
    HBITMAP b = CreateCompatibleBitmap(screen, 256, 1);
    int k, x;
    char what[100];
    SelectObject(to, b);
    for (x = 0; x < 256; ++x)
        v[x] = (WORD)(x < 32 ? x << 5 : x < 96 ? (x - 32) << 5 : x * 40503u + 12345u);
    row("16-bit pixels", v);
    for (k = 0; k < 4; ++k) {
        void *mem;
        HBITMAP d;
        memset(&i, 0, sizeof i);
        i.h.biSize = sizeof i.h;
        i.h.biWidth = 256;
        i.h.biHeight = 1;
        i.h.biPlanes = 1;
        i.h.biBitCount = (WORD)(k < 2 ? 16 : k == 2 ? 24 : 32);
        i.h.biCompression = k == 1 ? BI_BITFIELDS : BI_RGB;
        i.m[0] = 0xF800;
        i.m[1] = 0x7E0;
        i.m[2] = 0x1F;
        for (x = 0; x < 256; ++x) {
            DWORD c = colour(x);
            BYTE *p = deep + x * (k == 2 ? 3 : 4);
            p[0] = (BYTE)c;
            p[1] = (BYTE)(c >> 8);
            p[2] = (BYTE)(c >> 16);
        }
        d = CreateDIBSection(screen, (BITMAPINFO *)&i, DIB_RGB_COLORS, &mem, 0, 0);
        memcpy(mem, k < 2 ? (void *)v : deep, k < 2 ? 512 : k == 2 ? 768 : 1024);
        SetDIBits(screen, b, 0, 1, mem, (BITMAPINFO *)&i, DIB_RGB_COLORS);
        sprintf(what, "SetDIBits of %s", names[k]);
        result(b, to, what);
        SelectObject(from, d);
        BitBlt(to, 0, 0, 256, 1, from, 0, 0, SRCCOPY);
        sprintf(what, "BitBlt of %s", names[k]);
        result(b, to, what);
        if (k < 2) {
            static DWORD read[256];
            HBITMAP e;
            HDC other = CreateCompatibleDC(screen);
            void *px;
            for (x = 0; x < 256; ++x)
                read[x] = GetPixel(from, x, 0);
            sprintf(what, "GetPixel of a section of %s (BGR)", names[k]);
            line32(what, read, 256);
            for (x = 0; x < 256; ++x)
                SetPixel(from, x, 0, C(x));
            GdiFlush();
            sprintf(what, "SetPixel on a section of %s", names[k]);
            row(what, mem);
            memset(&info.h, 0, sizeof info.h);
            info.h.biSize = sizeof info.h;
            info.h.biWidth = 256;
            info.h.biHeight = 1;
            info.h.biPlanes = 1;
            info.h.biBitCount = 8;
            for (x = 0; x < 256; ++x)
                info.q[x] = colour(x);
            e = CreateDIBSection(screen, (BITMAPINFO *)&info, DIB_RGB_COLORS, &px, 0, 0);
            for (x = 0; x < 256; ++x)
                ((BYTE *)px)[x] = (BYTE)x;
            SelectObject(other, e);
            BitBlt(from, 0, 0, 256, 1, other, 0, 0, SRCCOPY);
            GdiFlush();
            sprintf(what, "BitBlt of 8 bits to a section of %s", names[k]);
            row(what, mem);
            DeleteDC(other);
            DeleteObject(e);
        }
        DeleteDC(from);
        from = CreateCompatibleDC(screen);
        DeleteObject(d);
    }
    DeleteDC(from);
    DeleteDC(to);
    DeleteObject(b);
    ReleaseDC(0, screen);
}

/* GetBitmapBits and SetBitmapBits of a part of a 16-bit bitmap of 5x3. */
static void parts(void)
{
    static const LONG counts[] = {0, 1, 7, 10, 13, 20, 29, 30, 36, 40, -1};
    HDC screen = GetDC(0);
    HBITMAP b = CreateBitmap(5, 3, 1, 16, 0);
    BYTE in[48], buf[48];
    int k, x;
    LONG r;
    for (x = 0; x < 48; ++x)
        in[x] = (BYTE)(x + 1);
    fprintf(out, "SetBitmapBits, whole: %ld\n", SetBitmapBits(b, 36, in));
    fprintf(out, "GetBitmapBits, no buffer: %ld\n", GetBitmapBits(b, 13, 0));
    for (k = 0; k < 11; ++k) {
        memset(buf, 0xEE, 48);
        SetLastError(1234);
        r = GetBitmapBits(b, counts[k], buf);
        fprintf(out, "GetBitmapBits %ld: %ld, error %lu,", counts[k], r, GetLastError());
        for (x = 0; x < 40; ++x)
            fprintf(out, " %02X", buf[x]);
        fprintf(out, "\n");
    }
    for (k = 0; k < 11; ++k) {
        memset(buf, 0, 48);
        SetBitmapBits(b, 36, buf);
        SetLastError(1234);
        r = SetBitmapBits(b, counts[k], in);
        fprintf(out, "SetBitmapBits %ld: %ld, error %lu,", counts[k], r, GetLastError());
        memset(buf, 0xEE, 48);
        GetBitmapBits(b, 30, buf);
        for (x = 0; x < 40; ++x)
            fprintf(out, " %02X", buf[x]);
        fprintf(out, "\n");
    }
    DeleteObject(b);
    ReleaseDC(0, screen);
}

int main(void)
{
    static const char *hows[] = {"StretchBlt", "BitBlt"};
    static const char *rows[] = {"gray", "red", "green", "blue"};
    static const int depths[] = {8, 24};
    LPDIRECTDRAW dd;
    HWND w = CreateWindow("STATIC", "dib16", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0, 0, 0);
    int d, how, video, y, green = 6;
    char what[100];
    out = fopen("C:\\DIB16.LOG", "w");
    if (DirectDrawCreate(0, &dd, 0) != DD_OK) {
        fprintf(out, "no DirectDraw\ndone\n");
        return 1;
    }
    dd->lpVtbl->SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    fprintf(out, "mode %lX\n", dd->lpVtbl->SetDisplayMode(dd, 640, 480, 16));
    for (d = 0; d < 2; ++d) {
        HBITMAP b;
        HDC from = CreateCompatibleDC(0);
        make("C:\\DIB16.BMP", depths[d]);
        b = LoadImage(0, "C:\\DIB16.BMP", IMAGE_BITMAP, 0, 0,
                      LR_LOADFROMFILE | LR_CREATEDIBSECTION);
        SelectObject(from, b);
        for (how = 0; how < 2; ++how) {
            static WORD bits[1024];
            HDC screen = GetDC(0), to;
            HBITMAP c = CreateCompatibleBitmap(screen, 256, 4);
            for (video = 0; video < 2; ++video) {
                DDSURFACEDESC s;
                LPDIRECTDRAWSURFACE sf;
                HRESULT r;
                memset(&s, 0, sizeof s);
                s.dwSize = sizeof s;
                s.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
                s.ddsCaps.dwCaps =
                    DDSCAPS_OFFSCREENPLAIN | (video ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
                s.dwWidth = 256;
                s.dwHeight = 4;
                r = dd->lpVtbl->CreateSurface(dd, &s, &sf, 0);
                if (r != DD_OK) {
                    fprintf(out, "surface %d: %lX\n", video, r);
                    continue;
                }
                sf->lpVtbl->GetDC(sf, &to);
                copy(to, from, how);
                sprintf(what, "GetPixel of gray 4: %06lX", GetPixel(to, 4, 0));
                sf->lpVtbl->ReleaseDC(sf, to);
                fprintf(out, "%s\n", what);
                memset(&s, 0, sizeof s);
                s.dwSize = sizeof s;
                sf->lpVtbl->Lock(sf, 0, &s, DDLOCK_WAIT, 0);
                fprintf(out, "masks %lX %lX %lX\n", s.ddpfPixelFormat.dwRBitMask,
                        s.ddpfPixelFormat.dwGBitMask, s.ddpfPixelFormat.dwBBitMask);
                green = s.ddpfPixelFormat.dwGBitMask == 0x7E0 ? 6 : 5;
                for (y = 0; y < (depths[d] == 8 ? 1 : 4); ++y) {
                    sprintf(what, "%d bits, %s, %s surface, %s", depths[d], hows[how],
                            video ? "video" : "system", rows[y]);
                    row(what, (WORD *)((BYTE *)s.lpSurface + y * s.lPitch));
                }
                sf->lpVtbl->Unlock(sf, 0);
                sf->lpVtbl->Release(sf);
            }
            to = CreateCompatibleDC(screen);
            SelectObject(to, c);
            copy(to, from, how);
            DeleteDC(to);
            GetBitmapBits(c, sizeof bits, bits);
            for (y = 0; y < (depths[d] == 8 ? 1 : 4); ++y) {
                sprintf(what, "%d bits, %s, bitmap, %s", depths[d], hows[how], rows[y]);
                row(what, bits + 256 * y);
            }
            DeleteObject(c);
            ReleaseDC(0, screen);
        }
        DeleteDC(from);
        DeleteObject(b);
        fflush(out);
    }
    calls(8);
    calls(4);
    calls(1);
    plain();
    back(green);
    more();
    formats();
    parts();
    dd->lpVtbl->RestoreDisplayMode(dd);
    dd->lpVtbl->Release(dd);
    DeleteFile("C:\\DIB16.BMP");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

/* Which source pixels a stretched DIB shows, for the ways to draw one that
 * shrink.c doesn't have: the metafile records with a DIB, each in a metafile
 * of its own, and StretchDIBits of RLE4, top-down and DIB_PAL_COLORS DIBs, through
 * SRCAND, mirrored, and one pixel less or more down and both ways.
 *
 * Writes C:\PRB\REACH.TXT. A DIB has the size of the source rectangle. */
#include <windows.h>

int _fltused;
static HANDLE out;
static char line[4000];
static void put(LPCSTR text) {
    DWORD n;
    WriteFile(out, text, lstrlenA(text), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

/* The targets. */
static const LPCSTR targets[] = {"window", "bitmap", "8", "16 555", "16 565", "32", "mono"};
enum { TARGETS = 7 };

/* The sources: bits a pixel, compression, top-down, the table's usage. */
typedef struct {
    LPCSTR name;
    WORD bits;
    DWORD compression;
    BOOL down;
    UINT usage;
} KIND;
static const KIND kinds[] = {
    {"8", 8, BI_RGB, FALSE, DIB_RGB_COLORS},          {"16 555", 16, BI_RGB, FALSE, DIB_RGB_COLORS},
    {"16 565", 16, BI_BITFIELDS, FALSE, DIB_RGB_COLORS}, {"24", 24, BI_RGB, FALSE, DIB_RGB_COLORS},
    {"32", 32, BI_RGB, FALSE, DIB_RGB_COLORS},        {"RLE8", 8, BI_RLE8, FALSE, DIB_RGB_COLORS},
    {"RLE4", 4, BI_RLE4, FALSE, DIB_RGB_COLORS},      {"8 top-down", 8, BI_RGB, TRUE, DIB_RGB_COLORS},
    {"16 555 top-down", 16, BI_RGB, TRUE, DIB_RGB_COLORS}, {"32 top-down", 32, BI_RGB, TRUE, DIB_RGB_COLORS},
    {"8 palette", 8, BI_RGB, FALSE, DIB_PAL_COLORS}};
enum { RECORD_KINDS = 6, KINDS = 11 };

typedef struct {
    int sw, sh, dw, dh;
    BOOL back, up;
    int mode;
    DWORD rop;
} CASE;

static struct { BITMAPINFOHEADER h; RGBQUAD c[256]; } info;
static DWORD info_size, bits_size;
static BYTE bits[2048];

/* The DIB of kind k, sw by sh pixels, white but for the pixel `dark`,
   counted across, then down from the top. */
static void dib(const KIND *k, int sw, int sh, int dark) {
    int row, x, colors = k->bits <= 8 ? 1 << k->bits : 0, stride = (sw * k->bits + 31) / 32 * 4;
    BYTE *p = bits;
    ZeroMemory(&info, sizeof info);
    info.h.biSize = sizeof info.h;
    info.h.biWidth = sw;
    info.h.biHeight = k->down ? -sh : sh;
    info.h.biPlanes = 1;
    info.h.biBitCount = k->bits;
    info.h.biCompression = k->compression;
    for (x = 0; x < colors; x++) {
        if (k->usage == DIB_PAL_COLORS) ((WORD *)info.c)[x] = (WORD)(x ? 19 : 0);
        else info.c[x].rgbRed = info.c[x].rgbGreen = info.c[x].rgbBlue = (BYTE)(x * 255 / (colors - 1));
    }
    info_size = sizeof info.h + colors * (k->usage == DIB_PAL_COLORS ? 2 : 4);
    if (k->compression == BI_BITFIELDS) {
        ((DWORD *)info.c)[0] = 0xF800;
        ((DWORD *)info.c)[1] = 0x07E0;
        ((DWORD *)info.c)[2] = 0x001F;
        info_size += 12;
    }
    for (row = 0; row < sh; row++) {
        int y = k->down ? row : sh - 1 - row;
        if (k->compression == BI_RLE8 || k->compression == BI_RLE4) {
            for (x = 0; x < sw; x++) {
                *p++ = 1;
                *p++ = y * sw + x == dark ? 0 : 255;
            }
            *p++ = 0;
            *p++ = 0;
            continue;
        }
        FillMemory(p, stride, 0xFF);
        if (dark >= 0 && dark / sw == y) ZeroMemory(p + dark % sw * (k->bits / 8), k->bits / 8);
        p += stride;
    }
    if (k->compression == BI_RLE8 || k->compression == BI_RLE4) {
        *p++ = 0;
        *p++ = 1;
    }
    bits_size = (DWORD)(p - bits);
    info.h.biSizeImage = bits_size;
}

enum { CALL, E_STRETCHDIBITS, E_STRETCHBLT, E_BITBLT, W_STRETCHDIB, W_DIBSTRETCHBLT, W_DIBBITBLT, WAYS };
static DWORD record[2048];

/* The packed DIB at `at`: its header and table, then its bits. */
static DWORD pack(BYTE *at) {
    CopyMemory(at, &info, info_size);
    CopyMemory(at + info_size, bits, (bits_size + 3) & ~3);
    return info_size + ((bits_size + 3) & ~3);
}

/* Play an enhanced metafile that sets the DC's stretch mode, then has the
   record, at `num`/`den` of its size across. Playing one starts with a mode
   of its own, whatever the DC's is. */
static void play(HDC to, const void *r, DWORD size, int num, int den) {
    static DWORD emf[2048];
    ENHMETAHEADER *h = (ENHMETAHEADER *)emf;
    EMRSETSTRETCHBLTMODE *mode = (EMRSETSTRETCHBLTMODE *)(h + 1);
    EMREOF *end = (EMREOF *)((BYTE *)(mode + 1) + size);
    HENHMETAFILE file;
    RECT at = {0, 0, 0, 0};
    ZeroMemory(emf, sizeof emf);
    mode->emr.iType = EMR_SETSTRETCHBLTMODE;
    mode->emr.nSize = sizeof *mode;
    mode->iMode = GetStretchBltMode(to);
    CopyMemory(mode + 1, r, size);
    h->iType = EMR_HEADER;
    h->nSize = sizeof *h;
    h->rclBounds.right = h->rclBounds.bottom = 99;
    /* A device of 0.25 mm a pixel, and a frame of 100 pixels. */
    h->rclFrame.right = h->rclFrame.bottom = 2500;
    h->dSignature = ENHMETA_SIGNATURE;
    h->nVersion = 0x10000;
    h->nBytes = sizeof *h + sizeof *mode + size + 20;
    h->nRecords = 4;
    h->nHandles = 1;
    h->szlDevice.cx = 640;
    h->szlDevice.cy = 480;
    h->szlMillimeters.cx = 160;
    h->szlMillimeters.cy = 120;
    end->emr.iType = EMR_EOF;
    end->emr.nSize = 20;
    ((DWORD *)end)[4] = 20;
    file = SetEnhMetaFileBits(h->nBytes, (BYTE *)emf);
    at.right = at.bottom = 100 * num / den;
    PlayEnhMetaFile(to, file, &at);
    DeleteEnhMetaFile(file);
}

/* Draw the DIB on `to`. The bit block transfers, which have one size, get
   theirs from the size the metafile is played at. */
static void draw(HDC to, int way, const KIND *k, const CASE *c) {
    int tx = c->back ? c->dw - 1 : 0, tw = c->back ? -c->dw : c->dw;
    int fx = c->back ? c->sw - 1 : 0, fw = c->back ? -c->sw : c->sw;
    int ty = c->up ? c->dh - 1 : 0, th = c->up ? -c->dh : c->dh;
    int fy = c->up ? c->sh - 1 : 0, fh = c->up ? -c->sh : c->sh;
    ZeroMemory(record, sizeof record);
    if (way == W_DIBBITBLT) {
        SetMapMode(to, MM_ANISOTROPIC);
        SetWindowExtEx(to, c->sw, c->sh, NULL);
        SetViewportExtEx(to, c->dw, c->dh, NULL);
    }
    if (way == CALL) {
        StretchDIBits(to, tx, ty, tw, th, fx, fy, fw, fh, bits, (BITMAPINFO *)&info, k->usage, c->rop);
    } else if (way == E_STRETCHDIBITS) {
        EMRSTRETCHDIBITS *r = (EMRSTRETCHDIBITS *)record;
        r->emr.iType = EMR_STRETCHDIBITS;
        r->emr.nSize = sizeof *r + pack((BYTE *)(r + 1));
        r->rclBounds.right = c->dw - 1;
        r->rclBounds.bottom = c->dh - 1;
        r->cxSrc = c->sw;
        r->cySrc = c->sh;
        r->offBmiSrc = sizeof *r;
        r->cbBmiSrc = info_size;
        r->offBitsSrc = sizeof *r + info_size;
        r->cbBitsSrc = bits_size;
        r->iUsageSrc = k->usage;
        r->dwRop = c->rop;
        r->cxDest = c->dw;
        r->cyDest = c->dh;
        play(to, record, r->emr.nSize, 1, 1);
    } else if (way == E_STRETCHBLT || way == E_BITBLT) {
        /* A BITBLT record is a STRETCHBLT one without the last two fields. */
        EMRSTRETCHBLT *r = (EMRSTRETCHBLT *)record;
        DWORD size = way == E_BITBLT ? sizeof(EMRBITBLT) : sizeof(EMRSTRETCHBLT);
        r->emr.iType = way == E_BITBLT ? EMR_BITBLT : EMR_STRETCHBLT;
        r->rclBounds.right = c->dw - 1;
        r->rclBounds.bottom = c->dh - 1;
        r->cxDest = way == E_BITBLT ? c->sw : c->dw;
        r->cyDest = way == E_BITBLT ? c->sh : c->dh;
        r->dwRop = c->rop;
        r->xformSrc.eM11 = r->xformSrc.eM22 = 1.0f;
        r->crBkColorSrc = 0xFFFFFF;
        r->iUsageSrc = k->usage;
        r->offBmiSrc = size;
        r->cbBmiSrc = info_size;
        r->offBitsSrc = size + info_size;
        r->cbBitsSrc = bits_size;
        if (way == E_STRETCHBLT) {
            r->cxSrc = c->sw;
            r->cySrc = c->sh;
        }
        r->emr.nSize = size + pack((BYTE *)record + size);
        if (way == E_BITBLT) play(to, record, r->emr.nSize, c->dw, c->sw);
        else play(to, record, r->emr.nSize, 1, 1);
    } else {
        METAHEADER *h = (METAHEADER *)record;
        METARECORD *r = (METARECORD *)(h + 1);
        WORD *p = r->rdParm + 2;
        HMETAFILE file;
        *(DWORD *)r->rdParm = c->rop;
        if (way == W_STRETCHDIB) *p++ = (WORD)k->usage;
        if (way != W_DIBBITBLT) {
            *p++ = (WORD)c->sh;
            *p++ = (WORD)c->sw;
        }
        p += 2;
        *p++ = (WORD)(way == W_DIBBITBLT ? c->sh : c->dh);
        *p++ = (WORD)(way == W_DIBBITBLT ? c->sw : c->dw);
        p += 2;
        r->rdFunction = way == W_STRETCHDIB ? META_STRETCHDIB : way == W_DIBBITBLT ? META_DIBBITBLT : META_DIBSTRETCHBLT;
        r->rdSize = (DWORD)((BYTE *)p - (BYTE *)r + pack((BYTE *)p)) / 2;
        h->mtType = 1;
        h->mtHeaderSize = 9;
        h->mtVersion = 0x300;
        /* The last record has 3 words, a size of 3 and the function 0. */
        h->mtSize = 9 + r->rdSize + 3;
        h->mtMaxRecord = r->rdSize;
        ((WORD *)r)[r->rdSize] = 3;
        file = SetMetaFileBitsEx(h->mtSize * 2, (BYTE *)record);
        PlayMetaFile(to, file);
        DeleteMetaFile(file);
    }
    SetMapMode(to, MM_TEXT);
}

/* Append which source pixels each target pixel depends on, 0 to 9, then a
   to z. */
static void pixels(HDC to, int way, const KIND *k, const CASE *c) {
    static COLORREF blank[16];
    static char shown[16][40];
    int dark, i, n = c->dw * c->dh;
    for (i = 0; i < n; i++) shown[i][0] = 0;
    for (dark = -1; dark < c->sw * c->sh; dark++) {
        dib(k, c->sw, c->sh, dark);
        PatBlt(to, 0, 0, 8, 8, WHITENESS);
        SetStretchBltMode(to, c->mode);
        GdiFlush();
        draw(to, way, k, c);
        for (i = 0; i < n; i++) {
            COLORREF got = GetPixel(to, i % c->dw, i / c->dw);
            if (dark < 0) blank[i] = got;
            else if (got != blank[i])
                wsprintfA(shown[i] + lstrlenA(shown[i]), "%c", dark < 10 ? '0' + dark : 'a' + dark - 10);
        }
    }
    for (i = 0; i < n; i++) {
        lstrcatA(line, " ");
        lstrcatA(line, shown[i][0] ? shown[i] : "-");
    }
}

static HDC make(HDC window, int target) {
    static const WORD depths[] = {0, 0, 8, 16, 16, 32};
    static struct { BITMAPINFOHEADER h; DWORD c[256]; } to;
    HDC dc;
    HBITMAP bitmap;
    void *at;
    int i;
    if (target == 0) return window;
    dc = CreateCompatibleDC(window);
    if (target == 1) bitmap = CreateCompatibleBitmap(window, 8, 8);
    else if (target == 6) bitmap = CreateBitmap(8, 8, 1, 1, NULL);
    else {
        ZeroMemory(&to, sizeof to);
        to.h.biSize = sizeof to.h;
        to.h.biWidth = to.h.biHeight = 8;
        to.h.biPlanes = 1;
        to.h.biBitCount = depths[target];
        if (target == 2)
            for (i = 0; i < 256; i++) to.c[i] = i * 0x10101;
        if (target == 4) {
            to.h.biCompression = BI_BITFIELDS;
            to.c[0] = 0xF800;
            to.c[1] = 0x07E0;
            to.c[2] = 0x001F;
        }
        bitmap = CreateDIBSection(window, (BITMAPINFO *)&to, DIB_RGB_COLORS, &at, NULL, 0);
    }
    /* The bitmap stays, a few dozen in all. */
    SelectObject(dc, bitmap);
    return dc;
}

static void desktop(HDC window) {
    static const LPCSTR ways[] = {"StretchDIBits", "STRETCHDIBITS", "STRETCHBLT", "BITBLT", "0F43", "0B41", "0940"};
    static const CASE few[] = {{4, 2, 2, 1, 0, 0, BLACKONWHITE, SRCCOPY}, {4, 2, 2, 1, 0, 0, BLACKONWHITE, SRCAND},
                               {4, 2, 2, 1, 0, 0, COLORONCOLOR, SRCCOPY}, {5, 1, 4, 1, 0, 0, COLORONCOLOR, SRCCOPY},
                               {4, 1, 5, 1, 0, 0, COLORONCOLOR, SRCCOPY}};
    static const CASE many[] = {{4, 2, 2, 1, 0, 0, BLACKONWHITE, SRCCOPY}, {4, 2, 2, 1, 0, 0, BLACKONWHITE, SRCAND},
                                {4, 2, 2, 1, 1, 0, BLACKONWHITE, SRCCOPY}, {4, 2, 2, 1, 1, 0, BLACKONWHITE, SRCAND},
                                {2, 4, 1, 2, 0, 1, BLACKONWHITE, SRCCOPY}, {5, 1, 4, 1, 0, 0, COLORONCOLOR, SRCCOPY},
                                {4, 1, 5, 1, 0, 0, COLORONCOLOR, SRCCOPY}, {1, 5, 1, 4, 0, 0, COLORONCOLOR, SRCCOPY},
                                {1, 4, 1, 5, 0, 0, COLORONCOLOR, SRCCOPY}, {5, 3, 4, 2, 0, 0, COLORONCOLOR, SRCCOPY},
                                {5, 1, 4, 1, 1, 0, COLORONCOLOR, SRCCOPY}, {4, 1, 5, 1, 1, 0, COLORONCOLOR, SRCCOPY},
                                {5, 1, 4, 1, 0, 0, COLORONCOLOR, SRCAND}};
    int t, k, w, c;
    for (t = 0; t < TARGETS; t++) {
        HDC to = make(window, t);
        for (k = 0; k < RECORD_KINDS; k++)
            for (w = 0; w < WAYS; w++) {
                wsprintfA(line, "record %s of %s to %s:", ways[w], kinds[k].name, targets[t]);
                for (c = 0; c < sizeof few / sizeof few[0]; c++) {
                    if (c) lstrcatA(line, ",");
                    pixels(to, w, &kinds[k], &few[c]);
                }
                put(line);
            }
        for (k = 0; k < KINDS; k++) {
            wsprintfA(line, "call of %s to %s:", kinds[k].name, targets[t]);
            for (c = 0; c < sizeof many / sizeof many[0]; c++) {
                if (c) lstrcatA(line, ",");
                pixels(to, CALL, &kinds[k], &many[c]);
            }
            put(line);
        }
        if (to != window) DeleteDC(to);
    }
}

void start(void) {
    static const int depths[] = {8, 16, 24, 32};
    DEVMODEA mode;
    HWND window;
    HDC dc;
    int d;
    LONG r;
    out = CreateFileA("C:\\PRB\\REACH.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    put("record: 4x2 to 2x1 BLACKONWHITE, with SRCAND, COLORONCOLOR, 5x1 to 4x1 COLORONCOLOR, 4x1 to 5x1 COLORONCOLOR");
    put("call: 4x2 to 2x1 BLACKONWHITE, with SRCAND, both back, both back with SRCAND, 2x4 to 1x2 both up, COLORONCOLOR "
        "5x1 to 4x1, 4x1 to 5x1, 1x5 to 1x4, 1x4 to 1x5, 5x3 to 4x2, 5x1 to 4x1 both back, 4x1 to 5x1 both back, "
        "5x1 to 4x1 with SRCAND");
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
        window = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 200, 200, NULL, NULL,
                                 NULL, NULL);
        SetForegroundWindow(window);
        Sleep(500);
        dc = GetDC(window);
        wsprintfA(line, "desktop %d bits", GetDeviceCaps(dc, BITSPIXEL));
        put(line);
        desktop(dc);
        ReleaseDC(window, dc);
        DestroyWindow(window);
    }
    ChangeDisplaySettingsA(NULL, 0);
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}

#pragma function(memset, memcpy)
void *__cdecl memset(void *p, int c, size_t n) {
    volatile BYTE *b = p;
    while (n--) *b++ = (BYTE)c;
    return p;
}
void *__cdecl memcpy(void *p, const void *q, size_t n) {
    volatile BYTE *b = p;
    const BYTE *a = q;
    while (n--) *b++ = *a++;
    return p;
}

/* What a Win16 program's GetObject and GetBitmapBits give for a DIB
   section: one made by GDI's CreateDIBSection (Windows 95 and 98), else
   by WinG's WinGCreateBitmap. See README.md. */
#define STRICT
#include <windows.h>
#include <string.h>

#define LOG "C:\\PRB\\DIBOBJ.TXT"

typedef HBITMAP (WINAPI *Section)(HDC, BITMAPINFO FAR *, UINT, void FAR *FAR *, DWORD, DWORD);
typedef HBITMAP (WINAPI *Wing)(HDC, BITMAPINFO FAR *, void FAR *FAR *);

static HFILE out;
static Section section;
static Wing wing;
static struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
} info;
static BYTE got[256], bits_got[256];

static void put(LPCSTR text) {
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
}

/* The bytes that the call wrote, as words, with the bits' address named. */
static void words(int n, void FAR *bits) {
    char line[200];
    int i, k = 0;
    for (i = 0; i + 1 < n; i += 2) {
        if (i + 3 < n && bits && *(void FAR *FAR *)(got + i) == bits) {
            k += wsprintf(line + k, " BITS");
            i += 2;
        } else
            k += wsprintf(line + k, " %04X", *(WORD FAR *)(got + i));
        if (k > 90) {
            put(line);
            k = 0;
        }
    }
    if (k) put(line);
}

static void one(LPCSTR name, int bpp, long height) {
    static const int sizes[] = {0, 10, 14, 24, 54, 64, 70, 84, 200};
    char line[200];
    void FAR *bits = NULL;
    HBITMAP bitmap;
    BYTE FAR *p;
    int i, k, n, wrote;
    LONG count;
    HDC screen = GetDC(NULL);
    info.h.biSize = 40;
    info.h.biWidth = 37;
    info.h.biHeight = height;
    info.h.biPlanes = 1;
    info.h.biBitCount = bpp;
    info.h.biCompression = BI_RGB;
    info.h.biSizeImage = 0;
    info.h.biClrUsed = info.h.biClrImportant = 0;
    for (i = 0; i < 256; i++) info.colors[i].rgbRed = i;
    bitmap = section ? section(NULL, (BITMAPINFO FAR *)&info, DIB_RGB_COLORS, &bits, 0, 0)
                     : wing(screen, (BITMAPINFO FAR *)&info, &bits);
    ReleaseDC(NULL, screen);
    wsprintf(line, "-- %s: %s bits %s", name, (LPSTR)(bitmap ? "made" : "not made"),
             (LPSTR)(bits ? "given" : "none"));
    put(line);
    if (!bitmap) return;
    p = bits;
    for (i = 0; i < 40; i++) p[i] = i + 1;
    wsprintf(line, "no buffer: size 0 %d, 14 %d, 200 %d", GetObject(bitmap, 0, NULL),
             GetObject(bitmap, 14, NULL), GetObject(bitmap, 200, NULL));
    put(line);
    for (k = 0; k < sizeof sizes / sizeof *sizes; k++) {
        _fmemset(got, 0x55, sizeof got);
        n = GetObject(bitmap, sizes[k], got);
        for (wrote = sizeof got; wrote && got[wrote - 1] == 0x55; wrote--) {}
        wsprintf(line, "GetObject size %d: %d, wrote %d", sizes[k], n, wrote);
        put(line);
        if (sizes[k] == 14 || sizes[k] == 200) words((wrote + 1) & ~1, bits);
    }
    count = GetBitmapBits(bitmap, 0, NULL);
    wsprintf(line, "GetBitmapBits 0, no buffer: %ld", count);
    put(line);
    count = GetBitmapBits(bitmap, 200, bits_got);
    wsprintf(line, "GetBitmapBits 200: %ld, first %02X %02X, second row %02X", count, bits_got[0],
             bits_got[1], bits_got[bpp == 8 ? 38 : 6]);
    put(line);
    DeleteObject(bitmap);
}

/* The other objects, without a buffer and with one of 200 bytes. */
static void other(LPCSTR name, HGDIOBJ object) {
    char line[200];
    int n, wrote;
    _fmemset(got, 0x55, sizeof got);
    n = GetObject(object, 200, got);
    for (wrote = sizeof got; wrote && got[wrote - 1] == 0x55; wrote--) {}
    wsprintf(line, "%s: no buffer, size 0 %d, 200 %d; size 200 %d, wrote %d", name,
             GetObject(object, 0, NULL), GetObject(object, 200, NULL), n, wrote);
    put(line);
    DeleteObject(object);
}

static void others(void) {
    static struct {
        WORD version, count;
        PALETTEENTRY entries[3];
    } palette = {0x300, 3};
    put("-- other objects");
    other("bitmap", CreateBitmap(37, 5, 1, 1, NULL));
    other("pen", CreatePen(PS_SOLID, 1, 0));
    other("brush", CreateSolidBrush(0));
    other("font", CreateFont(16, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Arial"));
    other("palette", CreatePalette((LOGPALETTE FAR *)&palette));
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show) {
    HINSTANCE lib;
    (void)inst;
    (void)prev;
    (void)line;
    (void)show;
    out = _lcreat(LOG, 0);
    section = (Section)GetProcAddress(GetModuleHandle("GDI"), "CreateDIBSection");
    if (section)
        put("GDI's CreateDIBSection");
    else {
        SetErrorMode(0x8000);
        lib = LoadLibrary("WING.DLL");
        if ((UINT)lib > 32) wing = (Wing)GetProcAddress(lib, MAKEINTRESOURCE(1003));
        put(wing ? "WinG's WinGCreateBitmap" : "neither function");
    }
    if (section || wing) {
        one("8 bits, bottom up", 8, 5);
        one("8 bits, top down", 8, -5);
        if (section) {
            one("1 bit", 1, 5);
            one("16 bits", 16, 5);
            one("24 bits", 24, 5);
        }
    }
    others();
    put("done");
    _lclose(out);
    return 0;
}

/* What WinG's 16-bit WING.DLL gives for its halftone palette, and what
   WinGGetDIBPointer writes. See README.md. */
#define STRICT
#include <windows.h>
#include <string.h>

typedef HPALETTE (WINAPI *Palette)(void);
typedef HPALETTE (WINAPI *GdiPalette)(HDC);
typedef HDC (WINAPI *MakeDc)(void);
typedef HBITMAP (WINAPI *MakeBitmap)(HDC, BITMAPINFO FAR *, void FAR *FAR *);
typedef void FAR *(WINAPI *Pointer)(HBITMAP, BITMAPINFO FAR *);

static HFILE out;
static struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
} info, got;
static PALETTEENTRY entries[257], other[257];

static void put(LPCSTR text) {
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
}

/* The palette's entries, as red, green, blue and flags, 8 to a line. */
static void palette(LPCSTR name, HPALETTE p, PALETTEENTRY FAR *e) {
    char line[200];
    int i, k = 0, n;
    WORD count = 0;
    if (!p) {
        wsprintf(line, "%s: none", name);
        put(line);
        return;
    }
    GetObject(p, 2, &count);
    n = GetPaletteEntries(p, 0, 257, e);
    wsprintf(line, "%s: GetObject says %u, GetPaletteEntries %d, stock %d", name, count, n,
             p == GetStockObject(DEFAULT_PALETTE));
    put(line);
    for (i = 0; i < n; i++) {
        k += wsprintf(line + k, " %02X%02X%02X.%X", e[i].peRed, e[i].peGreen, e[i].peBlue,
                      e[i].peFlags);
        if (i % 8 == 7 || i == n - 1) {
            put(line);
            k = 0;
        }
    }
}

static void header(LPCSTR name, BITMAPINFOHEADER FAR *h) {
    char line[200];
    wsprintf(line, "%s: size %ld, %ld by %ld, planes %u, bits %u, compression %ld, image %ld",
             name, h->biSize, h->biWidth, h->biHeight, h->biPlanes, h->biBitCount,
             h->biCompression, h->biSizeImage);
    put(line);
    wsprintf(line, " resolution %ld %ld, used %ld, important %ld", h->biXPelsPerMeter,
             h->biYPelsPerMeter, h->biClrUsed, h->biClrImportant);
    put(line);
}

static void one(HINSTANCE wing, long height) {
    char line[200];
    MakeBitmap make = (MakeBitmap)GetProcAddress(wing, MAKEINTRESOURCE(1003));
    Pointer pointer = (Pointer)GetProcAddress(wing, MAKEINTRESOURCE(1004));
    HDC dc = ((MakeDc)GetProcAddress(wing, MAKEINTRESOURCE(1001)))();
    void FAR *bits = NULL, FAR *again;
    HBITMAP bitmap;
    int i;
    _fmemset(&info, 0, sizeof info);
    info.h.biSize = 40;
    info.h.biWidth = 37;
    info.h.biHeight = height;
    info.h.biPlanes = 1;
    info.h.biBitCount = 8;
    for (i = 0; i < 256; i++) info.colors[i].rgbRed = i;
    bitmap = make(dc, (BITMAPINFO FAR *)&info, &bits);
    wsprintf(line, "-- height %ld: %s", height, (LPCSTR)(bitmap ? "made" : "not made"));
    put(line);
    if (bitmap) {
        again = pointer(bitmap, NULL);
        put(again == bits ? "no header asked: the bits" : "no header asked: another pointer");
        _fmemset(&got, 0x55, sizeof got);
        again = pointer(bitmap, (BITMAPINFO FAR *)&got);
        put(again == bits ? "header asked: the bits" : "header asked: another pointer");
        header("header", &got.h);
        wsprintf(line, "colours 0, 1 and 255: %08lX %08lX %08lX", *(DWORD FAR *)&got.colors[0],
                 *(DWORD FAR *)&got.colors[1], *(DWORD FAR *)&got.colors[255]);
        put(line);
        DeleteObject(bitmap);
    }
    bitmap = CreateBitmap(37, 5, 1, 1, NULL);
    _fmemset(&got, 0x55, sizeof got);
    again = pointer(bitmap, (BITMAPINFO FAR *)&got);
    put(again ? "a bitmap of CreateBitmap: a pointer" : "a bitmap of CreateBitmap: 0");
    header("header", &got.h);
    DeleteObject(bitmap);
    DeleteDC(dc);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command, int show) {
    char line[200];
    HINSTANCE wing, gdi;
    HDC screen;
    HPALETTE a, b;
    GdiPalette make;
    (void)instance, (void)previous, (void)command, (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    out = _lcreat("C:\\PRB\\WINGPAL.TXT", 0);
    screen = GetDC(NULL);
    wsprintf(line, "display: %d bits", GetDeviceCaps(screen, BITSPIXEL));
    put(line);
    wing = LoadLibrary("WING.DLL");
    if ((UINT)wing < 32) {
        wsprintf(line, "WING.DLL doesn't load: %u", (UINT)wing);
        put(line);
    } else {
        a = ((Palette)GetProcAddress(wing, MAKEINTRESOURCE(1007)))();
        palette("WinG's halftone palette", a, entries);
        b = ((Palette)GetProcAddress(wing, MAKEINTRESOURCE(1007)))();
        put(a == b ? "a second call: the same palette" : "a second call: another palette");
        gdi = GetModuleHandle("GDI");
        make = (GdiPalette)GetProcAddress(gdi, "CreateHalftonePalette");
        if (make) {
            palette("GDI's halftone palette", make(screen), other);
            put(_fmemcmp(entries, other, 1024) ? "they differ" : "they are the same");
        } else
            put("GDI has no CreateHalftonePalette");
        one(wing, 5);
        one(wing, -5);
    }
    ReleaseDC(NULL, screen);
    put("done");
    _lclose(out);
    return 0;
}

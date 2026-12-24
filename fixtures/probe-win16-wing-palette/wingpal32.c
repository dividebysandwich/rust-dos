/* The same through WinG's WING32.DLL and the 32-bit GDI. See README.md. */
#include <windows.h>

typedef HPALETTE(WINAPI *Palette)(void);
typedef HDC(WINAPI *MakeDc)(void);
typedef HBITMAP(WINAPI *MakeBitmap)(HDC, BITMAPINFO *, void **);
typedef void *(WINAPI *Pointer)(HBITMAP, BITMAPINFO *);

static HANDLE out;
static struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
} info, got;
static PALETTEENTRY a[256], b[256];

static void put(const char *text) {
    DWORD n;
    WriteFile(out, text, lstrlenA(text), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

static void palette(const char *name, HPALETTE p, PALETTEENTRY *e) {
    char line[200];
    int i, k = 0, n = GetPaletteEntries(p, 0, 256, e);
    wsprintfA(line, "%s: GetPaletteEntries %d", name, n);
    put(line);
    for (i = 0; i < n; i++) {
        k += wsprintfA(line + k, " %02X%02X%02X.%X", e[i].peRed, e[i].peGreen, e[i].peBlue,
                       e[i].peFlags);
        if (i % 8 == 7 || i == n - 1) {
            put(line);
            k = 0;
        }
    }
}

static void fill(void) {
    int i;
    for (i = 0; i < sizeof got; i++) ((volatile BYTE *)&got)[i] = 0x55;
}

static void header(BITMAPINFOHEADER *h) {
    char line[250];
    wsprintfA(line, "header: size %d, %d by %d, planes %u, bits %u, compression %d, image %d",
              h->biSize, h->biWidth, h->biHeight, h->biPlanes, h->biBitCount, h->biCompression,
              h->biSizeImage);
    put(line);
    wsprintfA(line, " resolution %d %d, used %d, important %d", h->biXPelsPerMeter,
              h->biYPelsPerMeter, h->biClrUsed, h->biClrImportant);
    put(line);
}

void start(void) {
    char line[200];
    HMODULE wing;
    HBITMAP bitmap;
    Pointer pointer;
    void *bits = NULL, *again;
    int i;
    HDC screen = GetDC(NULL), dc;
    out = CreateFileA("C:\\PRB\\WINGPA32.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    wsprintfA(line, "display: %d bits", GetDeviceCaps(screen, BITSPIXEL));
    put(line);
    palette("GDI32's halftone palette", CreateHalftonePalette(screen), b);
    wing = LoadLibraryA("WING32.DLL");
    if (!wing) {
        put("WING32.DLL doesn't load");
    } else {
        palette("WING32's halftone palette",
                ((Palette)GetProcAddress(wing, "WinGCreateHalftonePalette"))(), a);
        pointer = (Pointer)GetProcAddress(wing, "WinGGetDIBPointer");
        dc = ((MakeDc)GetProcAddress(wing, "WinGCreateDC"))();
        info.h.biSize = 40;
        info.h.biWidth = 37;
        info.h.biHeight = -5;
        info.h.biPlanes = 1;
        info.h.biBitCount = 8;
        for (i = 0; i < 256; i++) info.colors[i].rgbRed = 255 - i;
        bitmap = ((MakeBitmap)GetProcAddress(wing, "WinGCreateBitmap"))(
            dc, (BITMAPINFO *)&info, &bits);
        fill();
        again = pointer(bitmap, (BITMAPINFO *)&got);
        put(bitmap && again == bits ? "WinGGetDIBPointer: the bits" : "WinGGetDIBPointer: other");
        header(&got.h);
        wsprintfA(line, "colours 0, 1 and 255: %08X %08X %08X", *(DWORD *)&got.colors[0],
                  *(DWORD *)&got.colors[1], *(DWORD *)&got.colors[255]);
        put(line);
        fill();
        again = pointer(CreateBitmap(37, 5, 1, 1, NULL), (BITMAPINFO *)&got);
        put(again ? "a bitmap of CreateBitmap: a pointer" : "a bitmap of CreateBitmap: 0");
        header(&got.h);
        wsprintfA(line, "colours 0 and 1: %08X %08X", *(DWORD *)&got.colors[0],
                  *(DWORD *)&got.colors[1]);
        put(line);
    }
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}

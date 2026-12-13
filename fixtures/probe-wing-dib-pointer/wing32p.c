/* WING32P.EXE: the same checks of WinGGetDIBPointer as WINGDIB.EXE
   (wingdib.c), through WinG's 32-bit WING32.DLL: for an 8-bit WinG
   bitmap 37 x -11 made with biClrUsed 0, what it writes at pHeader and
   past the header, and for a bitmap that isn't a WinG bitmap, what it
   returns and writes. Writes C:\WNG\WING32P.TXT. Built without the C
   runtime (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[256];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

typedef struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
} Info;

static Info make, got;

typedef HDC(WINAPI *CreateDcFn)(void);
typedef HBITMAP(WINAPI *CreateBitmapFn)(HDC, BITMAPINFO *, void **);
typedef void *(WINAPI *PointerFn)(HBITMAP, BITMAPINFO *);

static void fill(void *at, int value, DWORD size)
{
    volatile BYTE *p = at;
    while (size--)
        *p++ = (BYTE)value;
}

static int written(void *from, DWORD size)
{
    BYTE *p = from;
    int last = 0;
    DWORD i;
    for (i = 0; i < size; i++) {
        if (p[i] != 0xCC)
            last = i + 1;
    }
    return last;
}

static void header(void)
{
    put("  biSize %lu, biWidth %ld, biHeight %ld, biPlanes %u, biBitCount %u, "
        "biCompression %lu\r\n",
        got.h.biSize, got.h.biWidth, got.h.biHeight, got.h.biPlanes,
        got.h.biBitCount, got.h.biCompression);
    put("  biSizeImage %lu, biXPelsPerMeter %ld, biYPelsPerMeter %ld, "
        "biClrUsed %lu, biClrImportant %lu\r\n",
        got.h.biSizeImage, got.h.biXPelsPerMeter, got.h.biYPelsPerMeter,
        got.h.biClrUsed, got.h.biClrImportant);
}

void start(void)
{
    HMODULE m;
    CreateDcFn create_dc;
    CreateBitmapFn create_bitmap;
    PointerFn pointer;
    HDC dc;
    HBITMAP bm, plain;
    void *bits = 0, *p;
    int i;

    log = CreateFileA("C:\\WNG\\WING32P.TXT", GENERIC_WRITE, 0, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    m = LoadLibraryA("WING32.DLL");
    create_dc = (CreateDcFn)GetProcAddress(m, "WinGCreateDC");
    create_bitmap = (CreateBitmapFn)GetProcAddress(m, "WinGCreateBitmap");
    pointer = (PointerFn)GetProcAddress(m, "WinGGetDIBPointer");
    put("WING32.DLL %s\r\n",
        m && create_dc && create_bitmap && pointer ? "loaded" : "missing");
    if (!(m && create_dc && create_bitmap && pointer)) {
        put("done\r\n");
        ExitProcess(1);
    }
    dc = create_dc();
    make.h.biSize = sizeof(BITMAPINFOHEADER);
    make.h.biWidth = 37;
    make.h.biHeight = -11;
    make.h.biPlanes = 1;
    make.h.biBitCount = 8;
    make.h.biCompression = BI_RGB;
    for (i = 0; i < 256; i++) {
        make.colors[i].rgbRed = (BYTE)i;
        make.colors[i].rgbGreen = (BYTE)(255 - i);
        make.colors[i].rgbBlue = (BYTE)(i ^ 0x55);
    }
    bm = create_bitmap(dc, (BITMAPINFO *)&make, &bits);
    put("bitmap 37 x -11: WinGCreateBitmap %s, bits %s\r\n",
        bm ? "a handle" : "0", bits ? "given" : "null");
    fill(&got, 0xCC, sizeof(got));
    p = pointer(bm, (BITMAPINFO *)&got);
    put("  WinGGetDIBPointer: %s\r\n",
        p == bits ? "the bits" : (p ? "another pointer" : "null"));
    header();
    put("  bytes written past the header: up to %d\r\n",
        written(got.colors, sizeof(got.colors)));
    put("  the first color there: %02X %02X %02X %02X\r\n",
        got.colors[0].rgbBlue, got.colors[0].rgbGreen, got.colors[0].rgbRed,
        got.colors[0].rgbReserved);
    plain = CreateBitmap(8, 8, 1, 1, 0);
    fill(&got, 0xCC, sizeof(got));
    p = pointer(plain, (BITMAPINFO *)&got);
    put("a plain bitmap: %s, bytes written: up to %d\r\n",
        p ? "a pointer" : "null", written(&got, sizeof(got)));
    header();
    put("done\r\n");
    ExitProcess(0);
}

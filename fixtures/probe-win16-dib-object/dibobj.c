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

/* What GetObject writes for a plain bitmap, whose bmBits isn't a
   pointer that the program knows. */
static void plain(LPCSTR name, HBITMAP bitmap) {
    static const int sizes[] = {7, 14, 28, 200};
    char line[200];
    int k, n, wrote;
    for (k = 0; k < sizeof sizes / sizeof *sizes; k++) {
        _fmemset(got, 0x55, sizeof got);
        n = GetObject(bitmap, sizes[k], got);
        for (wrote = sizeof got; wrote && got[wrote - 1] == 0x55; wrote--) {}
        for (; wrote > 28 && got[wrote - 1] == 0; wrote--) {}
        wsprintf(line, "%s, size %d: %d, %d bytes and then zeros", name, sizes[k], n, wrote);
        put(line);
        words((wrote + 1) & ~1, NULL);
    }
}

static void plain_bitmaps(void) {
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP bitmap, old;
    put("-- plain bitmaps");
    plain("mono", bitmap = CreateBitmap(37, 5, 1, 1, NULL));
    old = SelectObject(dc, bitmap);
    plain("mono, selected", bitmap);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    plain("4 bits of CreateBitmap", bitmap = CreateBitmap(37, 5, 1, 4, NULL));
    DeleteObject(bitmap);
    plain("8 bits of CreateBitmap", bitmap = CreateBitmap(37, 5, 1, 8, NULL));
    DeleteObject(bitmap);
    plain("compatible", bitmap = CreateCompatibleBitmap(screen, 37, 5));
    old = SelectObject(dc, bitmap);
    plain("compatible, selected", bitmap);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    plain("compatible with a new memory DC", bitmap = CreateCompatibleBitmap(dc, 37, 5));
    DeleteObject(bitmap);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
}

static void font(LPCSTR name, HFONT f) {
    static const int sizes[] = {17, 18, 20, 50, 200};
    char line[200];
    int k, n, wrote;
    for (k = 0; k < sizeof sizes / sizeof *sizes; k++) {
        _fmemset(got, 0x55, sizeof got);
        n = GetObject(f, sizes[k], got);
        for (wrote = sizeof got; wrote && got[wrote - 1] == 0x55; wrote--) {}
        wsprintf(line, "font '%s', size %d: %d, wrote %d", name, sizes[k], n, wrote);
        put(line);
    }
}

static void fonts(void) {
    static const LPCSTR names[] = {"", "A", "Arial", "System", "0123456789012345678901234567890"};
    HFONT f;
    int k;
    put("-- fonts");
    for (k = 0; k < sizeof names / sizeof *names; k++) {
        f = CreateFont(16, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, names[k]);
        font(names[k], f);
        DeleteObject(f);
    }
    font("SYSTEM_FONT's", GetStockObject(SYSTEM_FONT));
}

/* DIB sections with fields of the header that the others leave 0. */
static void fields(LPCSTR name, int bpp, DWORD compression, DWORD used) {
    char line[200];
    void FAR *bits = NULL;
    HBITMAP bitmap;
    DWORD FAR *masks = (DWORD FAR *)info.colors;
    _fmemset(&info, 0, sizeof info);
    info.h.biSize = 40;
    info.h.biWidth = 37;
    info.h.biHeight = 5;
    info.h.biPlanes = 1;
    info.h.biBitCount = bpp;
    info.h.biCompression = compression;
    info.h.biSizeImage = 1000;
    info.h.biXPelsPerMeter = 3000;
    info.h.biYPelsPerMeter = 2000;
    info.h.biClrUsed = used;
    info.h.biClrImportant = used;
    if (compression) {
        masks[0] = bpp == 16 ? 0xF800 : 0xFF0000;
        masks[1] = bpp == 16 ? 0x07E0 : 0x00FF00;
        masks[2] = bpp == 16 ? 0x001F : 0x0000FF;
    }
    bitmap = section(NULL, (BITMAPINFO FAR *)&info, DIB_RGB_COLORS, &bits, 0, 0);
    wsprintf(line, "-- %s: %s", name, (LPSTR)(bitmap ? "made" : "not made"));
    put(line);
    if (!bitmap) return;
    _fmemset(got, 0x55, sizeof got);
    GetObject(bitmap, 84, got);
    words(84, bits);
    DeleteObject(bitmap);
}

/* Sizes that a sound program doesn't pass, in a copy of the program
   started for each, as the call may end that. */
static void odd_size(int k) {
    static const int sizes[] = {-1, (int)0x8000, 0x7FFF, 64};
    char line[200];
    HBITMAP bitmap = CreateBitmap(37, 5, 1, 1, NULL);
    HGLOBAL block = GlobalAlloc(GMEM_FIXED, k < 3 ? 65535 : 1024);
    BYTE FAR *p = (BYTE FAR *)GlobalLock(block);
    WORD i, size = k < 3 ? 65535 : 1024, start = k < 3 ? 0 : 1008;
    int n;
    for (i = 0; i < size; i++) p[i] = 0x55;
    n = GetObject(bitmap, sizes[k], p + start);
    for (i = size; i && p[i - 1] == 0x55; i--) {}
    out = _lcreat("C:\\PRB\\ODD.TXT", 0);
    wsprintf(line, "gives %d, wrote to %u", n, i);
    put(line);
    _lclose(out);
}

static void odd_sizes(void) {
    static const LPCSTR names[] = {"size -1", "size 8000h", "size 7FFFh",
                                   "size 64, 16 bytes before the end of a block of 1024"};
    char line[200], text[60];
    MSG msg;
    OFSTRUCT of;
    DWORD until;
    HFILE in;
    int k, n;
    put("-- odd sizes");
    for (k = 0; k < 4; k++) {
        OpenFile("C:\\PRB\\ODD.TXT", &of, OF_DELETE);
        wsprintf(line, "C:\\PRB\\DIBOBJ.EXE %d", k);
        WinExec(line, SW_SHOWNOACTIVATE);
        until = GetTickCount() + 4000;
        while (GetTickCount() < until)
            while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
        n = 0;
        in = _lopen("C:\\PRB\\ODD.TXT", READ);
        if (in != HFILE_ERROR) {
            n = _lread(in, text, sizeof text - 1);
            _lclose(in);
        }
        text[n > 2 ? n - 2 : 0] = 0;
        wsprintf(line, "%s: %s", (LPSTR)names[k], (LPSTR)(n > 2 ? text : "doesn't return"));
        put(line);
    }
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
    (void)show;
    if (*line) {
        SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
        odd_size(*line - '0');
        return 0;
    }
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
    if (section) {
        fields("8 bits with a size, a resolution and 2 colours", 8, BI_RGB, 2);
        fields("8 bits with a size, a resolution and 256 colours", 8, BI_RGB, 256);
        fields("16 bits with masks", 16, 3, 0);
        fields("32 bits with masks", 32, 3, 0);
        fields("32 bits without masks", 32, BI_RGB, 0);
    }
    plain_bitmaps();
    fonts();
    odd_sizes();
    put("done");
    _lclose(out);
    return 0;
}

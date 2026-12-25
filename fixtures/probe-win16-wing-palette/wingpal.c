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
static char full_name[100];

static HPALETTE CreateHalftonePaletteOf(HMODULE gdi, HDC dc) {
    GdiPalette make = (GdiPalette)GetProcAddress(gdi, "CreateHalftonePalette");
    if (!make) return 0;
    return make(dc);
}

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

/* GetObject's words for a bitmap, with the pointer `bits` named. */
static void object(LPCSTR name, HBITMAP bitmap, void FAR *bits) {
    static const int sizes[] = {14, 54, 200};
    static BYTE b[200];
    char line[250];
    int i, k, n, s, wrote;
    for (s = 0; s < 3; s++) {
        _fmemset(b, 0x55, sizeof b);
        n = GetObject(bitmap, sizes[s], b);
        for (wrote = sizeof b; wrote && b[wrote - 1] == 0x55; wrote--) {}
        for (; wrote > 14 && b[wrote - 1] == 0; wrote--) {}
        k = wsprintf(line, "%s, GetObject size %d: %d:", name, sizes[s], n);
        for (i = 0; i < wrote; i += 2) {
            if (i == 10 && bits && *(void FAR *FAR *)(b + i) == bits) {
                k += wsprintf(line + k, " BITS");
                i += 2;
            } else if (i == 10 && *(void FAR *FAR *)(b + i)) {
                k += wsprintf(line + k, " other");
                i += 2;
            } else
                k += wsprintf(line + k, " %X", *(WORD FAR *)(b + i));
        }
        put(line);
    }
}

/* WinGGetDIBPointer for a handle, with a header. */
static void ask(Pointer pointer, LPCSTR name, HANDLE bitmap, void FAR *bits) {
    char line[200];
    void FAR *p;
    _fmemset(&got, 0x55, sizeof got);
    p = pointer((HBITMAP)bitmap, (BITMAPINFO FAR *)&got);
    wsprintf(line, "%s: WinGGetDIBPointer gives %s", name,
             (LPSTR)(!p ? "0" : bits && p == bits ? "the bits" : "a pointer"));
    put(line);
    header(" header", &got.h);
    wsprintf(line, " colour 0 %08lX", *(DWORD FAR *)&got.colors[0]);
    put(line);
}

/* The bitmaps that WinG didn't make, and handles that aren't one. */
static void more(HINSTANCE wing, HMODULE gdi) {
    typedef HBITMAP (WINAPI *Section)(HDC, BITMAPINFO FAR *, UINT, void FAR *FAR *, DWORD, DWORD);
    MakeBitmap make = (MakeBitmap)GetProcAddress(wing, MAKEINTRESOURCE(1003));
    Pointer pointer = (Pointer)GetProcAddress(wing, MAKEINTRESOURCE(1004));
    Section section = (Section)GetProcAddress(gdi, "CreateDIBSection");
    HDC dc = ((MakeDc)GetProcAddress(wing, MAKEINTRESOURCE(1001)))();
    void FAR *bits = NULL, FAR *first = NULL;
    HBITMAP bitmap, old, other;
    HPALETTE p = CreateHalftonePaletteOf(gdi, NULL);
    put("-- other bitmaps");
    info.h.biHeight = 5;
    info.h.biSizeImage = 1000;
    info.h.biXPelsPerMeter = 3000;
    info.h.biYPelsPerMeter = 2000;
    info.h.biClrUsed = info.h.biClrImportant = 2;
    bitmap = make(dc, (BITMAPINFO FAR *)&info, &first);
    object("WinG's, 2 colours", bitmap, first);
    ask(pointer, "WinG's, 2 colours", bitmap, first);
    old = SelectObject(dc, bitmap);
    object("WinG's, selected", bitmap, first);
    other = CreateCompatibleBitmap(dc, 20, 4);
    object("compatible with WinG's DC", other, NULL);
    ask(pointer, "compatible with WinG's DC", other, NULL);
    DeleteObject(other);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    ask(pointer, "deleted", bitmap, first);
    if (section) {
        info.h.biClrUsed = info.h.biClrImportant = 0;
        bitmap = section(NULL, (BITMAPINFO FAR *)&info, DIB_RGB_COLORS, &bits, 0, 0);
        ask(pointer, "GDI's section", bitmap, bits);
        DeleteObject(bitmap);
    }
    ask(pointer, "no handle", NULL, NULL);
    ask(pointer, "a palette", p, NULL);
    DeleteObject(p);
    DeleteDC(dc);
}

LRESULT CALLBACK _export wing_proc(HWND window, UINT message, WPARAM w, LPARAM l) {
    return DefWindowProc(window, message, w, l);
}

/* Where each entry of a palette goes when it is realized: PALETTEINDEX
   colours drawn on the screen, read back as the screen's bytes. */
static void realize(HDC dc, LPCSTR name, HPALETTE p, BOOL background) {
    static BYTE row[256];
    char line[200];
    HDC memory;
    HBITMAP bitmap, old;
    HPALETTE before = SelectPalette(dc, p, background);
    UINT changed = RealizePalette(dc);
    int i, same = 0, first = -1, last = -1;
    for (i = 0; i < 256; i++) SetPixel(dc, i, 0, PALETTEINDEX(i));
    memory = CreateCompatibleDC(dc);
    bitmap = CreateCompatibleBitmap(dc, 256, 1);
    old = SelectObject(memory, bitmap);
    BitBlt(memory, 0, 0, 256, 1, dc, 0, 0, SRCCOPY);
    SelectObject(memory, old);
    GetBitmapBits(bitmap, 256, row);
    for (i = 0; i < 256; i++) {
        if (row[i] == i) {
            same++;
        } else {
            if (first < 0) first = i;
            last = i;
        }
    }
    wsprintf(line, "%s: %u changed, %d entries at their own index, others from %d to %d", name,
             changed, same, first, last);
    put(line);
    DeleteObject(bitmap);
    DeleteDC(memory);
    SelectPalette(dc, before, TRUE);
}

static void realizing(HINSTANCE instance, HINSTANCE wing, HMODULE gdi) {
    static struct {
        WORD version, count;
        PALETTEENTRY entries[236];
    } full = {0x300, 236};
    static struct {
        WORD version, count;
        PALETTEENTRY entries[256];
    } plain;
    WNDCLASS wc;
    MSG msg;
    HWND window;
    HDC dc;
    HPALETTE all, ours;
    DWORD until;
    int i, n;
    _fmemset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = wing_proc;
    wc.hInstance = instance;
    wc.lpszClassName = "WingPal";
    RegisterClass(&wc);
    window = CreateWindow("WingPal", "", WS_POPUP | WS_VISIBLE, 0, 0, 300, 100, NULL, NULL,
                          instance, NULL);
    SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    until = GetTickCount() + 3000;
    while (GetTickCount() < until) {
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
        if (GetFocus() != window) {
            SetActiveWindow(window);
            SetFocus(window);
        }
    }
    dc = GetDC(window);
    wsprintf(full_name, "-- realizing, in front %d, palette device %d", GetFocus() == window,
             (GetDeviceCaps(dc, RASTERCAPS) & RC_PALETTE) != 0);
    put(full_name);
    if (!(GetDeviceCaps(dc, RASTERCAPS) & RC_PALETTE)) return;
    for (i = 0; i < 236; i++) {
        full.entries[i].peRed = 255 - i;
        full.entries[i].peGreen = i / 2 + 3;
        full.entries[i].peBlue = 7;
        full.entries[i].peFlags = PC_NOCOLLAPSE;
    }
    all = CreatePalette((LOGPALETTE FAR *)&full);
    for (n = 0; n < 3; n++) {
        ours = n == 1 ? CreateHalftonePaletteOf(gdi, dc)
                      : ((Palette)GetProcAddress(wing, MAKEINTRESOURCE(1007)))();
        if (n == 2) {
            plain.version = 0x300;
            plain.count = GetPaletteEntries(ours, 0, 256, plain.entries);
            for (i = 0; i < 256; i++) plain.entries[i].peFlags = 0;
            DeleteObject(ours);
            ours = CreatePalette((LOGPALETTE FAR *)&plain);
        }
        put(n == 2 ? "WinG's without flags" : n ? "GDI's" : "WinG's");
        realize(dc, " in front", ours, FALSE);
        realize(dc, " another palette, 236 colours", all, FALSE);
        realize(dc, " in the background behind it", ours, TRUE);
        realize(dc, " in front again", ours, FALSE);
        DeleteObject(ours);
    }
    ReleaseDC(window, dc);
    DestroyWindow(window);
}

/* CreateHalftonePalette with DCs that aren't the screen's. */
static void contexts(HMODULE gdi, HDC screen) {
    HDC memory = CreateCompatibleDC(screen);
    HPALETTE p;
    char line[200];
    int i, n, k;
    for (i = 0; i < 3; i++) {
        static const LPCSTR names[] = {"no DC", "a memory DC", "a handle that isn't a DC"};
        HDC dc = memory;
        if (i == 0) dc = 0;
        if (i == 2) dc = (HDC)3;
        p = CreateHalftonePaletteOf(gdi, dc);
        n = p ? GetPaletteEntries(p, 0, 256, (PALETTEENTRY FAR *)&got) : 0;
        k = !_fmemcmp(&got, other, 1024);
        wsprintf(line, "CreateHalftonePalette of %s: %d entries%s", (LPSTR)names[i], n,
                 (LPSTR)(!n ? "" : k ? ", the same" : ", others"));
        put(line);
        if (p) DeleteObject(p);
    }
    DeleteDC(memory);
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
        object("WinG's bitmap", bitmap, bits);
        DeleteObject(bitmap);
    }
    bitmap = CreateBitmap(37, 5, 1, 1, NULL);
    _fmemset(&got, 0x55, sizeof got);
    again = pointer(bitmap, (BITMAPINFO FAR *)&got);
    put(again ? "a bitmap of CreateBitmap: a pointer" : "a bitmap of CreateBitmap: 0");
    header("header", &got.h);
    wsprintf(line, "colour 0: %08lX", *(DWORD FAR *)&got.colors[0]);
    put(line);
    DeleteObject(bitmap);
    DeleteDC(dc);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command, int show) {
    char line[200];
    HINSTANCE wing, gdi;
    HDC screen;
    HPALETTE a, b;
    GdiPalette make;
    (void)previous, (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    /* wingpal32.exe starts it with an argument at another depth. */
    out = _lcreat(*command ? "C:\\PRB\\WINGPA16.TXT" : "C:\\PRB\\WINGPAL.TXT", 0);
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
        put(make && (FARPROC)make == GetProcAddress(gdi, MAKEINTRESOURCE(529))
                ? "it is export 529"
                : "it isn't export 529");
        contexts(gdi, screen);
        one(wing, 5);
        one(wing, -5);
        more(wing, gdi);
        realizing(instance, wing, gdi);
    }
    ReleaseDC(NULL, screen);
    put(*command ? "that was the 16-bit side" : "done");
    _lclose(out);
    return 0;
}

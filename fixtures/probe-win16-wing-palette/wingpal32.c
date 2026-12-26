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

/* WinGGetDIBPointer for a handle, with a header. */
static void ask(Pointer pointer, const char *name, HANDLE bitmap, void *bits) {
    char line[200];
    void *p;
    fill();
    p = pointer((HBITMAP)bitmap, (BITMAPINFO *)&got);
    wsprintfA(line, "%s: WinGGetDIBPointer gives %s", name,
              !p ? "0" : bits && p == bits ? "the bits" : "a pointer");
    put(line);
    header(&got.h);
    wsprintfA(line, " colours 0 and 1: %08X %08X", *(DWORD *)&got.colors[0],
              *(DWORD *)&got.colors[1]);
    put(line);
}

/* CreateHalftonePalette for no DC and for a handle that isn't one. */
static void contexts(void) {
    char line[200];
    HPALETTE p;
    palette("GDI32's halftone palette of no DC", CreateHalftonePalette(NULL), a);
    SetLastError(1234);
    p = CreateHalftonePalette((HDC)3);
    wsprintfA(line, "CreateHalftonePalette of a handle that isn't a DC: %s, last error %d",
              p ? "a palette" : "0", GetLastError());
    put(line);
}

static void more(HMODULE wing, Pointer pointer, HDC dc) {
    void *bits = NULL, *first = NULL;
    HBITMAP bitmap, old, other;
    HPALETTE p = CreateHalftonePalette(NULL);
    put(p ? "CreateHalftonePalette of no DC: a palette" : "CreateHalftonePalette of no DC: none");
    info.h.biHeight = 5;
    info.h.biSizeImage = 1000;
    info.h.biXPelsPerMeter = 3000;
    info.h.biYPelsPerMeter = 2000;
    info.h.biClrUsed = info.h.biClrImportant = 2;
    bitmap = ((MakeBitmap)GetProcAddress(wing, "WinGCreateBitmap"))(dc, (BITMAPINFO *)&info,
                                                                    &first);
    ask(pointer, "WinG's, 2 colours", bitmap, first);
    old = SelectObject(dc, bitmap);
    other = CreateCompatibleBitmap(dc, 20, 4);
    ask(pointer, "compatible with WinG's DC", other, NULL);
    DeleteObject(other);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    ask(pointer, "deleted", bitmap, first);
    info.h.biClrUsed = info.h.biClrImportant = 0;
    bitmap = CreateDIBSection(NULL, (BITMAPINFO *)&info, DIB_RGB_COLORS, &bits, NULL, 0);
    ask(pointer, "GDI32's section", bitmap, bits);
    DeleteObject(bitmap);
    ask(pointer, "no handle", NULL, NULL);
    ask(pointer, "a palette", p, NULL);
}

/* The palettes again and the 16-bit program, at 16 bits a pixel. */
static void other_depth(HMODULE wing) {
    static char text[32768];
    static DEVMODEA mode;
    char line[200];
    HANDLE file;
    HDC screen;
    DWORD n = 0;
    LONG result;
    int i;
    mode.dmSize = sizeof mode;
    mode.dmBitsPerPel = 16;
    mode.dmPelsWidth = 640;
    mode.dmPelsHeight = 480;
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    result = ChangeDisplaySettingsA(&mode, 0);
    screen = GetDC(NULL);
    wsprintfA(line, "== a mode of 16 bits: %d, display: %d bits", result,
              GetDeviceCaps(screen, BITSPIXEL));
    put(line);
    palette("GDI32's halftone palette", CreateHalftonePalette(screen), b);
    palette("WING32's halftone palette",
            ((Palette)GetProcAddress(wing, "WinGCreateHalftonePalette"))(), a);
    contexts();
    ReleaseDC(NULL, screen);
    if (GetFileAttributesA("C:\\PRB\\WINGPAL.EXE") != 0xFFFFFFFF) {
        WinExec("C:\\PRB\\WINGPAL.EXE x", SW_SHOWNOACTIVATE);
        for (i = 0; i < 40; i++) {
            Sleep(500);
            file = CreateFileA("C:\\PRB\\WINGPA16.TXT", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0,
                               NULL);
            if (file == INVALID_HANDLE_VALUE) continue;
            ReadFile(file, text, sizeof text, &n, NULL);
            CloseHandle(file);
            if (n > 10 && text[n - 3] == 'e' && text[n - 4] == 'd') break;
        }
        put("the 16-bit side:");
        WriteFile(out, text, n, &n, NULL);
    }
    ChangeDisplaySettingsA(NULL, 0);
}

/* The palettes in a copy of this program started at `bits` a pixel, which
   loads WING32.DLL there. */
static void copy_at(int bits) {
    static DEVMODEA mode;
    static STARTUPINFOA startup;
    PROCESS_INFORMATION process;
    char line[200];
    HDC screen;
    DWORD code = 0;
    LONG result;
    mode.dmSize = sizeof mode;
    mode.dmBitsPerPel = bits;
    mode.dmPelsWidth = 640;
    mode.dmPelsHeight = 480;
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    result = ChangeDisplaySettingsA(&mode, 0);
    screen = GetDC(NULL);
    wsprintfA(line, "== a copy at %d bits: %d, display: %d bits", bits, result,
              GetDeviceCaps(screen, BITSPIXEL));
    put(line);
    ReleaseDC(NULL, screen);
    if (result) return;
    startup.cb = sizeof startup;
    wsprintfA(line, "C:\\PRB\\WINGPA32.EXE copy");
    if (CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &process)) {
        WaitForSingleObject(process.hProcess, 20000);
        GetExitCodeProcess(process.hProcess, &code);
    }
    SetFilePointer(out, 0, NULL, FILE_END);
    wsprintfA(line, "the copy's exit code %d", code);
    put(line);
    ChangeDisplaySettingsA(NULL, 0);
}

static void copy(void) {
    HDC screen = GetDC(NULL);
    HMODULE wing = LoadLibraryA("WING32.DLL");
    out = CreateFileA("C:\\PRB\\WINGPA32.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                      NULL, OPEN_EXISTING, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    palette("GDI32's halftone palette", CreateHalftonePalette(screen), b);
    if (wing)
        palette("WING32's halftone palette",
                ((Palette)GetProcAddress(wing, "WinGCreateHalftonePalette"))(), a);
    contexts();
    CloseHandle(out);
    ExitProcess(7);
}

void start(void) {
    char line[200];
    HMODULE wing;
    HBITMAP bitmap;
    Pointer pointer;
    void *bits = NULL, *again;
    int i;
    HDC screen = GetDC(NULL), dc;
    const char *command = GetCommandLineA();
    if (command[lstrlenA(command) - 1] == 'y') copy();
    out = CreateFileA("C:\\PRB\\WINGPA32.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                      NULL, CREATE_ALWAYS, 0, NULL);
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
        more(wing, pointer, dc);
        contexts();
        other_depth(wing);
        copy_at(16);
        copy_at(24);
        copy_at(32);
    }
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}

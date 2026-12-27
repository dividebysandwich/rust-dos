/* SYSMORE.EXE: more of GetSystemPaletteEntries, GetSystemPaletteUse and
   SetSystemPaletteUse (syspal.c has the first part), on desktops of 16, 32
   and 8 bits: palettes of the program's own in the DC asked, the count
   without a buffer, handles that are no DC, other kinds of DC, each value
   of SetSystemPaletteUse, and the same while 3dfx's Glide 2 has a
   Voodoo3's screen. Writes C:\SYSMORE.TXT. */
#include <windows.h>

typedef void(WINAPI *V0)(void);
typedef int(WINAPI *I1)(int);
typedef int(WINAPI *OPEN)(DWORD, int, int, int, int, int, int);

static HANDLE log;
static PALETTEENTRY screen[256];

static void put(const char *fmt, ...)
{
    char line[900];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG q;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&q, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&q);
        Sleep(20);
    }
}

/* The calls on `dc`, and how its entries differ from the screen's. */
static void ask(const char *what, HDC dc)
{
    static PALETTEENTRY e[256];
    UINT count, few, got, use;
    DWORD error;
    int i, differ = 0, first = -1;
    FillMemory(e, sizeof(e), 0xEE);
    SetLastError(0x1234);
    count = GetSystemPaletteEntries(dc, 0, 256, 0);
    few = GetSystemPaletteEntries(dc, 5, 3, 0);
    got = GetSystemPaletteEntries(dc, 0, 256, e);
    error = GetLastError();
    use = GetSystemPaletteUse(dc);
    for (i = 0; i < 256; i++)
        if (memcmp(&e[i], &screen[i], 4)) {
            differ++;
            if (first < 0)
                first = i;
        }
    put("  %s: count %u, of 3 from 5 %u, entries %u, error %lu, use %u, error %lu\r\n", what, count,
        few, got, error, use, GetLastError());
    if (differ)
        put("    %d differ from the screen's, first %d: %02X%02X%02X/%02X\r\n", differ, first,
            e[first].peRed, e[first].peGreen, e[first].peBlue, e[first].peFlags);
}

static HPALETTE palette(int n)
{
    static struct {
        LOGPALETTE p;
        PALETTEENTRY more[256];
    } l;
    int i;
    l.p.palVersion = 0x300;
    l.p.palNumEntries = (WORD)n;
    for (i = 0; i < n; i++) {
        l.p.palPalEntry[i].peRed = (BYTE)(i + 1);
        l.p.palPalEntry[i].peGreen = (BYTE)(255 - i);
        l.p.palPalEntry[i].peBlue = 77;
        l.p.palPalEntry[i].peFlags = PC_NOCOLLAPSE;
    }
    return CreatePalette(&l.p);
}

static void own(const char *what, HDC dc, int n)
{
    char s[80];
    HPALETTE p = palette(n), old;
    old = SelectPalette(dc, p, FALSE);
    wsprintfA(s, "%s, a palette of %d selected", what, n);
    ask(s, dc);
    put("    RealizePalette %u\r\n", RealizePalette(dc));
    wsprintfA(s, "%s, a palette of %d realized", what, n);
    ask(s, dc);
    SelectPalette(dc, old, FALSE);
    RealizePalette(dc);
    DeleteObject(p);
}

static void uses(const char *what, HDC dc)
{
    static const UINT values[] = {SYSPAL_NOSTATIC, SYSPAL_STATIC, 3, 0, 99, SYSPAL_NOSTATIC,
                                  SYSPAL_STATIC};
    int i;
    for (i = 0; i < 7; i++) {
        UINT r;
        SetLastError(0x1234);
        r = SetSystemPaletteUse(dc, values[i]);
        put("  %s: SetSystemPaletteUse %u gives %u, error %lu, then use %u, count %u\r\n", what,
            values[i], r, GetLastError(), GetSystemPaletteUse(dc),
            GetSystemPaletteEntries(dc, 0, 256, 0));
    }
}

static void glide(HWND win)
{
    HMODULE g = LoadLibraryA("glide2x.dll");
    V0 init = (V0)GetProcAddress(g, "_grGlideInit@0");
    I1 select = (I1)GetProcAddress(g, "_grSstSelect@4");
    OPEN open = (OPEN)GetProcAddress(g, "_grSstWinOpen@28");
    V0 close = (V0)GetProcAddress(g, "_grSstWinClose@0");
    HDC s;
    int ok;
    if (!init || !select || !open || !close) {
        put("  no Glide\r\n");
        return;
    }
    init();
    select(0);
    ok = open((DWORD)win, 7, 0, 0, 0, 2, 0);
    pump(500);
    s = GetDC(0);
    put("  grSstWinOpen %d, now %d bits, caps %04X\r\n", ok, GetDeviceCaps(s, BITSPIXEL),
        GetDeviceCaps(s, RASTERCAPS));
    ask("screen behind Glide", s);
    ReleaseDC(0, s);
    if (ok)
        close();
    pump(500);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int depths[] = {16, 32, 8};
    int i;
    log = CreateFileA("C:\\SYSMORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    for (i = 0; i < 3; i++) {
        static struct {
            BITMAPINFOHEADER h;
            RGBQUAD c[256];
            BYTE bits[64];
        } dib;
        DEVMODEA d;
        HWND w;
        HDC s, m;
        HBITMAP b;
        HPALETTE p;
        ZeroMemory(&d, sizeof(d));
        d.dmSize = sizeof(d);
        d.dmPelsWidth = 800;
        d.dmPelsHeight = 600;
        d.dmBitsPerPel = depths[i];
        d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        ChangeDisplaySettingsA(&d, 0);
        w = CreateWindowExA(0, "STATIC", "sysmore", WS_POPUP | WS_VISIBLE, 0, 0, 200, 100, 0, 0,
                            inst, 0);
        SetForegroundWindow(w);
        pump(1500);
        s = GetDC(0);
        put("%d bits\r\n", GetDeviceCaps(s, BITSPIXEL));
        GetSystemPaletteEntries(s, 0, 256, screen);
        ask("screen", s);
        m = CreateCompatibleDC(s);
        b = CreateCompatibleBitmap(s, 16, 16);
        SelectObject(m, b);
        ask("memory", m);
        own("memory", m, 236);
        ask("deleted DC", (DeleteDC(m), m));
        ask("bitmap", (HDC)b);
        DeleteObject(b);
        p = palette(4);
        ask("palette", (HDC)p);
        DeleteObject(p);
        ask("window's handle", (HDC)w);
        ask("12345678h", (HDC)0x12345678);
        ask("NULL", 0);
        m = CreateICA("DISPLAY", 0, 0, 0);
        ask("information context", m);
        DeleteDC(m);
        m = CreateMetaFileA(0);
        ask("metafile", m);
        DeleteMetaFile(CloseMetaFile(m));
        m = CreateEnhMetaFileA(s, 0, 0, 0);
        ask("enhanced metafile", m);
        DeleteEnhMetaFile(CloseEnhMetaFile(m));
        ZeroMemory(&dib, sizeof(dib));
        dib.h.biSize = sizeof(dib.h);
        dib.h.biWidth = dib.h.biHeight = 8;
        dib.h.biPlanes = 1;
        dib.h.biBitCount = 8;
        m = CreateDCA("DIB", 0, 0, (DEVMODEA *)&dib);
        put("  DIB.DRV's DC %d\r\n", m != 0);
        if (m) {
            ask("DIB.DRV", m);
            DeleteDC(m);
        }
        ReleaseDC(0, s);
        s = GetDC(w);
        ask("window", s);
        own("window", s, 236);
        own("window", s, 4);
        own("window", s, 256);
        uses("window", s);
        SetSystemPaletteUse(s, SYSPAL_NOSTATIC);
        own("window, SYSPAL_NOSTATIC", s, 256);
        SetSystemPaletteUse(s, SYSPAL_STATIC);
        ReleaseDC(w, s);
        uses("NULL", 0);
        s = GetDC(0);
        GetSystemPaletteEntries(s, 0, 256, screen);
        ReleaseDC(0, s);
        glide(w);
        DestroyWindow(w);
    }
    ChangeDisplaySettingsA(0, 0);
    put("done\r\n");
    CloseHandle(log);
    return 0;
}

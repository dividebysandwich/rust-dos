/* SYSPAL.EXE: what GetSystemPaletteEntries and its relatives give on
   desktops of 16, 24, 32 and 8 bits a pixel, on the screen's DC, a
   window's and a memory DC: the result, the last error, and the entries
   written into a buffer filled with EEh. Get Medieval's level editor
   takes the 256 entries as the palette it draws with. Writes
   C:\SYSPAL.TXT. */
#include <windows.h>

static HANDLE log;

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
}

static void entries(const char *what, HDC dc, int all)
{
    static BYTE b[256 * 4];
    UINT r, n;
    int i, j, touched = 0;
    for (i = 0; i < sizeof(b); i++)
        b[i] = 0xEE;
    SetLastError(0x1234);
    n = GetSystemPaletteEntries(dc, 0, 256, 0);
    r = GetSystemPaletteEntries(dc, 0, 256, (PALETTEENTRY *)b);
    for (i = 0; i < 256; i++)
        touched += *(DWORD *)(b + i * 4) != 0xEEEEEEEE;
    put("  %s: count %u, 256 entries %u, error %lu, %d written; caps %04X, size %d, use %u, "
        "realize %u\r\n",
        what, n, r, GetLastError(), touched, GetDeviceCaps(dc, RASTERCAPS),
        GetDeviceCaps(dc, SIZEPALETTE), GetSystemPaletteUse(dc), RealizePalette(dc));
    r = GetSystemPaletteEntries(dc, 250, 20, (PALETTEENTRY *)b);
    n = GetSystemPaletteEntries(dc, 256, 1, (PALETTEENTRY *)b);
    put("    20 from 250: %u, 1 from 256: %u\r\n", r, n);
    if (!all || !touched)
        return;
    GetSystemPaletteEntries(dc, 0, 256, (PALETTEENTRY *)b);
    for (i = 0; i < 256; i += 8) {
        char s[120];
        s[0] = 0;
        for (j = i; j < i + 8; j++)
            wsprintfA(s + lstrlenA(s), " %02X%02X%02X/%02X", b[j * 4], b[j * 4 + 1], b[j * 4 + 2],
                      b[j * 4 + 3]);
        put("    %3d:%s\r\n", i, s);
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const int depths[] = {16, 24, 32, 8};
    int i;
    log = CreateFileA("C:\\SYSPAL.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    for (i = 0; i < 4; i++) {
        DEVMODEA d;
        HWND w;
        HDC s, m;
        LONG r;
        MSG q;
        DWORD end;
        ZeroMemory(&d, sizeof(d));
        d.dmSize = sizeof(d);
        d.dmPelsWidth = 640;
        d.dmPelsHeight = 480;
        d.dmBitsPerPel = depths[i];
        d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        r = ChangeDisplaySettingsA(&d, 0);
        w = CreateWindowExA(0, "STATIC", "syspal", WS_POPUP | WS_VISIBLE, 0, 0, 200, 100, 0, 0,
                            inst, 0);
        end = GetTickCount() + 1500;
        while ((LONG)(end - GetTickCount()) > 0) {
            while (PeekMessageA(&q, 0, 0, 0, PM_REMOVE))
                DispatchMessageA(&q);
            Sleep(20);
        }
        s = GetDC(0);
        put("%d bits: ChangeDisplaySettings %ld, now %d\r\n", depths[i], r,
            GetDeviceCaps(s, BITSPIXEL) * GetDeviceCaps(s, PLANES));
        entries("screen", s, 1);
        m = CreateCompatibleDC(s);
        entries("memory", m, 0);
        DeleteDC(m);
        ReleaseDC(0, s);
        s = GetDC(w);
        entries("window", s, 0);
        ReleaseDC(w, s);
        DestroyWindow(w);
    }
    entries("no DC", 0, 0);
    ChangeDisplaySettingsA(0, 0);
    put("done\r\n");
    CloseHandle(log);
    return 0;
}

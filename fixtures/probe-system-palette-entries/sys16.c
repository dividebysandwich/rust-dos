/* SYS16.EXE: GetSystemPaletteEntries and GetSystemPaletteUse of a 16-bit
   program (GDI.375 and GDI.374) on the desktop it is started on. Writes
   C:\SYS16.TXT. The log is from a desktop of 8 bits. */
#include <windows.h>

static HFILE log;
static UINT was;

static void put(const char FAR *fmt, ...)
{
    char line[300];
    wvsprintf(line, fmt, (const void FAR *)((const char FAR * FAR *)&fmt + 1));
    _lwrite(log, line, lstrlen(line));
}

static void ask(const char FAR *what, HDC dc)
{
    static PALETTEENTRY e[256];
    UINT count, got;
    int i;
    for (i = 0; i < 256; i++)
        e[i].peRed = e[i].peGreen = e[i].peBlue = e[i].peFlags = 0xEE;
    count = GetSystemPaletteEntries(dc, 0, 256, NULL);
    got = GetSystemPaletteEntries(dc, 0, 256, e);
    put("  %s: count %u, entries %u, use %u\r\n", what, count, got, GetSystemPaletteUse(dc));
    for (i = 0; got && i < 256; i += 25)
        put("    %d: %02X%02X%02X/%02X\r\n", i, e[i].peRed, e[i].peGreen, e[i].peBlue,
            e[i].peFlags);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HDC s = GetDC(NULL);
    log = _lcreat("C:\\SYS16.TXT", 0);
    put("%d bits\r\n", GetDeviceCaps(s, BITSPIXEL));
    ask("screen", s);
    ReleaseDC(NULL, s);
    ask("NULL", NULL);
    s = GetDC(NULL);
    was = SetSystemPaletteUse(s, 2);
    put("  SetSystemPaletteUse 2 gives %u, then use %u\r\n", was, GetSystemPaletteUse(s));
    was = SetSystemPaletteUse(s, 1);
    put("  SetSystemPaletteUse 1 gives %u, then use %u\r\n", was, GetSystemPaletteUse(s));
    ReleaseDC(NULL, s);
    put("done\r\n");
    _lclose(log);
    return 0;
}

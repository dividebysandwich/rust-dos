/* What a palette in the background gets on a 256-colour screen once the
   window whose palette was in front is closed, with the calls of Hell Cab
   (1993) and its film player. Each case runs in an instance of its own.
   Log: C:\CLOSEPAL.LOG. */
#include <windows.h>
#include <string.h>

#define DELETED 1    /* the film player's palette is deleted */
#define DESTROYED 2  /* and its window destroyed */
#define NOSTATIC 4   /* SYSPAL_NOSTATIC, as the game */
#define COLLAPSE 8   /* the palettes' flags are 5, not 1 */
#define THIRD 16     /* a third palette is selected in front, not realized */
#define UNREAL 32    /* UnrealizeObject before the game realizes again */
#define SMALL 64     /* the film player's palette has 100 colours */
#define PLAIN 128    /* the game's palette has no flags */
#define FRONT 256    /* the game realizes again without bForceBackground */
#define OWNED 512    /* the film's window is owned by the game's */
#define MINIMIZED 1024 /* and minimized, not destroyed */
#define ANSWERS 2048 /* the game realizes in front on WM_QUERYNEWPALETTE */
static const struct { const char *name; int how; } cases[] = {
    {"as the game", DELETED | DESTROYED | NOSTATIC | THIRD},
    {"no third palette", DELETED | DESTROYED | NOSTATIC},
    {"flags 5", DELETED | DESTROYED | NOSTATIC | COLLAPSE},
    {"SYSPAL_STATIC", DELETED | DESTROYED},
    {"deleted, window stays", DELETED | NOSTATIC},
    {"window closed, palette stays", DESTROYED | NOSTATIC},
    {"both stay", NOSTATIC},
    {"both stay, SYSPAL_STATIC", 0},
    {"UnrealizeObject", DELETED | DESTROYED | NOSTATIC | UNREAL},
    {"film palette of 100", DELETED | DESTROYED | NOSTATIC | SMALL},
    {"film palette of 100, both stay", NOSTATIC | SMALL},
    {"game's palette without flags", DELETED | DESTROYED | NOSTATIC | PLAIN},
    {"without flags, both stay", NOSTATIC | PLAIN},
    {"game in front again", DELETED | DESTROYED | NOSTATIC | FRONT},
    {"as the game, again", DELETED | DESTROYED | NOSTATIC | THIRD},
    {"SYSPAL_STATIC, palette stays", DESTROYED},
    {"owned film window", DELETED | DESTROYED | NOSTATIC | OWNED},
    {"minimized film window", NOSTATIC | MINIMIZED},
    {"game realizes when asked", DELETED | DESTROYED | NOSTATIC | ANSWERS},
};
static HFILE out;
static char text[200];
static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }
static struct { WORD version, n; PALETTEENTRY e[256]; } lp;
static PALETTEENTRY sys[256];

static void colours(int tag, int flags, int n) {
    int i;
    lp.version = 0x300, lp.n = n;
    for (i = 0; i < 256; i++) {
        lp.e[i].peRed = i, lp.e[i].peGreen = tag, lp.e[i].peBlue = 0x5A;
        lp.e[i].peFlags = flags;
    }
}
/* The system palette as runs: a letter for whose colour it is, and the
   colour's number. */
static int whose(int i, int *k) {
    *k = sys[i].peRed;
    if (sys[i].peBlue != 0x5A) return '-';
    return sys[i].peGreen == 0x40 ? 'G' : sys[i].peGreen == 0x80 ? 'N' : sys[i].peGreen == 0xC0 ? 'F' : sys[i].peGreen == 0xE0 ? 'T' : '-';
}
static void dump(const char *when, HDC dc) {
    int i, j, k, m, c;
    GetSystemPaletteEntries(dc, 0, 256, sys);
    wsprintf(text, "  %s:", (LPSTR)when), put(text);
    for (i = 0; i < 256; i = j) {
        c = whose(i, &k);
        for (j = i + 1; j < 256 && whose(j, &m) == c && (c == '-' || m - k == j - i); j++);
        if (c == '-') wsprintf(text, " %d-%d other", i, j - 1);
        else wsprintf(text, " %d-%d %c%d", i, j - 1, c, k);
        put(text);
    }
    put("\r\n");
}
/* The pixel each of the game's colours draws with, for a few of them. */
static void drawn(HDC dc) {
    static const int at[] = {1, 10, 50, 100, 200, 254};
    int i;
    put("  drawn:");
    for (i = 0; i < 6; i++) {
        HBRUSH b = CreateSolidBrush(PALETTEINDEX(at[i])), o = SelectObject(dc, b);
        HDC m = CreateCompatibleDC(dc);
        HBITMAP h = CreateCompatibleBitmap(dc, 2, 2), p;
        BYTE v[4];
        PatBlt(dc, 20, 20, 8, 8, PATCOPY);
        p = SelectObject(m, h);
        BitBlt(m, 0, 0, 2, 2, dc, 20, 20, SRCCOPY);
        SelectObject(m, p);
        GetBitmapBits(h, 4, v);
        wsprintf(text, " %d:%d", at[i], v[0]), put(text);
        DeleteObject(h), DeleteDC(m);
        DeleteObject(SelectObject(dc, o));
    }
    put("\r\n");
}
static BOOL logging, answers;
static HWND game_window, film_window;
static HPALETTE game_palette;
static const char *who(HWND w) {
    return !w ? "none" : w == game_window ? "game" : w == film_window ? "film" : w == GetDesktopWindow() ? "desktop" : "another";
}
long FAR PASCAL __export proc(HWND w, UINT m, WPARAM a, LPARAM b) {
    if (logging && (m == WM_PALETTECHANGED || m == WM_QUERYNEWPALETTE || m == WM_PALETTEISCHANGING))
        {
        wsprintf(text, "  message %X to %s", m, (LPSTR)who(w)), put(text);
        wsprintf(text, ", wParam %s\r\n", (LPSTR)(m == WM_QUERYNEWPALETTE ? "-" : who((HWND)a))), put(text);
    }
    if (answers && m == WM_QUERYNEWPALETTE && w == game_window) {
        HDC dc = GetDC(w);
        HPALETTE old = SelectPalette(dc, game_palette, FALSE);
        UINT n = RealizePalette(dc);
        wsprintf(text, "  game realizes when asked: %u\r\n", n), put(text);
        SelectPalette(dc, old, TRUE);
        ReleaseDC(w, dc);
        return n;
    }
    return DefWindowProc(w, m, a, b);
}
static void pump(int ms) {
    MSG m;
    DWORD t = GetTickCount();
    do
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m);
    while (GetTickCount() - t < ms);
}
static UINT realize(HDC dc, HPALETTE p, BOOL back) {
    HPALETTE old = SelectPalette(dc, p, back);
    UINT n = RealizePalette(dc);
    SelectPalette(dc, old, TRUE);
    return n;
}
static void run(HINSTANCE inst, int how) {
    int flags = how & COLLAPSE ? 5 : 1, saved;
    HWND w, f;
    HDC dc, d;
    HPALETTE game, film, third = 0;
    w = CreateWindow("closepal", "game", WS_POPUP, 0, 0, 640, 480, 0, 0, inst, 0);
    game_window = w;
    ShowWindow(w, SW_SHOW), UpdateWindow(w), SetActiveWindow(w), pump(300);
    logging = TRUE;
    dc = GetDC(w);
    SetSystemPaletteUse(dc, SYSPAL_STATIC);
    colours(0x40, how & PLAIN ? 0 : flags, 256);
    game = CreatePalette((LOGPALETTE *)&lp);
    wsprintf(text, "  game realizes: %u\r\n", realize(dc, game, TRUE)), put(text);
    if (how & NOSTATIC) {
        SetSystemPaletteUse(dc, SYSPAL_NOSTATIC);
        UnrealizeObject(game);
        wsprintf(text, "  game realizes, no static: %u\r\n", realize(dc, game, TRUE)), put(text);
    }
    dump("game", dc);
    if (how & THIRD) {
        colours(0xE0, flags, 256);
        third = CreatePalette((LOGPALETTE *)&lp);
        saved = SaveDC(dc);
        SelectPalette(dc, third, FALSE);
    }
    f = CreateWindow("closepal", "film", 0x80400000, 632, 472, 8, 8, how & OWNED ? w : 0, 0, inst, 0);
    film_window = f;
    ShowWindow(f, SW_SHOWNORMAL), UpdateWindow(f);
    d = GetDC(f);
    colours(0xC0, flags, how & SMALL ? 100 : 256);
    film = CreatePalette((LOGPALETTE *)&lp);
    SaveDC(d);
    SelectPalette(d, film, FALSE);
    wsprintf(text, "  film realizes: %u\r\n", RealizePalette(d)), put(text);
    dump("film", d);
    RestoreDC(d, -1);
    game_palette = game, answers = (how & ANSWERS) != 0;
    ReleaseDC(f, d);
    if (how & DELETED) DeleteObject(film);
    if (how & DESTROYED) DestroyWindow(f);
    if (how & MINIMIZED) ShowWindow(f, SW_MINIMIZE);
    if (third) RestoreDC(dc, saved), DeleteObject(third);
    pump(300);
    dump("after the film", dc);
    if (how & UNREAL) UnrealizeObject(game);
    SelectPalette(dc, game, !(how & FRONT));
    wsprintf(text, "  game realizes: %u\r\n", RealizePalette(dc)), put(text);
    dump("game again", dc);
    drawn(dc);
    if (!(how & PLAIN)) {
        colours(0x80, flags, 256);
        AnimatePalette(game, 1, 254, lp.e + 1);
        dump("game animates", dc);
        AnimatePalette(game, 1, 254, lp.e + 1);
    }
    wsprintf(text, "  game realizes once more: %u\r\n", RealizePalette(dc)), put(text);
    dump("at the end", dc);
    logging = answers = FALSE;
    SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), TRUE);
    SetSystemPaletteUse(dc, SYSPAL_STATIC);
    ReleaseDC(w, dc);
    if (!(how & DELETED)) DeleteObject(film);
    if (!(how & DESTROYED)) DestroyWindow(f);
    DeleteObject(game);
    DestroyWindow(w);
}
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show) {
    WNDCLASS c;
    int n = 0;
    char next[40], self[128];
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = (WNDPROC)proc, c.hInstance = inst, c.lpszClassName = "closepal";
    c.hbrBackground = GetStockObject(BLACK_BRUSH);
    RegisterClass(&c);
    while (*line == ' ') line++;
    for (; *line >= '0' && *line <= '9'; line++) n = 10 * n + *line - '0';
    if (!n) {
        HDC dc = GetDC(0);
        DWORD t = GetTickCount();
        while (GetTickCount() - t < 4000) pump(100);
        out = _lcreat("C:\\CLOSEPAL.LOG", 0);
        wsprintf(text, "version %X, %d bits, caps %X\r\n", LOWORD(GetVersion()), GetDeviceCaps(dc, BITSPIXEL) * GetDeviceCaps(dc, PLANES), GetDeviceCaps(dc, RASTERCAPS));
        put(text);
        ReleaseDC(0, dc);
    } else {
        out = _lopen("C:\\CLOSEPAL.LOG", OF_READWRITE);
        _llseek(out, 0, 2);
        wsprintf(text, "%s\r\n", (LPSTR)cases[n - 1].name), put(text);
        run(inst, cases[n - 1].how);
    }
    if (n == sizeof cases / sizeof cases[0]) put("done\r\n");
    _lclose(out);
    if (n < sizeof cases / sizeof cases[0]) {
        GetModuleFileName(inst, self, sizeof self);
        lstrcat(self, " "), wsprintf(next, "%d", n + 1), lstrcat(self, next);
        /* The next one starts beside this one, which ends first. */
        WinExec(self, SW_SHOW);
    }
    return 0;
}

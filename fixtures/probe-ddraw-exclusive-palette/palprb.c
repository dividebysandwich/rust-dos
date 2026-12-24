/* Which colours the screen has while a program holds DirectDraw's
 * exclusive mode in 8 bits a pixel and another program, or the program
 * itself, realizes a GDI palette.
 *
 * Started without an argument it is the launcher: a window with a green
 * logical palette, which starts itself again as the game ("g"). The game
 * sets 320x200x8 and a red DirectDraw palette, and reads the DAC through
 * ports 3C7h and 3C9h, which Windows 98 lets a program do. */
#define COBJMACROS
#define DIRECTDRAW_VERSION 0x0300
#include <windows.h>
#include <ddraw.h>
#include <intrin.h>

static const char file[] = "C:\\PRB\\PALPRB.TXT";
static const char exe[] = "C:\\PRB\\PALPRB.EXE";
static HPALETTE green, yellow;
static LONG paints, changed, query;

static void line(const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
        OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    WriteFile(h, "\r\n", 2, &n, NULL);
    CloseHandle(h);
}

/* Entries 5, 100 and 200 of the DAC (6 bits a channel) and of the
 * system palette (8 bits). */
static void show(const char *step, long result)
{
    static const int at[3] = { 5, 100, 200 };
    char buf[256];
    int i, n;
    HDC dc = GetDC(NULL);
    n = wsprintfA(buf, "%s: %08lX dac", step, result);
    for (i = 0; i < 3; ++i) {
        int r, g, b;
        __outbyte(0x3C7, (unsigned char)at[i]);
        r = __inbyte(0x3C9);
        g = __inbyte(0x3C9);
        b = __inbyte(0x3C9);
        n += wsprintfA(buf + n, " %02X%02X%02X", r, g, b);
    }
    n += wsprintfA(buf + n, " system");
    for (i = 0; i < 3; ++i) {
        PALETTEENTRY e = { 0xEE, 0xEE, 0xEE, 0 };
        GetSystemPaletteEntries(dc, at[i], 1, &e);
        n += wsprintfA(buf + n, " %02X%02X%02X", e.peRed, e.peGreen, e.peBlue);
    }
    {
        /* How many entries of the system palette changed since the last
         * line of this process. */
        static PALETTEENTRY before[256];
        PALETTEENTRY now[256];
        int changed = 0;
        GetSystemPaletteEntries(dc, 0, 256, now);
        for (i = 0; i < 256; ++i) {
            if (now[i].peRed != before[i].peRed || now[i].peGreen != before[i].peGreen
                || now[i].peBlue != before[i].peBlue)
                ++changed;
            before[i] = now[i];
        }
        n += wsprintfA(buf + n, " changed %d", changed);
    }
    wsprintfA(buf + n, " bpp %d", GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(NULL, dc);
    line(buf);
}

/* 236 colours: 1 green, 2 blue, 3 yellow. */
static HPALETTE make(int channel)
{
    static struct { WORD version, count; PALETTEENTRY e[236]; } p;
    int i;
    p.version = 0x300;
    p.count = 236;
    for (i = 0; i < 236; ++i) {
        BYTE v = (BYTE)(i + 10);
        p.e[i].peRed = channel == 3 ? v : 0;
        p.e[i].peGreen = channel == 1 || channel == 3 ? v : 0;
        p.e[i].peBlue = channel == 2 ? v : 0;
        p.e[i].peFlags = PC_NOCOLLAPSE;
    }
    return CreatePalette((LOGPALETTE *)&p);
}

/* One colour that no other palette here has, which AnimatePalette can
 * change. */
static HPALETTE make_one(void)
{
    LOGPALETTE p;
    p.palVersion = 0x300;
    p.palNumEntries = 1;
    p.palPalEntry[0].peRed = 77;
    p.palPalEntry[0].peGreen = 33;
    p.palPalEntry[0].peBlue = 99;
    p.palPalEntry[0].peFlags = PC_RESERVED;
    return CreatePalette(&p);
}

/* How many entries of the DAC have the colours of the DirectDraw palette
 * `red`, and the first and last that don't. */
static void count_red(const char *step)
{
    char buf[128];
    int i, n = 0, first = -1, last = -1;
    __outbyte(0x3C7, 0);
    for (i = 0; i < 256; ++i) {
        int r = __inbyte(0x3C9), g = __inbyte(0x3C9), b = __inbyte(0x3C9);
        if (r == i >> 2 && !g && !b) {
            ++n;
        } else {
            if (first < 0)
                first = i;
            last = i;
        }
    }
    wsprintfA(buf, "%s: %d of DirectDraw's entries, others from %d to %d", step, n, first, last);
    line(buf);
}

static UINT realize(HWND w, HPALETTE pal)
{
    HDC dc = GetDC(w);
    HPALETTE old = SelectPalette(dc, pal, FALSE);
    UINT n = RealizePalette(dc);
    SelectPalette(dc, old, FALSE);
    ReleaseDC(w, dc);
    return n;
}

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PAINT && green) {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(w, &ps);
        HPALETTE old = SelectPalette(dc, green, FALSE);
        RealizePalette(dc);
        PatBlt(dc, 0, 0, 400, 300, BLACKNESS);
        SelectPalette(dc, old, FALSE);
        EndPaint(w, &ps);
        ++paints;
        return 0;
    }
    if (msg == WM_PALETTECHANGED)
        ++changed;
    if (msg == WM_QUERYNEWPALETTE)
        ++query;
    if (msg == WM_APP) {
        if (!green)
            green = make(1);
        return realize(w, green);
    }
    if (msg == WM_APP + 3)
        return realize(w, yellow);
    if (msg == WM_APP + 1) {
        InvalidateRect(w, NULL, FALSE);
        UpdateWindow(w);
        return paints;
    }
    if (msg == WM_APP + 2)
        return paints << 16 | changed << 8 | query;
    return DefWindowProcA(w, msg, wp, lp);
}

static void pump(int ms)
{
    MSG msg;
    DWORD end = GetTickCount() + ms;
    while ((long)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
        Sleep(10);
    }
}

static long ask(HWND launcher, UINT msg)
{
    DWORD r = 0xFFFFFFFF;
    if (!SendMessageTimeoutA(launcher, msg, 0, 0, SMTO_NORMAL, 5000, &r))
        return -1;
    return (long)r;
}

/* The game goes to the background as it is minimized, and comes back. */
static void away(HWND w, HWND launcher, IDirectDrawSurface *primary)
{
    HRESULT hr;
    ShowWindow(w, SW_MINIMIZE);
    SetForegroundWindow(launcher);
    pump(1500);
    show("minimized", IsIconic(w));
    show("launcher realizes", ask(launcher, WM_APP));
    ShowWindow(w, SW_RESTORE);
    SetForegroundWindow(w);
    pump(1500);
    show("back", GetForegroundWindow() == w);
    hr = IDirectDrawSurface_IsLost(primary);
    show("lost", hr);
    hr = IDirectDrawSurface_Restore(primary);
    show("Restore", hr);
}

typedef HRESULT (WINAPI *Create)(GUID *, IDirectDraw **, IUnknown *);

static void game(void)
{
    static PALETTEENTRY red[256];
    HWND launcher = FindWindowA("PalProbe", "launcher");
    HWND w = CreateWindowExA(0, "PalProbe", "game", WS_POPUP | WS_VISIBLE,
        0, 0, 320, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    Create create = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    IDirectDraw *dd = NULL;
    IDirectDrawSurface *primary = NULL;
    IDirectDrawPalette *pal = NULL;
    DDSURFACEDESC d;
    HRESULT hr;
    HPALETTE blue = make(2);
    int i;
    pump(500);
    show("game before", 0);
    create(NULL, &dd, NULL);
    hr = IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    show("exclusive", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 320, 200, 8);
    show("mode", hr);
    for (i = 0; i < 256; ++i)
        red[i].peRed = (BYTE)i;
    d.dwSize = sizeof(d);
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    hr = IDirectDraw_CreateSurface(dd, &d, &primary, NULL);
    show("primary", hr);
    hr = IDirectDraw_CreatePalette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, red, &pal, NULL);
    hr = IDirectDrawSurface_SetPalette(primary, pal);
    show("SetPalette", hr);
    pump(1500);
    show("after 1.5 s", ask(launcher, WM_APP + 2));
    show("launcher realizes", ask(launcher, WM_APP));
    pump(500);
    show("0.5 s on", ask(launcher, WM_APP + 2));
    show("launcher paints", ask(launcher, WM_APP + 1));
    show("launcher realizes yellow", ask(launcher, WM_APP + 3));
    hr = IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("SetEntries", hr);
    show("game realizes", realize(w, blue));
    hr = IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("SetEntries", hr);
    show("game realizes the same again", realize(w, blue));
    show("launcher realizes yellow again", ask(launcher, WM_APP + 3));
    show("launcher realizes again", ask(launcher, WM_APP));
    hr = IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("SetEntries", hr);
    {
        HDC dc = NULL;
        HPALETTE old;
        hr = IDirectDrawSurface_GetDC(primary, &dc);
        old = SelectPalette(dc, blue, FALSE);
        i = RealizePalette(dc);
        SelectPalette(dc, old, FALSE);
        IDirectDrawSurface_ReleaseDC(primary, dc);
        show("realized on the primary's DC", i);
    }
    hr = IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("SetEntries", hr);
    {
        HPALETTE one = make_one();
        PALETTEENTRY e = { 11, 222, 133, PC_RESERVED };
        HDC dc = GetDC(w);
        HPALETTE old = SelectPalette(dc, one, FALSE);
        count_red("before one entry");
        i = RealizePalette(dc);
        show("one entry realized", i);
        count_red("one entry realized");
        hr = IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
        count_red("SetEntries");
        i = AnimatePalette(one, 0, 1, &e);
        show("AnimatePalette", i);
        count_red("AnimatePalette");
        SelectPalette(dc, old, FALSE);
        ReleaseDC(w, dc);
        hr = IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
        show("SetEntries", hr);
    }
    away(w, launcher, primary);
    show("game realizes", realize(w, blue));
    count_red("game realizes");
    hr = IDirectDrawSurface_SetPalette(primary, pal);
    show("SetPalette", hr);
    hr = IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_NORMAL);
    show("normal", hr);
    hr = IDirectDraw_RestoreDisplayMode(dd);
    pump(500);
    show("mode restored", hr);
    IDirectDrawSurface_Release(primary);
    IDirectDrawPalette_Release(pal);
    IDirectDraw_Release(dd);
    show("released", 0);
    DestroyWindow(w);
}

/* Three colours that no other palette here has: the first and the last can
 * be animated, the one between them can't. */
static HPALETTE make_three(void)
{
    struct { WORD version, count; PALETTEENTRY e[3]; } p;
    int i;
    p.version = 0x300;
    p.count = 3;
    for (i = 0; i < 3; ++i) {
        p.e[i].peRed = (BYTE)(77 + i);
        p.e[i].peGreen = 200;
        p.e[i].peBlue = 99;
        p.e[i].peFlags = i == 1 ? PC_NOCOLLAPSE : PC_RESERVED;
    }
    return CreatePalette((LOGPALETTE *)&p);
}

/* A game that starts before the launcher has realized a palette, so the
 * system palette still has free entries, and that then takes its palette
 * and its primary surface away and sets its mode again. */
static void first_game(void)
{
    static PALETTEENTRY red[256];
    HWND launcher = FindWindowA("PalProbe", "launcher");
    HWND w = CreateWindowExA(0, "PalProbe", "game", WS_POPUP | WS_VISIBLE,
        0, 0, 320, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    Create create = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    IDirectDraw *dd = NULL;
    IDirectDrawSurface *primary = NULL;
    IDirectDrawPalette *pal = NULL;
    DDSURFACEDESC d;
    HPALETTE blue = make(2);
    HRESULT hr;
    int i;
    pump(500);
    create(NULL, &dd, NULL);
    IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    hr = IDirectDraw_SetDisplayMode(dd, 320, 200, 8);
    show("first game, mode", hr);
    for (i = 0; i < 256; ++i)
        red[i].peRed = (BYTE)i;
    d.dwSize = sizeof(d);
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    IDirectDraw_CreateSurface(dd, &d, &primary, NULL);
    IDirectDraw_CreatePalette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, red, &pal, NULL);
    hr = IDirectDrawSurface_SetPalette(primary, pal);
    show("SetPalette", hr);
    show("launcher realizes with entries free", ask(launcher, WM_APP));
    count_red("launcher realizes with entries free");
    IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("launcher realizes again", ask(launcher, WM_APP));
    count_red("launcher realizes again");
    IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("game realizes", realize(w, blue));
    IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("game realizes a new palette of the same colours", realize(w, make(2)));
    count_red("game realizes a new palette of the same colours");
    IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("game realizes the first again", realize(w, blue));
    count_red("game realizes the first again");
    IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    show("game realizes it once more", realize(w, blue));
    count_red("game realizes it once more");
    IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
    hr = IDirectDrawSurface_SetPalette(primary, NULL);
    show("SetPalette(NULL)", hr);
    hr = IDirectDrawSurface_SetPalette(primary, pal);
    show("SetPalette", hr);
    IDirectDrawSurface_Release(primary);
    show("primary released", 0);
    show("game realizes", realize(w, blue));
    hr = IDirectDraw_CreateSurface(dd, &d, &primary, NULL);
    show("primary", hr);
    hr = IDirectDrawSurface_SetPalette(primary, pal);
    show("SetPalette", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 320, 200, 8);
    show("the same mode again", hr);
    show("lost", IDirectDrawSurface_IsLost(primary));
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 8);
    show("another 8-bit mode", hr);
    show("lost", IDirectDrawSurface_IsLost(primary));
    hr = IDirectDrawSurface_Restore(primary);
    show("Restore", hr);
    {
        HPALETTE three = make_three();
        PALETTEENTRY e[3] = {
            { 11, 222, 133, PC_RESERVED }, { 12, 222, 133, PC_RESERVED },
            { 13, 222, 133, PC_RESERVED } };
        HDC dc = GetDC(w);
        HPALETTE old = SelectPalette(dc, three, FALSE);
        show("three entries realized", RealizePalette(dc));
        IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
        i = AnimatePalette(three, 0, 3, e);
        show("AnimatePalette of the first and the third", i);
        count_red("AnimatePalette of the first and the third");
        /* The foreground palette has three entries, so the others are
         * free for one in the background. */
        IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
        show("launcher realizes yellow, most entries free", ask(launcher, WM_APP + 3));
        count_red("launcher realizes yellow, most entries free");
        IDirectDrawPalette_SetEntries(pal, 0, 0, 256, red);
        show("launcher realizes yellow again", ask(launcher, WM_APP + 3));
        count_red("launcher realizes yellow again");
        SelectPalette(dc, old, FALSE);
        ReleaseDC(w, dc);
    }
    IDirectDrawSurface_Release(primary);
    IDirectDrawPalette_Release(pal);
    IDirectDraw_Release(dd);
    pump(500);
    show("released", 0);
    DestroyWindow(w);
}

/* A game that never makes a DirectDraw palette. */
static void gdi_game(void)
{
    HWND launcher = FindWindowA("PalProbe", "launcher");
    HWND w = CreateWindowExA(0, "PalProbe", "game", WS_POPUP | WS_VISIBLE,
        0, 0, 320, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    Create create = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    IDirectDraw *dd = NULL;
    IDirectDrawSurface *primary = NULL;
    DDSURFACEDESC d;
    HRESULT hr;
    HPALETTE blue = make(2);
    pump(500);
    create(NULL, &dd, NULL);
    IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    hr = IDirectDraw_SetDisplayMode(dd, 320, 200, 8);
    show("GDI game, mode", hr);
    d.dwSize = sizeof(d);
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    hr = IDirectDraw_CreateSurface(dd, &d, &primary, NULL);
    show("primary", hr);
    show("game realizes", realize(w, blue));
    pump(1500);
    show("after 1.5 s", 0);
    show("launcher realizes", ask(launcher, WM_APP));
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 8);
    show("another 8-bit mode", hr);
    show("game realizes", realize(w, blue));
    away(w, launcher, primary);
    show("game realizes", realize(w, blue));
    show("once more", realize(w, blue));
    IDirectDrawSurface_Release(primary);
    IDirectDraw_Release(dd);
    pump(500);
    show("released", 0);
    DestroyWindow(w);
}

static void run(char mode)
{
    static STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char cmd[80];
    si.cb = sizeof(si);
    wsprintfA(cmd, "%s %c", exe, mode);
    if (CreateProcessA(exe, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        int i;
        for (i = 0; i < 600 && WaitForSingleObject(pi.hProcess, 0) == WAIT_TIMEOUT; ++i)
            pump(100);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    } else {
        line("no child");
    }
}

static void launch(const char *name)
{
    HWND w = CreateWindowExA(0, "PalProbe", "launcher", WS_POPUP | WS_VISIBLE,
        0, 0, 400, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line(name);
    SetForegroundWindow(w);
    pump(500);
    show("launcher", 0);
    run('g');
    pump(500);
    show("launcher between", 0);
    run('h');
    pump(500);
    show("launcher at the end", 0);
    DestroyWindow(w);
}

void start(void)
{
    static WNDCLASSA wc;
    static DEVMODEA dm;
    const char *cmd = GetCommandLineA();
    while (*cmd && *cmd != ' ')
        ++cmd;
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "PalProbe";
    RegisterClassA(&wc);
    if (*cmd == ' ' && cmd[1] == 'g') {
        game();
        ExitProcess(0);
    }
    if (*cmd == ' ' && cmd[1] == 'h') {
        gdi_game();
        ExitProcess(0);
    }
    if (*cmd == ' ' && cmd[1] == 'f') {
        first_game();
        ExitProcess(0);
    }
    yellow = make(3);
    Sleep(3000);
    {
        HWND w = CreateWindowExA(0, "PalProbe", "launcher", WS_POPUP | WS_VISIBLE,
            0, 0, 400, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
        line("== before the launcher realizes a palette");
        SetForegroundWindow(w);
        pump(500);
        show("launcher", 0);
        run('f');
        DestroyWindow(w);
    }
    launch("== the desktop as it is");
    dm.dmSize = sizeof(dm);
    dm.dmBitsPerPel = 8;
    dm.dmPelsWidth = 640;
    dm.dmPelsHeight = 480;
    dm.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    show("ChangeDisplaySettings", ChangeDisplaySettingsA(&dm, 0));
    pump(1500);
    launch("== a desktop of 256 colours");
    ChangeDisplaySettingsA(NULL, 0);
    pump(1000);
    dm.dmBitsPerPel = 16;
    show("ChangeDisplaySettings", ChangeDisplaySettingsA(&dm, CDS_UPDATEREGISTRY));
    pump(1500);
    launch("== a desktop of 16 bits a pixel");
    ChangeDisplaySettingsA(NULL, 0);
    line("done");
    ExitProcess(0);
}

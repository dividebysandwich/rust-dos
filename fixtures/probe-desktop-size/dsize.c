/* What a program sees of the desktop's size on Windows 95: the screen's
   size, what Windows derives from it, the registry's display settings, a
   CW_USEDEFAULT window and a maximized one, and the same from a Win16
   program (DSIZE16.EXE). Then it changes the screen to 800x600 and then
   to 1024x768 with CDS_UPDATEREGISTRY, and logs it all again after each.
   Writes C:\PRB\PRB.TXT, `done` at the end. */
#include <windows.h>
#include <ddraw.h>

static HANDLE out;

/* ZeroMemory needs it, and there is no C library. */
void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list args;
    va_start(args, fmt);
    n = wvsprintfA(line, fmt, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

static void reg(const char *label, HKEY root, const char *key, const char *name)
{
    HKEY k;
    char data[64];
    DWORD type = 0, size = sizeof(data);
    LONG r = RegOpenKeyExA(root, key, 0, KEY_READ, &k);
    if (r != ERROR_SUCCESS) {
        put("%s %s: open %ld", label, name, r);
        return;
    }
    r = RegQueryValueExA(k, name, NULL, &type, (BYTE *)data, &size);
    if (r == ERROR_SUCCESS && type == REG_SZ)
        put("%s %s: REG_SZ \"%s\"", label, name, data);
    else
        put("%s %s: %ld type %lu size %lu", label, name, r, type, size);
    RegCloseKey(k);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    return DefWindowProcA(w, m, a, b);
}

static void win16(const char *stage, const char *file)
{
    static char buf[4096];
    char cmd[64];
    HANDLE f;
    DWORD n = 0;
    int i;
    UINT r;
    DeleteFileA(file);
    wsprintfA(cmd, "C:\\PRB\\DSIZE16.EXE %s", file);
    r = WinExec(cmd, SW_SHOWNORMAL);
    put("%s win16: WinExec %u", stage, r);
    for (i = 0; i < 100; i++) {
        Sleep(200);
        f = CreateFileA(file, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                        OPEN_EXISTING, 0, NULL);
        if (f == INVALID_HANDLE_VALUE)
            continue;
        ReadFile(f, buf, sizeof(buf) - 1, &n, NULL);
        CloseHandle(f);
        buf[n] = 0;
        if (n >= 6 && lstrcmpA(buf + n - 6, "done\r\n") == 0)
            break;
    }
    if (i == 100) {
        put("%s win16: no complete log", stage);
        return;
    }
    {
        char *p = buf, *e;
        while (*p) {
            e = p;
            while (*e && *e != '\r')
                e++;
            if (*e)
                *e++ = 0;
            if (*e == '\n')
                e++;
            if (*p && lstrcmpA(p, "done") != 0)
                put("%s win16: %s", stage, p);
            p = e;
        }
    }
}


/* EnumDisplaySettings into a DEVMODE of `size` bytes filled with 0xA5
   first, so what Windows writes shows apart from what it leaves. */
static void eds(const char *stage, const char *what, DWORD mode, WORD size)
{
    DEVMODEA dm;
    BOOL r;
    FillMemory(&dm, sizeof(dm), 0xA5);
    dm.dmSize = size;
    dm.dmDriverExtra = 0;
    r = EnumDisplaySettingsA(NULL, mode, &dm);
    put("%s EnumDisplaySettings(%s) size %u = %d: dmSize %u fields %08lx %lux%lu %lu bits %lu Hz",
        stage, what, size, r, dm.dmSize, dm.dmFields, dm.dmPelsWidth, dm.dmPelsHeight,
        dm.dmBitsPerPel, dm.dmDisplayFrequency);
}

static void modes(void)
{
    DEVMODEA dm;
    DWORD i;
    for (i = 0; i < 200; i++) {
        ZeroMemory(&dm, sizeof(dm));
        dm.dmSize = 148;
        if (!EnumDisplaySettingsA(NULL, i, &dm))
            break;
        put("mode %lu: %lux%lu %lu bits %lu Hz fields %08lx", i, dm.dmPelsWidth,
            dm.dmPelsHeight, dm.dmBitsPerPel, dm.dmDisplayFrequency, dm.dmFields);
    }
    put("modes: %lu", i);
}

static void ddraw(const char *stage)
{
    typedef HRESULT (WINAPI *create_fn)(GUID *, LPDIRECTDRAW *, IUnknown *);
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    create_fn create = lib ? (create_fn)GetProcAddress(lib, "DirectDrawCreate") : NULL;
    LPDIRECTDRAW dd = NULL;
    DDSURFACEDESC sd;
    HRESULT r;
    if (!create) {
        put("%s DirectDraw: no DirectDrawCreate", stage);
        return;
    }
    r = create(NULL, &dd, NULL);
    if (r != DD_OK) {
        put("%s DirectDrawCreate = %08lx", stage, r);
        return;
    }
    ZeroMemory(&sd, sizeof(sd));
    sd.dwSize = sizeof(sd);
    r = IDirectDraw_GetDisplayMode(dd, &sd);
    put("%s DirectDraw GetDisplayMode = %08lx: %lux%lu %lu bits", stage, r, sd.dwWidth,
        sd.dwHeight, sd.ddpfPixelFormat.dwRGBBitCount);
    IDirectDraw_Release(dd);
}

/* MM_ISOTROPIC on a screen DC: each window extent, then each viewport
   extent, read back. */
static void ext(const char *stage, const char *what, HDC dc, BOOL ok)
{
    SIZE w, v;
    GetWindowExtEx(dc, &w);
    GetViewportExtEx(dc, &v);
    put("%s MM_ISOTROPIC %s = %d: window %ld,%ld viewport %ld,%ld", stage, what, ok, w.cx, w.cy,
        v.cx, v.cy);
}

static void iso(const char *stage)
{
    /* Wide, tall, negative on either axis or in the window, fractional,
       ties that are exact in floating point (2.5) and ties that are not
       (7.5 as 5*3/2, 1.5 as 3*5/10). */
    static const int c[][4] = {
        {1000, 1000, 800, 600}, {1000, 1000, 600, 800}, {1000, 1000, 1000, 1000},
        {100, 100, -640, 480},  {1000, 500, 300, 300},  {1, 2, 100, 5},
        {1, 2, -100, 5},        {2, 1, 5, 100},          {3, 1, 1, 1000},
        {3, 2, 14, 5},          {5, 10, 2, 3},           {5, 2, 11, 3},
        {320, 200, 4, 81},      {1000, 1000, 300, -200}, {1000, -1000, 800, 600},
        {-1000, 1000, 600, 800}, {1, -2, 100, -5},       {3, 2, -14, -5},
    };
    int i;
    HDC dc;
    SIZE w, v;
    POINT p[2];
    BOOL ok;
    for (i = 0; i < (int)(sizeof(c) / sizeof(c[0])); i++) {
        dc = GetDC(NULL);
        SetMapMode(dc, MM_ISOTROPIC);
        SetWindowExtEx(dc, c[i][0], c[i][1], NULL);
        SetViewportExtEx(dc, c[i][2], c[i][3], NULL);
        GetWindowExtEx(dc, &w);
        GetViewportExtEx(dc, &v);
        put("%s MM_ISOTROPIC window %d,%d viewport %d,%d: window %ld,%ld viewport %ld,%ld", stage,
            c[i][0], c[i][1], c[i][2], c[i][3], w.cx, w.cy, v.cx, v.cy);
        ReleaseDC(NULL, dc);
    }
    /* A viewport fitted to 0 (1 by 1000 on 3 by 1 gives 1 by 0): the
       mapping both ways, then the window set again. */
    dc = GetDC(NULL);
    SetMapMode(dc, MM_ISOTROPIC);
    SetWindowExtEx(dc, 3, 1, NULL);
    SetViewportExtEx(dc, 1, 1000, NULL);
    p[0].x = 3; p[0].y = 1; p[1].x = -6; p[1].y = 7;
    ok = LPtoDP(dc, p, 2);
    put("%s MM_ISOTROPIC 1,0 LPtoDP(3,1 -6,7) = %d: %ld,%ld %ld,%ld", stage, ok, p[0].x, p[0].y,
        p[1].x, p[1].y);
    p[0].x = 3; p[0].y = 1; p[1].x = -6; p[1].y = 7;
    ok = DPtoLP(dc, p, 2);
    put("%s MM_ISOTROPIC 1,0 DPtoLP(3,1 -6,7) = %d: %ld,%ld %ld,%ld", stage, ok, p[0].x, p[0].y,
        p[1].x, p[1].y);
    p[0].x = -3; p[0].y = -1; p[1].x = 0; p[1].y = 0;
    ok = DPtoLP(dc, p, 2);
    put("%s MM_ISOTROPIC 1,0 DPtoLP(-3,-1 0,0) = %d: %ld,%ld %ld,%ld", stage, ok, p[0].x, p[0].y,
        p[1].x, p[1].y);
    ext(stage, "1,0 then SetWindowExtEx(3,1)", dc, SetWindowExtEx(dc, 3, 1, NULL));
    ext(stage, "then SetViewportExtEx(1,1000)", dc, SetViewportExtEx(dc, 1, 1000, NULL));
    /* Another window on the 1 by 0 viewport: a fit would give 0 by 0. */
    ext(stage, "then SetWindowExtEx(3,2)", dc, SetWindowExtEx(dc, 3, 2, NULL));
    ext(stage, "then SetWindowExtEx(1,3)", dc, SetWindowExtEx(dc, 1, 3, NULL));
    ReleaseDC(NULL, dc);
    /* 0 along x: 1000 by 1 on 1 by 3. */
    dc = GetDC(NULL);
    SetMapMode(dc, MM_ISOTROPIC);
    SetWindowExtEx(dc, 1, 3, NULL);
    ext(stage, "window 1,3 SetViewportExtEx(1000,1)", dc, SetViewportExtEx(dc, 1000, 1, NULL));
    p[0].x = 5; p[0].y = 5; p[1].x = -5; p[1].y = -5;
    ok = DPtoLP(dc, p, 2);
    put("%s MM_ISOTROPIC 0,1 DPtoLP(5,5 -5,-5) = %d: %ld,%ld %ld,%ld", stage, ok, p[0].x, p[0].y,
        p[1].x, p[1].y);
    ext(stage, "then SetWindowExtEx(2,3)", dc, SetWindowExtEx(dc, 2, 3, NULL));
    ReleaseDC(NULL, dc);
    /* The extents after a switch back to MM_TEXT and to MM_ISOTROPIC
       again, and MM_ANISOTROPIC's. */
    dc = GetDC(NULL);
    SetMapMode(dc, MM_ANISOTROPIC);
    ext(stage, "MM_ANISOTROPIC's extents", dc, 1);
    SetMapMode(dc, MM_TEXT);
    ext(stage, "MM_TEXT's extents", dc, 1);
    /* Scaling's rounding, where no fit follows: 5 by -5 halved is 2.5 by
       -2.5, 7 by -7 times 2/3 4.67 by -4.67. */
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 5, -5, NULL);
    SetViewportExtEx(dc, 7, -7, NULL);
    ext(stage, "MM_ANISOTROPIC ScaleWindowExtEx(1,2,1,2)", dc,
        ScaleWindowExtEx(dc, 1, 2, 1, 2, NULL));
    ext(stage, "MM_ANISOTROPIC ScaleViewportExtEx(2,3,2,3)", dc,
        ScaleViewportExtEx(dc, 2, 3, 2, 3, NULL));
    ext(stage, "MM_ANISOTROPIC ScaleWindowExtEx(1,-2,-1,2)", dc,
        ScaleWindowExtEx(dc, 1, -2, -1, 2, NULL));
    ext(stage, "MM_ANISOTROPIC ScaleViewportExtEx(1,100,1,100)", dc,
        ScaleViewportExtEx(dc, 1, 100, 1, 100, NULL));
    /* 0 along one axis only. */
    ext(stage, "MM_ANISOTROPIC ScaleViewportExtEx(1,100,1,1)", dc,
        ScaleViewportExtEx(dc, 1, 100, 1, 1, NULL));
    ext(stage, "MM_ANISOTROPIC ScaleWindowExtEx(1,1,1,100)", dc,
        ScaleWindowExtEx(dc, 1, 1, 1, 100, NULL));
    ReleaseDC(NULL, dc);
    /* The 0 axis with a window origin and a negative window extent. */
    dc = GetDC(NULL);
    SetMapMode(dc, MM_ISOTROPIC);
    SetWindowExtEx(dc, 3, -1, NULL);
    SetViewportExtEx(dc, 1, 1000, NULL);
    SetWindowOrgEx(dc, 10, 20, NULL);
    SetViewportOrgEx(dc, 4, 5, NULL);
    p[0].x = 9; p[0].y = 9; p[1].x = 1; p[1].y = 1;
    ok = DPtoLP(dc, p, 2);
    put("%s MM_ISOTROPIC window 3,-1 viewport 1,0 org 10,20 4,5 DPtoLP(9,9 1,1) = %d: %ld,%ld "
        "%ld,%ld", stage, ok, p[0].x, p[0].y, p[1].x, p[1].y);
    p[0].x = 4; p[0].y = 5; p[1].x = 9; p[1].y = 9;
    ok = LPtoDP(dc, p, 2);
    put("%s MM_ISOTROPIC window 3,-1 viewport 1,0 org 10,20 4,5 LPtoDP(4,5 9,9) = %d: %ld,%ld "
        "%ld,%ld", stage, ok, p[0].x, p[0].y, p[1].x, p[1].y);
    ReleaseDC(NULL, dc);
    /* LPtoDP along a 0 axis, y here: the window's y extent 1 or -1, its
       y origin 0 or 20, the viewport's 0 or 5; and the same on a 1 by 1
       MM_ANISOTROPIC viewport for comparison. */
    {
        static const int sy[2] = {1, -1}, wo[2] = {0, 20}, vo[2] = {0, 5};
        static const int ly[5] = {5, 9, 30, -7, 0};
        int a, b, d, k, m;
        for (m = 0; m < 2; m++)
            for (a = 0; a < 2; a++)
                for (b = 0; b < 2; b++)
                    for (d = 0; d < 2; d++) {
                        POINT q[5];
                        dc = GetDC(NULL);
                        if (m == 0) {
                            SetMapMode(dc, MM_ISOTROPIC);
                            SetWindowExtEx(dc, 3, sy[a], NULL);
                            SetViewportExtEx(dc, 1, 1000, NULL);
                        } else {
                            SetMapMode(dc, MM_ANISOTROPIC);
                            SetWindowExtEx(dc, 1, sy[a], NULL);
                            SetViewportExtEx(dc, 1, 1, NULL);
                        }
                        SetWindowOrgEx(dc, 0, wo[b], NULL);
                        SetViewportOrgEx(dc, 0, vo[d], NULL);
                        GetViewportExtEx(dc, &v);
                        for (k = 0; k < 5; k++) {
                            q[k].x = 0;
                            q[k].y = ly[k];
                        }
                        ok = LPtoDP(dc, q, 5);
                        put("%s LPtoDP y %s window y ext %d org %d viewport ext %ld org %d "
                            "(5 9 30 -7 0) = %d: %ld %ld %ld %ld %ld", stage,
                            m ? "MM_ANISOTROPIC" : "MM_ISOTROPIC", sy[a], wo[b], v.cy, vo[d], ok,
                            q[0].y, q[1].y, q[2].y, q[3].y, q[4].y);
                        ReleaseDC(NULL, dc);
                    }
    }
    /* The extents SetMapMode starts with, then the viewport first. */
    dc = GetDC(NULL);
    ext(stage, "SetMapMode", dc, SetMapMode(dc, MM_ISOTROPIC));
    ext(stage, "SetViewportExtEx(800,600)", dc, SetViewportExtEx(dc, 800, 600, NULL));
    ext(stage, "then SetWindowExtEx(1000,1000)", dc, SetWindowExtEx(dc, 1000, 1000, NULL));
    /* A window that is not square after the viewport: a refit gives
       600 by 300. */
    ext(stage, "then SetWindowExtEx(1000,500)", dc, SetWindowExtEx(dc, 1000, 500, NULL));
    ext(stage, "then SetWindowExtEx(1000,1000)", dc, SetWindowExtEx(dc, 1000, 1000, NULL));
    /* Scaling: a refit undoes these ScaleViewportExtEx calls; without
       one the viewport becomes 900 by 600 and then 900 by 300. */
    ext(stage, "ScaleViewportExtEx(3,2,1,1)", dc, ScaleViewportExtEx(dc, 3, 2, 1, 1, NULL));
    ext(stage, "ScaleViewportExtEx(1,1,1,2)", dc, ScaleViewportExtEx(dc, 1, 1, 1, 2, NULL));
    /* 1000/3 is 333.3, 2000/3 666.7: truncated or rounded. */
    ext(stage, "ScaleWindowExtEx(1,1,1,3)", dc, ScaleWindowExtEx(dc, 1, 1, 1, 3, NULL));
    ext(stage, "SetWindowExtEx(1000,1000)", dc, SetWindowExtEx(dc, 1000, 1000, NULL));
    ext(stage, "ScaleWindowExtEx(2,3,1,1)", dc, ScaleWindowExtEx(dc, 2, 3, 1, 1, NULL));
    ReleaseDC(NULL, dc);
}

static void state(const char *stage)
{
    static const struct { int i; const char *n; } m[] = {
        {SM_CXSCREEN, "SM_CXSCREEN"}, {SM_CYSCREEN, "SM_CYSCREEN"},
        {SM_CXFULLSCREEN, "SM_CXFULLSCREEN"}, {SM_CYFULLSCREEN, "SM_CYFULLSCREEN"},
        {SM_CXMAXIMIZED, "SM_CXMAXIMIZED"}, {SM_CYMAXIMIZED, "SM_CYMAXIMIZED"},
        {SM_CXMAXTRACK, "SM_CXMAXTRACK"}, {SM_CYMAXTRACK, "SM_CYMAXTRACK"},
    };
    int i;
    RECT r;
    HDC dc;
    HWND w;
    for (i = 0; i < (int)(sizeof(m) / sizeof(m[0])); i++)
        put("%s GetSystemMetrics(%s) = %d", stage, m[i].n, GetSystemMetrics(m[i].i));
    SystemParametersInfoA(SPI_GETWORKAREA, 0, &r, 0);
    put("%s SPI_GETWORKAREA = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    dc = GetDC(NULL);
    put("%s GetDeviceCaps HORZRES %d VERTRES %d BITSPIXEL %d", stage,
        GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES), GetDeviceCaps(dc, BITSPIXEL));
    put("%s GetDeviceCaps HORZSIZE %d VERTSIZE %d ASPECTX %d ASPECTY %d LOGPIXELSX %d LOGPIXELSY %d",
        stage, GetDeviceCaps(dc, HORZSIZE), GetDeviceCaps(dc, VERTSIZE),
        GetDeviceCaps(dc, ASPECTX), GetDeviceCaps(dc, ASPECTY), GetDeviceCaps(dc, LOGPIXELSX),
        GetDeviceCaps(dc, LOGPIXELSY));
    ReleaseDC(NULL, dc);
    eds(stage, "ENUM_REGISTRY_SETTINGS", ENUM_REGISTRY_SETTINGS, 124);
    eds(stage, "ENUM_REGISTRY_SETTINGS", ENUM_REGISTRY_SETTINGS, 148);
    eds(stage, "ENUM_REGISTRY_SETTINGS", ENUM_REGISTRY_SETTINGS, 156);
    eds(stage, "ENUM_CURRENT_SETTINGS", ENUM_CURRENT_SETTINGS, 148);
    GetWindowRect(GetDesktopWindow(), &r);
    put("%s desktop window = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    GetClientRect(GetDesktopWindow(), &r);
    put("%s desktop client = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    ddraw(stage);
    iso(stage);
    reg(stage, HKEY_CURRENT_CONFIG, "Display\\Settings", "Resolution");
    reg(stage, HKEY_CURRENT_CONFIG, "Display\\Settings", "BitsPerPixel");
    reg(stage, HKEY_LOCAL_MACHINE, "Config\\0001\\Display\\Settings", "Resolution");
    w = CreateWindowExA(0, "DSIZE", "dsize", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT,
                        CW_USEDEFAULT, CW_USEDEFAULT, NULL, NULL, GetModuleHandleA(NULL), NULL);
    GetWindowRect(w, &r);
    put("%s CW_USEDEFAULT window = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    ShowWindow(w, SW_SHOWMAXIMIZED);
    GetWindowRect(w, &r);
    put("%s maximized window = %ld,%ld,%ld,%ld", stage, r.left, r.top, r.right, r.bottom);
    DestroyWindow(w);
}

/* GetDeviceCaps of the screen while DirectDraw holds a mode. */
static void ddmodes(void)
{
    typedef HRESULT (WINAPI *create_fn)(GUID *, LPDIRECTDRAW *, IUnknown *);
    static const DWORD m[][2] = {{320, 240}, {640, 400}, {320, 200}};
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    create_fn create = lib ? (create_fn)GetProcAddress(lib, "DirectDrawCreate") : NULL;
    LPDIRECTDRAW dd = NULL;
    HWND w;
    HRESULT r;
    HDC dc;
    int i;
    if (!create || create(NULL, &dd, NULL) != DD_OK) {
        put("ddmodes: no DirectDraw");
        return;
    }
    w = CreateWindowExA(0, "DSIZE", "dsize", WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, NULL, NULL,
                        GetModuleHandleA(NULL), NULL);
    r = IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    put("ddmodes: SetCooperativeLevel = %08lx", r);
    for (i = 0; i < 3; i++) {
        r = IDirectDraw_SetDisplayMode(dd, m[i][0], m[i][1], 8);
        dc = GetDC(NULL);
        put("ddmodes: SetDisplayMode(%lu,%lu,8) = %08lx: HORZRES %d VERTRES %d HORZSIZE %d VERTSIZE %d",
            m[i][0], m[i][1], r, GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES),
            GetDeviceCaps(dc, HORZSIZE), GetDeviceCaps(dc, VERTSIZE));
        ReleaseDC(NULL, dc);
    }
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_NORMAL);
    IDirectDraw_Release(dd);
    DestroyWindow(w);
    Sleep(2000);
}

static void change_depth(DWORD w, DWORD h, DWORD bits, const char *stage)
{
    DEVMODEA dm;
    LONG r;
    char file[32];
    ZeroMemory(&dm, sizeof(dm));
    dm.dmSize = sizeof(dm);
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    dm.dmPelsWidth = w;
    dm.dmPelsHeight = h;
    if (bits) {
        dm.dmFields |= DM_BITSPERPEL;
        dm.dmBitsPerPel = bits;
    }
    r = ChangeDisplaySettingsA(&dm, CDS_UPDATEREGISTRY);
    put("ChangeDisplaySettings(%s, CDS_UPDATEREGISTRY) = %ld", stage, r);
    Sleep(3000);
    state(stage);
    wsprintfA(file, "C:\\PRB\\P16%lu.TXT", w);
    win16(stage, file);
}

static void change(DWORD w, DWORD h, const char *stage)
{
    change_depth(w, h, 0, stage);
}

void start(void)
{
    WNDCLASSA c;
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    ZeroMemory(&c, sizeof(c));
    c.lpfnWndProc = proc;
    c.hInstance = GetModuleHandleA(NULL);
    c.lpszClassName = "DSIZE";
    RegisterClassA(&c);
    put("GetVersion = %08lx", GetVersion());
    /* With a file C:\PRB\DEPTH24.TXT (WIN.INI's run= line takes no
       arguments): keep 800x600 at 24 bits in the registry for the next
       start, which Windows 95 takes only after a restart, and stop. */
    if (GetFileAttributesA("C:\\PRB\\DEPTH24.TXT") != INVALID_FILE_ATTRIBUTES) {
        DeleteFileA("C:\\PRB\\DEPTH24.TXT");
        DEVMODEA dm;
        ZeroMemory(&dm, sizeof(dm));
        dm.dmSize = sizeof(dm);
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        dm.dmPelsWidth = 800;
        dm.dmPelsHeight = 600;
        dm.dmBitsPerPel = 24;
        put("ChangeDisplaySettings(800x600 24 bits, CDS_UPDATEREGISTRY) = %ld",
            ChangeDisplaySettingsA(&dm, CDS_UPDATEREGISTRY));
        RegFlushKey(HKEY_LOCAL_MACHINE);
        RegFlushKey(HKEY_CURRENT_CONFIG);
        Sleep(10000);
        put("done");
        CloseHandle(out);
        ExitProcess(0);
    }
    state("start");
    win16("start", "C:\\PRB\\P16A.TXT");
    modes();
    change(800, 600, "800x600");
    change(1024, 768, "1024x768");
    change(1152, 864, "1152x864");
    change(1280, 1024, "1280x1024");
    change_depth(800, 600, 16, "800x600 16 bits");
    change_depth(800, 600, 24, "800x600 24 bits");
    change_depth(800, 600, 32, "800x600 32 bits");
    change_depth(800, 600, 8, "back to 800x600");
    ddmodes();
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}

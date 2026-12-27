/* The display modes of an adapter as programs see them: what
   EnumDisplaySettings and DirectDraw's EnumDisplayModes list, and what
   DirectDraw's SetDisplayMode and ChangeDisplaySettings make of a few
   sizes. For each mode set: DirectDraw's own mode, the screen's size as
   GetSystemMetrics has it, and the pitch of the primary surface and of
   its back buffer, and the vertical blanks in a second. The list and
   three modes through IDirectDraw7 too, where DDRAW.DLL has it. Writes
   C:\PRB\PRB.TXT, `done` at the end. */
#define DIRECTDRAW_VERSION 0x0700
#define INITGUID
#include <windows.h>
#include <ddraw.h>

static HANDLE out;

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

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    if (m == WM_DISPLAYCHANGE)
        put("  WM_DISPLAYCHANGE %u bits %ux%u", a, LOWORD(b), HIWORD(b));
    return DefWindowProcA(w, m, a, b);
}

static void pump(DWORD ms)
{
    MSG m;
    DWORD end = GetTickCount() + ms;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    }
}

static int count;

static HRESULT CALLBACK mode(DDSURFACEDESC *d, void *ctx)
{
    put("%s %d: %lux%lu %lu bits masks %lx %lx %lx pitch %ld refresh %lu flags %08lx caps %08lx",
        (char *)ctx, count++, d->dwWidth, d->dwHeight, d->ddpfPixelFormat.dwRGBBitCount,
        d->ddpfPixelFormat.dwRBitMask, d->ddpfPixelFormat.dwGBitMask,
        d->ddpfPixelFormat.dwBBitMask, d->lPitch, d->dwRefreshRate, d->dwFlags, d->ddsCaps.dwCaps);
    return DDENUMRET_OK;
}

static void screen(const char *what, IDirectDraw *dd)
{
    DDSURFACEDESC sd;
    DEVMODEA dm;
    HRESULT r;
    ZeroMemory(&sd, sizeof(sd));
    sd.dwSize = sizeof(sd);
    r = IDirectDraw_GetDisplayMode(dd, &sd);
    ZeroMemory(&dm, sizeof(dm));
    dm.dmSize = 148;
    EnumDisplaySettingsA(NULL, ENUM_CURRENT_SETTINGS, &dm);
    put("  %s: DirectDraw %08lx %lux%lu %lu bits pitch %ld; metrics %dx%d; settings %lux%lu %lu bits",
        what, r, sd.dwWidth, sd.dwHeight, sd.ddpfPixelFormat.dwRGBBitCount, sd.lPitch,
        GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), dm.dmPelsWidth,
        dm.dmPelsHeight, dm.dmBitsPerPel);
}

/* How many times WaitForVerticalBlank comes back in about a second. */
static void timing(IDirectDraw *dd)
{
    DWORD blanks = 0, freq = 0, start, now;
    HRESULT f = IDirectDraw_GetMonitorFrequency(dd, &freq);
    HRESULT v = IDirectDraw_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL);
    start = GetTickCount();
    do {
        IDirectDraw_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL);
        blanks++;
        now = GetTickCount();
    } while (now - start < 1000);
    put("  frequency %08lx %lu; WaitForVerticalBlank %08lx, %lu in %lu ms", f, freq, v, blanks,
        now - start);
}

static void set(IDirectDraw *dd, DWORD w, DWORD h, DWORD bpp)
{
    DDSURFACEDESC sd;
    DDSCAPS caps;
    IDirectDrawSurface *front = NULL, *back = NULL;
    HRESULT r = IDirectDraw_SetDisplayMode(dd, w, h, bpp);
    put("SetDisplayMode %lux%lux%lu = %08lx", w, h, bpp, r);
    if (r != DD_OK)
        return;
    pump(300);
    screen("after", dd);
    timing(dd);
    ZeroMemory(&sd, sizeof(sd));
    sd.dwSize = sizeof(sd);
    sd.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    sd.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    sd.dwBackBufferCount = 1;
    r = IDirectDraw_CreateSurface(dd, &sd, &front, NULL);
    put("  primary with a back buffer = %08lx", r);
    if (r == DD_OK) {
        ZeroMemory(&sd, sizeof(sd));
        sd.dwSize = sizeof(sd);
        r = IDirectDrawSurface_GetSurfaceDesc(front, &sd);
        put("  primary %08lx %lux%lu pitch %ld caps %08lx", r, sd.dwWidth, sd.dwHeight, sd.lPitch,
            sd.ddsCaps.dwCaps);
        caps.dwCaps = DDSCAPS_BACKBUFFER;
        if (IDirectDrawSurface_GetAttachedSurface(front, &caps, &back) == DD_OK) {
            ZeroMemory(&sd, sizeof(sd));
            sd.dwSize = sizeof(sd);
            r = IDirectDrawSurface_GetSurfaceDesc(back, &sd);
            put("  back %08lx %lux%lu pitch %ld caps %08lx", r, sd.dwWidth, sd.dwHeight, sd.lPitch,
                sd.ddsCaps.dwCaps);
            r = IDirectDrawSurface_Flip(front, NULL, DDFLIP_WAIT);
            put("  Flip = %08lx", r);
            IDirectDrawSurface_Release(back);
        }
        IDirectDrawSurface_Release(front);
    }
}

static void change(DWORD w, DWORD h, DWORD bpp, IDirectDraw *dd)
{
    DEVMODEA dm;
    LONG r;
    ZeroMemory(&dm, sizeof(dm));
    dm.dmSize = 148;
    dm.dmPelsWidth = w;
    dm.dmPelsHeight = h;
    dm.dmBitsPerPel = bpp;
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    r = ChangeDisplaySettingsA(&dm, CDS_TEST);
    put("ChangeDisplaySettings %lux%lux%lu test = %ld", w, h, bpp, r);
    r = ChangeDisplaySettingsA(&dm, CDS_FULLSCREEN);
    put("ChangeDisplaySettings %lux%lux%lu full screen = %ld", w, h, bpp, r);
    pump(300);
    if (r == 0) {
        screen("after", dd);
        ChangeDisplaySettingsA(NULL, 0);
        pump(300);
    }
}

static HRESULT CALLBACK mode7(DDSURFACEDESC2 *d, void *ctx)
{
    put("DirectDraw 7 %d: %lux%lu %lu bits pitch %ld refresh %lu", count++, d->dwWidth, d->dwHeight,
        d->ddpfPixelFormat.dwRGBBitCount, d->lPitch, d->dwRefreshRate);
    return DDENUMRET_OK;
}

static void seven(HMODULE lib, HWND w)
{
    typedef HRESULT (WINAPI *create_fn)(GUID *, void **, REFIID, IUnknown *);
    create_fn create = (create_fn)GetProcAddress(lib, "DirectDrawCreateEx");
    IDirectDraw7 *dd = NULL;
    HRESULT r;
    if (!create) {
        put("DirectDraw 7: none");
        return;
    }
    r = create(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
    put("DirectDrawCreateEx = %08lx", r);
    if (r != DD_OK)
        return;
    r = IDirectDraw7_SetCooperativeLevel(dd, w,
                                         DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT);
    count = 0;
    r = IDirectDraw7_EnumDisplayModes(dd, 0, NULL, NULL, mode7);
    put("DirectDraw 7 EnumDisplayModes = %08lx, %d", r, count);
    put("DirectDraw 7 400x300x16 = %08lx", IDirectDraw7_SetDisplayMode(dd, 400, 300, 16, 0, 0));
    put("DirectDraw 7 640x480x24 = %08lx", IDirectDraw7_SetDisplayMode(dd, 640, 480, 24, 0, 0));
    put("DirectDraw 7 320x240x32 = %08lx", IDirectDraw7_SetDisplayMode(dd, 320, 240, 32, 0, 0));
    IDirectDraw7_RestoreDisplayMode(dd);
    IDirectDraw7_SetCooperativeLevel(dd, w, DDSCL_NORMAL);
    IDirectDraw7_Release(dd);
    pump(500);
}

void start(void)
{
    typedef HRESULT (WINAPI *create_fn)(GUID *, LPDIRECTDRAW *, IUnknown *);
    static const DWORD sizes[][2] = {
        {320, 200},   {320, 240},   {400, 300},   {512, 384},   {640, 400},   {640, 480},
        {720, 480},   {720, 576},   {800, 600},   {960, 720},   {1024, 768},  {1152, 864},
        {1280, 960},  {1280, 1024}, {1600, 1024}, {1600, 1200}, {1792, 1344}, {1856, 1392},
        {1920, 1080}, {1920, 1200}, {1920, 1440}, {2046, 1536}, {400, 256},   {320, 400},
    };
    static const DWORD depths[] = {8, 16, 24, 32};
    WNDCLASSA c;
    HWND w;
    HMODULE lib;
    create_fn create;
    IDirectDraw *dd = NULL;
    DEVMODEA dm;
    DWORD i, j;
    HRESULT r;
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0,
                      NULL);
    ZeroMemory(&c, sizeof(c));
    c.lpfnWndProc = proc;
    c.hInstance = GetModuleHandleA(NULL);
    c.lpszClassName = "ddmodes";
    c.hbrBackground = GetStockObject(BLACK_BRUSH);
    RegisterClassA(&c);
    w = CreateWindowExA(0, "ddmodes", "ddmodes", WS_POPUP | WS_VISIBLE, 0, 0, 320, 200, NULL, NULL,
                        c.hInstance, NULL);
    pump(2000);
    for (i = 0; i < 300; i++) {
        ZeroMemory(&dm, sizeof(dm));
        dm.dmSize = 148;
        if (!EnumDisplaySettingsA(NULL, i, &dm))
            break;
        put("settings %lu: %lux%lu %lu bits %lu Hz", i, dm.dmPelsWidth, dm.dmPelsHeight,
            dm.dmBitsPerPel, dm.dmDisplayFrequency);
    }
    lib = LoadLibraryA("DDRAW.DLL");
    create = (create_fn)GetProcAddress(lib, "DirectDrawCreate");
    r = create(NULL, &dd, NULL);
    put("DirectDrawCreate = %08lx", r);
    if (r == DD_OK) {
        screen("desktop", dd);
        r = IDirectDraw_EnumDisplayModes(dd, 0, NULL, "normal", mode);
        put("EnumDisplayModes before a level = %08lx, %d", r, count);
        r = IDirectDraw_SetCooperativeLevel(dd, w,
                                            DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT);
        put("SetCooperativeLevel full screen = %08lx", r);
        count = 0;
        r = IDirectDraw_EnumDisplayModes(dd, 0, NULL, "full screen", mode);
        put("EnumDisplayModes full screen = %08lx, %d", r, count);
        r = IDirectDraw_SetCooperativeLevel(
            dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT | DDSCL_ALLOWMODEX);
        put("SetCooperativeLevel with Mode X = %08lx", r);
        count = 0;
        r = IDirectDraw_EnumDisplayModes(dd, 0, NULL, "mode X", mode);
        put("EnumDisplayModes with Mode X = %08lx, %d", r, count);
        r = IDirectDraw_SetCooperativeLevel(dd, w,
                                            DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT);
        for (i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++)
            for (j = 0; j < 4; j++)
                set(dd, sizes[i][0], sizes[i][1], depths[j]);
        IDirectDraw_RestoreDisplayMode(dd);
        IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_NORMAL);
        pump(1000);
        for (i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++)
            for (j = 0; j < 4; j++)
                change(sizes[i][0], sizes[i][1], depths[j], dd);
        IDirectDraw_Release(dd);
        seven(lib, w);
    }
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}

/* DDEARLY.EXE: what a DirectDraw surface in video memory holds when it
   is made and filled before the program shows its first window, in
   DDSCL_NORMAL. Writes C:\PRB\DDEARLY.TXT. No C runtime. */
#define WIN32_LEAN_AND_MEAN
#define CINTERFACE
#include <windows.h>
#include <ddraw.h>

static HANDLE log_file;

static void put(const char *f, ...)
{
    char s[512];
    DWORD n;
    va_list a;
    va_start(a, f);
    n = wvsprintfA(s, f, a);
    va_end(a);
    WriteFile(log_file, s, n, &n, 0);
    FlushFileBuffers(log_file);
}

static void zero(void *p, unsigned n)
{
    volatile char *c = p;
    while (n--)
        *c++ = 0;
}

static void say(const char *when, IDirectDrawSurface *s)
{
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) {
        put("%s: Lock %08X\r\n", when, hr);
        return;
    }
    put("%s: %08X, caps %08X\r\n", when, *(DWORD *)d.lpSurface, d.ddsCaps.dwCaps);
    IDirectDrawSurface_Unlock(s, NULL);
}

static void fill(IDirectDrawSurface *s, DWORD v)
{
    DDSURFACEDESC d;
    DWORD x, y;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    if (FAILED(IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL)))
        return;
    for (y = 0; y < d.dwHeight; y++)
        for (x = 0; x < 16; x++)
            ((DWORD *)((char *)d.lpSurface + y * d.lPitch))[x] = v;
    IDirectDrawSurface_Unlock(s, NULL);
}

void start(void)
{
    IDirectDraw *dd;
    IDirectDrawSurface *s, *p;
    DDSURFACEDESC d;
    HWND w;
    MSG m;
    RECT r = {0, 0, 64, 64};
    HDC dc;
    HRESULT hr;
    log_file = CreateFileA("C:\\PRB\\DDEARLY.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                           CREATE_ALWAYS, 0, 0);
    w = CreateWindowExA(0, "STATIC", "DDEARLY", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    put("DirectDrawCreate %08X\r\n", DirectDrawCreate(0, &dd, 0));
    put("SetCooperativeLevel %08X\r\n", IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_NORMAL));
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    put("primary %08X\r\n", IDirectDraw_CreateSurface(dd, &d, &p, 0));
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    put("surface %08X\r\n", IDirectDraw_CreateSurface(dd, &d, &s, 0));
    fill(s, 0x12345678);
    say("filled", s);
    ShowWindow(w, SW_SHOWNORMAL);
    UpdateWindow(w);
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
    say("window shown", s);
    put("IsLost %08X\r\n", IDirectDrawSurface_IsLost(s));
    hr = IDirectDrawSurface_Blt(p, &r, s, &r, DDBLT_WAIT, 0);
    dc = GetDC(0);
    put("Blt to the screen %08X, its pixel %08X\r\n", hr, GetPixel(dc, 8, 8));
    fill(s, 0x12345678);
    hr = IDirectDrawSurface_Blt(p, &r, s, &r, DDBLT_WAIT, 0);
    put("filled again, Blt %08X, the pixel %08X\r\n", hr, GetPixel(dc, 8, 8));
    put("done\r\n");
    ExitProcess(0);
}

/* DDTEXT.EXE: the pitch of the small system-memory surfaces that Midtown
   Madness draws its race texts on. The game sets a full-screen 640x480
   mode of 16 bits, makes a surface as wide and high as the text with
   IDirectDraw4::CreateSurface, DDSCAPS_SYSTEMMEMORY alone and no pixel
   format, draws on it with GDI, locks it and copies its rows as if each
   were the width times two bytes long. For DirectDraw's interfaces 1, 2
   and 4, in a window on the desktop and then in full-screen modes of 8,
   16 and 32 bits, the probe makes such surfaces 1 to 17 pixels wide and
   a few wider ones, 16 rows high. It logs the caps that the first one
   gets, the pitch that Lock gives (and GetSurfaceDesc's where it
   differs), and where the pixels start modulo 8. The same follows with
   each of the caps in `kinds` added, and without a memory cap. Writes
   C:\PRB\DDTEXT.TXT. Built without the C runtime (build.cmd). */
#define COBJMACROS
#define INITGUID
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static const DWORD wide[] = {54, 66, 98, 130, 350, 351};

static const struct {
    DWORD caps;
    const char *name;
} kinds[] = {
    {DDSCAPS_SYSTEMMEMORY, "SYSTEMMEMORY"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN, "SYSTEMMEMORY OFFSCREENPLAIN"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE, "SYSTEMMEMORY TEXTURE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE, "SYSTEMMEMORY 3DDEVICE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE,
     "SYSTEMMEMORY OFFSCREENPLAIN 3DDEVICE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_OWNDC, "SYSTEMMEMORY OWNDC"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER, "SYSTEMMEMORY ZBUFFER, 16 bits"},
    {DDSCAPS_VIDEOMEMORY, "VIDEOMEMORY"},
    {0, "none"},
};

/* Make a surface `width` by 16 with `caps` through the interface `dd` of
   version `v`, use it as the game does and log its pitch. */
static void surface(void *dd, int v, DWORD width, DWORD caps)
{
    DDSURFACEDESC2 d, g;
    IDirectDrawSurface *s = 0;
    HRESULT hr;
    HDC dc = 0;
    DWORD size = v == 4 ? sizeof(DDSURFACEDESC2) : sizeof(DDSURFACEDESC);
    zero(&d, sizeof d);
    d.dwSize = size;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = width;
    d.dwHeight = 16;
    if (v == 4)
        d.ddsCaps.dwCaps = caps;
    else
        ((DDSURFACEDESC *)&d)->ddsCaps.dwCaps = caps;
    if (caps & DDSCAPS_ZBUFFER && v == 4) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
        d.ddpfPixelFormat.dwFlags = DDPF_ZBUFFER;
        d.ddpfPixelFormat.dwZBufferBitDepth = 16;
        d.ddpfPixelFormat.dwZBitMask = 0xFFFF;
    } else if (caps & DDSCAPS_ZBUFFER) {
        d.dwFlags |= DDSD_ZBUFFERBITDEPTH;
        ((DDSURFACEDESC *)&d)->dwZBufferBitDepth = 16;
    }
    hr = IDirectDraw_CreateSurface((IDirectDraw *)dd, (DDSURFACEDESC *)&d, &s, NULL);
    if (FAILED(hr)) {
        put(" %u:%08X", width, hr);
        return;
    }
    hr = caps & DDSCAPS_ZBUFFER ? 0 : IDirectDrawSurface_GetDC(s, &dc);
    if (caps & DDSCAPS_ZBUFFER) {
        /* Nothing to draw on. */
    } else if (SUCCEEDED(hr)) {
        TextOutA(dc, 0, 0, "1/6", 3);
        IDirectDrawSurface_ReleaseDC(s, dc);
    } else {
        put(" GetDC %08X", hr);
    }
    zero(&g, sizeof g);
    g.dwSize = size;
    IDirectDrawSurface_GetSurfaceDesc(s, (DDSURFACEDESC *)&g);
    if (width == 1)
        put(" gets caps %08X", v == 4 ? g.ddsCaps.dwCaps : ((DDSURFACEDESC *)&g)->ddsCaps.dwCaps);
    zero(&d, sizeof d);
    d.dwSize = size;
    hr = IDirectDrawSurface_Lock(s, NULL, (DDSURFACEDESC *)&d, 0, NULL);
    if (FAILED(hr)) {
        put(" %u:Lock %08X", width, hr);
    } else {
        put(" %u:%u", width, d.lPitch);
        if (g.lPitch != d.lPitch)
            put("(desc %u)", g.lPitch);
        if ((DWORD)d.lpSurface % 8)
            put("(+%u)", (DWORD)d.lpSurface % 8);
        IDirectDrawSurface_Unlock(s, NULL);
    }
    IDirectDrawSurface_Release(s);
}

static void widths(void *dd, int v)
{
    unsigned i, k;
    for (k = 0; k < sizeof kinds / sizeof kinds[0]; k++) {
        put("  IDirectDraw%u, %s:", v, kinds[k].name);
        for (i = 1; i <= 17; i++)
            surface(dd, v, i, kinds[k].caps);
        for (i = 0; i < sizeof wide / sizeof wide[0]; i++)
            surface(dd, v, wide[i], kinds[k].caps);
        put("\r\n");
    }
}

static void all(IDirectDraw *dd)
{
    static const GUID *const iids[] = {&IID_IDirectDraw2, &IID_IDirectDraw4};
    void *o;
    int i;
    widths(dd, 1);
    for (i = 0; i < 2; i++) {
        o = 0;
        if (FAILED(IDirectDraw_QueryInterface(dd, iids[i], &o)) || !o) {
            put("  no IDirectDraw%u\r\n", i ? 4 : 2);
            continue;
        }
        widths(o, i ? 4 : 2);
        IDirectDraw_Release((IDirectDraw *)o);
    }
}

void start(void)
{
    typedef HRESULT(WINAPI * Create)(GUID *, IDirectDraw **, IUnknown *);
    static const DWORD depths[] = {8, 16, 32};
    IDirectDraw *dd = 0;
    HWND hwnd;
    HRESULT hr;
    Create create_dd;
    unsigned i;
    HKEY key;
    char version[64];
    DWORD size = sizeof version, type;
    HDC screen = GetDC(0);

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDTEXT.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    version[0] = 0;
    if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &key) == 0) {
        RegQueryValueExA(key, "Version", 0, &type, (BYTE *)version, &size);
        RegCloseKey(key);
    }
    put("DirectX %s, desktop %u bits\r\n", version, GetDeviceCaps(screen, BITSPIXEL));
    ReleaseDC(0, screen);
    create_dd = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hwnd = CreateWindowExA(0, "STATIC", "DDTEXT", WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create_dd ? create_dd(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (SUCCEEDED(hr)) {
        hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
        put("window, SetCooperativeLevel %08X\r\n", hr);
        if (SUCCEEDED(hr))
            all(dd);
        hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        for (i = 0; SUCCEEDED(hr) && i < 3; i++) {
            HRESULT mode = IDirectDraw_SetDisplayMode(dd, 640, 480, depths[i]);
            put("full screen, 640x480, %u bits, SetDisplayMode %08X\r\n", depths[i], mode);
            if (SUCCEEDED(mode))
                all(dd);
        }
        IDirectDraw_RestoreDisplayMode(dd);
        IDirectDraw_Release(dd);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}

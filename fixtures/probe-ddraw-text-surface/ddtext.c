/* DDTEXT.EXE: the pitch of the small system-memory surfaces that Midtown
   Madness draws its race texts on. The game sets a full-screen 640x480
   mode of 16 bits, makes a surface as wide and high as the text with
   IDirectDraw4::CreateSurface, DDSCAPS_SYSTEMMEMORY alone and no pixel
   format, draws on it with GDI, locks it and copies its rows as if each
   were the width times two bytes long. For DirectDraw's interfaces 1, 2,
   4 and 7, in a window on the desktop and then in full-screen modes of 8,
   16, 24 and 32 bits, the probe makes such surfaces 1 to 17 pixels wide
   and a few wider ones, 16 rows high. It logs the caps that the first one
   gets, the pitch that Lock gives (and GetSurfaceDesc's where it
   differs), and where the pixels start modulo 8. The same follows with
   each of the caps in `kinds` added, and without a memory cap. Through
   interfaces 4 and 7 it also gives the surface a pixel format, and gives
   surfaces memory with SetSurfaceDesc (`gifts`). Writes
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

static unsigned char memory[1600 * 16];

static const struct {
    DWORD caps;
    const char *name;
    DWORD z;
} kinds[] = {
    {DDSCAPS_SYSTEMMEMORY, "SYSTEMMEMORY"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN, "SYSTEMMEMORY OFFSCREENPLAIN"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE, "SYSTEMMEMORY TEXTURE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE, "SYSTEMMEMORY 3DDEVICE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE,
     "SYSTEMMEMORY OFFSCREENPLAIN 3DDEVICE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_OWNDC, "SYSTEMMEMORY OWNDC"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE | DDSCAPS_OWNDC, "SYSTEMMEMORY 3DDEVICE OWNDC"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_BACKBUFFER, "SYSTEMMEMORY BACKBUFFER"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER, "SYSTEMMEMORY ZBUFFER, 16 bits", 16},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER, "SYSTEMMEMORY ZBUFFER, 24 bits", 24},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_ZBUFFER, "SYSTEMMEMORY ZBUFFER, 32 bits", 32},
    {DDSCAPS_VIDEOMEMORY, "VIDEOMEMORY"},
    {0, "none"},
};

static const struct {
    DWORD flags;
    const char *name;
} gifts[] = {
    {DDSD_LPSURFACE, "memory"},
    {DDSD_LPSURFACE | DDSD_PITCH, "memory, a pitch of 1600"},
    {DDSD_LPSURFACE | DDSD_WIDTH | DDSD_HEIGHT, "memory, its size"},
    {DDSD_LPSURFACE | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH, "memory, its size, a pitch of 1600"},
    {DDSD_LPSURFACE | DDSD_PIXELFORMAT, "memory, its format"},
};

/* Give `s` memory with SetSurfaceDesc, described by the flags of
   gifts[gift], and log the result and the pitch that Lock gives then. */
static void give(IDirectDrawSurface *s, DWORD width, int gift)
{
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    IDirectDrawSurface_GetSurfaceDesc(s, (DDSURFACEDESC *)&d);
    d.dwFlags = gifts[gift].flags;
    d.lPitch = 1600;
    d.dwWidth = width;
    d.dwHeight = 16;
    d.lpSurface = memory;
    hr = IDirectDrawSurface4_SetSurfaceDesc((IDirectDrawSurface4 *)s, &d, 0);
    if (FAILED(hr)) {
        put(" %u:%08X", width, hr);
        return;
    }
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, (DDSURFACEDESC *)&d, 0, NULL);
    if (FAILED(hr)) {
        put(" %u:Lock %08X", width, hr);
        return;
    }
    put(" %u:%d%s", width, d.lPitch, d.lpSurface == memory ? "" : "(elsewhere)");
    IDirectDrawSurface_Unlock(s, NULL);
}

/* Make a surface `width` by 16 with `caps` through the interface `dd` of
   version `v`, use it as the game does and log its pitch. `z` is a
   z-buffer's bits. `bits` is the pixel format's, or 0 for none. With
   a `gift` of 0 or more, SetSurfaceDesc gives the surface its memory. */
static void surface(void *dd, int v, DWORD width, DWORD caps, DWORD z, DWORD bits, int gift)
{
    DDSURFACEDESC2 d, g;
    IDirectDrawSurface *s = 0;
    HRESULT hr;
    HDC dc = 0;
    DWORD size = v >= 4 ? sizeof(DDSURFACEDESC2) : sizeof(DDSURFACEDESC);
    zero(&d, sizeof d);
    d.dwSize = size;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = width;
    d.dwHeight = 16;
    if (v >= 4)
        d.ddsCaps.dwCaps = caps;
    else
        ((DDSURFACEDESC *)&d)->ddsCaps.dwCaps = caps;
    if (caps & DDSCAPS_ZBUFFER && v >= 4) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
        d.ddpfPixelFormat.dwFlags = DDPF_ZBUFFER;
        d.ddpfPixelFormat.dwZBufferBitDepth = z;
        d.ddpfPixelFormat.dwZBitMask = z == 32 ? 0xFFFFFFFF : (1u << z) - 1;
    } else if (caps & DDSCAPS_ZBUFFER) {
        d.dwFlags |= DDSD_ZBUFFERBITDEPTH;
        ((DDSURFACEDESC *)&d)->dwZBufferBitDepth = z;
    }
    if (bits) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
        d.ddpfPixelFormat.dwFlags = DDPF_RGB | (bits == 8 ? DDPF_PALETTEINDEXED8 : 0);
        d.ddpfPixelFormat.dwRGBBitCount = bits;
        if (bits > 8) {
            d.ddpfPixelFormat.dwRBitMask = bits == 16 ? 0xF800 : 0xFF0000;
            d.ddpfPixelFormat.dwGBitMask = bits == 16 ? 0x07E0 : 0x00FF00;
            d.ddpfPixelFormat.dwBBitMask = bits == 16 ? 0x001F : 0x0000FF;
        }
    }
    hr = IDirectDraw_CreateSurface((IDirectDraw *)dd, (DDSURFACEDESC *)&d, &s, NULL);
    if (FAILED(hr)) {
        put(" %u:%08X", width, hr);
        return;
    }
    if (gift >= 0) {
        give(s, width, gift);
        IDirectDrawSurface_Release(s);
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
        put(" gets caps %08X", v >= 4 ? g.ddsCaps.dwCaps : ((DDSURFACEDESC *)&g)->ddsCaps.dwCaps);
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

static void row(void *dd, int v, unsigned k, DWORD bits, int gift)
{
    unsigned i;
    for (i = 1; i <= 17; i++)
        surface(dd, v, i, kinds[k].caps, kinds[k].z, bits, gift);
    for (i = 0; i < sizeof wide / sizeof wide[0]; i++)
        surface(dd, v, wide[i], kinds[k].caps, kinds[k].z, bits, gift);
    put("\r\n");
}

static void widths(void *dd, int v)
{
    static const DWORD formats[] = {8, 16, 24, 32};
    unsigned i, k;
    for (k = 0; k < sizeof kinds / sizeof kinds[0]; k++) {
        put("  IDirectDraw%u, %s:", v, kinds[k].name);
        row(dd, v, k, 0, -1);
    }
    if (v < 4)
        return;
    for (k = 0; k < 6; k++) {
        for (i = 0; i < 4; i++) {
            put("  IDirectDraw%u, %s, format of %u bits:", v, kinds[k].name, formats[i]);
            row(dd, v, k, formats[i], -1);
        }
        for (i = 0; i < sizeof gifts / sizeof gifts[0]; i++) {
            put("  IDirectDraw%u, %s, SetSurfaceDesc with %s:", v, kinds[k].name, gifts[i].name);
            row(dd, v, k, 0, i);
        }
    }
}

static void all(IDirectDraw *dd)
{
    static const GUID *const iids[] = {&IID_IDirectDraw2, &IID_IDirectDraw4, &IID_IDirectDraw7};
    static const int versions[] = {2, 4, 7};
    void *o;
    int i;
    widths(dd, 1);
    for (i = 0; i < 3; i++) {
        o = 0;
        if (FAILED(IDirectDraw_QueryInterface(dd, iids[i], &o)) || !o) {
            put("  no IDirectDraw%u\r\n", versions[i]);
            continue;
        }
        widths(o, versions[i]);
        IDirectDraw_Release((IDirectDraw *)o);
    }
}

/* Log the version that the file `name` in the system folder has. */
static void file_version(const char *name)
{
    typedef BOOL(WINAPI * Info)(LPCSTR, DWORD, DWORD, void *);
    typedef BOOL(WINAPI * Query)(void *, LPCSTR, void **, UINT *);
    HMODULE lib = LoadLibraryA("VERSION.DLL");
    Info info = (Info)GetProcAddress(lib, "GetFileVersionInfoA");
    Query query = (Query)GetProcAddress(lib, "VerQueryValueA");
    VS_FIXEDFILEINFO *v;
    UINT n;
    if (info && query && info(name, 0, sizeof memory, memory) && query(memory, "\\", (void **)&v, &n))
        put("%s %u.%u.%u.%u\r\n", name, HIWORD(v->dwFileVersionMS), LOWORD(v->dwFileVersionMS),
            HIWORD(v->dwFileVersionLS), LOWORD(v->dwFileVersionLS));
    else
        put("%s: none\r\n", name);
}

void start(void)
{
    typedef HRESULT(WINAPI * Create)(GUID *, IDirectDraw **, IUnknown *);
    static const DWORD depths[] = {8, 16, 24, 32};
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
    file_version("DDRAW.DLL");
    file_version("3DFX32V3.DLL");
    file_version("3DFX16V3.DRV");
    file_version("S3V.DRV");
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
        for (i = 0; SUCCEEDED(hr) && i < 4; i++) {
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

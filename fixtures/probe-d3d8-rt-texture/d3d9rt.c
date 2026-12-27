/* Direct3D 9 render-target formats (#4837), the questions d3drt.c asks
 * Direct3D 8: for each D3DFORMAT, what CheckDeviceFormat answers for D3DUSAGE_RENDERTARGET on a texture and
 * on a surface, and what CreateTexture, CreateCubeTexture and
 * CreateRenderTarget return for that format with that usage, beside
 * CreateTexture without it. Runs on the HAL device in a full-screen
 * 640x480 mode of 16 and then of 32 bits a pixel, where the adapter
 * takes it. A windowed program with no C runtime; its log is
 * C:\PRB\D3D9RT.TXT, flushed after each line, ending with "done". */
#define COBJMACROS
#include <windows.h>
#include <d3d9.h>
#include <stdarg.h>

typedef IDirect3D9 *(WINAPI *CREATE9)(UINT);

static HANDLE out;
static HWND win;

void *memset(void *d, int c, unsigned n)
{
    char *p = d;
    while (n--)
        *p++ = (char)c;
    return d;
}

static void say(const char *text, ...)
{
    char line[512];
    va_list args;
    DWORD n;

    va_start(args, text);
    n = wvsprintfA(line, text, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

static const char *hr_name(HRESULT hr)
{
    switch ((DWORD)hr) {
    case D3D_OK: return "D3D_OK";
    case D3DERR_INVALIDCALL: return "INVALIDCALL";
    case D3DERR_NOTAVAILABLE: return "NOTAVAILABLE";
    case D3DERR_OUTOFVIDEOMEMORY: return "OUTOFVIDEOMEMORY";
    case E_OUTOFMEMORY: return "E_OUTOFMEMORY";
    case D3DERR_WRONGTEXTUREFORMAT: return "WRONGTEXTUREFORMAT";
    case D3DERR_UNSUPPORTEDCOLOROPERATION: return "UNSUPPORTEDCOLOROP";
    case D3DERR_DRIVERINTERNALERROR: return "DRIVERINTERNALERROR";
    case D3DERR_DEVICELOST: return "DEVICELOST";
    }
    return "other";
}

static void hr_say(char *buf, HRESULT hr)
{
    wsprintfA(buf, "%s(%08lX)", hr_name(hr), (DWORD)hr);
}

/* The formats asked about, by number and name. */
static const struct {
    DWORD fmt;
    const char *name;
} formats[] = {
    {20, "R8G8B8"}, {21, "A8R8G8B8"}, {22, "X8R8G8B8"},
    {23, "R5G6B5"}, {24, "X1R5G5B5"}, {25, "A1R5G5B5"},
    {26, "A4R4G4B4"}, {27, "R3G3B2"}, {28, "A8"},
    {29, "A8R3G3B2"}, {30, "X4R4G4B4"}, {40, "A8P8"},
    {41, "P8"}, {50, "L8"}, {51, "A8L8"}, {52, "A4L4"},
    {60, "V8U8"}, {61, "L6V5U5"}, {62, "X8L8V8U8"},
    {63, "Q8W8V8U8"}, {64, "V16U16"}, {65, "W11V11U10"},
    {MAKEFOURCC('U', 'Y', 'V', 'Y'), "UYVY"},
    {MAKEFOURCC('Y', 'U', 'Y', '2'), "YUY2"},
    {MAKEFOURCC('D', 'X', 'T', '1'), "DXT1"},
    {MAKEFOURCC('D', 'X', 'T', '3'), "DXT3"},
    {MAKEFOURCC('D', 'X', 'T', '5'), "DXT5"},
};

#define SENTINEL ((void *)0x12345678)

static const char *out_state(void *p)
{
    if (p == NULL)
        return "null";
    if (p == SENTINEL)
        return "untouched";
    return "set";
}

/* CreateTexture(256, 256, 1, usage, fmt, pool): its result, what it
   left in the out pointer, and the level's description where it made
   one. */
static void texture(IDirect3DDevice9 *dev, DWORD usage, DWORD fmt,
                    D3DPOOL pool, const char *what)
{
    IDirect3DTexture9 *t = SENTINEL;
    D3DSURFACE_DESC d;
    char h[64];
    HRESULT hr;

    hr = IDirect3DDevice9_CreateTexture(dev, 256, 256, 1, usage, fmt, pool, &t, NULL);
    hr_say(h, hr);
    if (SUCCEEDED(hr) && t != NULL && t != SENTINEL) {
        memset(&d, 0, sizeof d);
        IDirect3DTexture9_GetLevelDesc(t, 0, &d);
        say("    %s %s out %s level fmt %lu usage %lX pool %lu", what, h,
            out_state(t), (DWORD)d.Format, d.Usage, (DWORD)d.Pool);
        IDirect3DTexture9_Release(t);
    } else {
        say("    %s %s out %s", what, h, out_state(t));
    }
}

static void one_format(IDirect3D9 *d3d, IDirect3DDevice9 *dev,
                       D3DFORMAT display, DWORD fmt, const char *name)
{
    IDirect3DCubeTexture9 *c = SENTINEL;
    IDirect3DSurface9 *s = SENTINEL;
    char a[64], b[64], t[64];
    HRESULT hr;

    hr_say(a, IDirect3D9_CheckDeviceFormat(d3d, 0, D3DDEVTYPE_HAL, display,
                                           D3DUSAGE_RENDERTARGET,
                                           D3DRTYPE_TEXTURE, fmt));
    hr_say(b, IDirect3D9_CheckDeviceFormat(d3d, 0, D3DDEVTYPE_HAL, display,
                                           D3DUSAGE_RENDERTARGET,
                                           D3DRTYPE_SURFACE, fmt));
    hr_say(t, IDirect3D9_CheckDeviceFormat(d3d, 0, D3DDEVTYPE_HAL, display, 0,
                                           D3DRTYPE_TEXTURE, fmt));
    say("  %s (%lu)", name, fmt);
    say("    check rt texture %s rt surface %s texture %s", a, b, t);
    texture(dev, D3DUSAGE_RENDERTARGET, fmt, D3DPOOL_DEFAULT, "tex rt default");
    texture(dev, D3DUSAGE_RENDERTARGET, fmt, D3DPOOL_MANAGED, "tex rt managed");
    texture(dev, 0, fmt, D3DPOOL_DEFAULT, "tex plain default");
    hr = IDirect3DDevice9_CreateCubeTexture(dev, 256, 1, D3DUSAGE_RENDERTARGET,
                                            fmt, D3DPOOL_DEFAULT, &c, NULL);
    hr_say(a, hr);
    say("    cube rt default %s out %s", a, out_state(c));
    if (SUCCEEDED(hr) && c != NULL && c != SENTINEL)
        IDirect3DCubeTexture9_Release(c);
    hr = IDirect3DDevice9_CreateRenderTarget(dev, 256, 256, fmt,
                                             D3DMULTISAMPLE_NONE, 0, FALSE,
                                             &s, NULL);
    hr_say(a, hr);
    say("    render target %s out %s", a, out_state(s));
    if (SUCCEEDED(hr) && s != NULL && s != SENTINEL)
        IDirect3DSurface9_Release(s);
}

static void mode(IDirect3D9 *d3d, D3DFORMAT display, const char *name)
{
    D3DPRESENT_PARAMETERS pp;
    IDirect3DDevice9 *dev = NULL;
    char h[64];
    HRESULT hr;
    unsigned i;

    say("== full screen 640x480 %s", name);
    hr = IDirect3D9_CheckDeviceType(d3d, 0, D3DDEVTYPE_HAL, display, display,
                                    FALSE);
    hr_say(h, hr);
    say("CheckDeviceType %s", h);
    memset(&pp, 0, sizeof pp);
    pp.BackBufferWidth = 640;
    pp.BackBufferHeight = 480;
    pp.BackBufferFormat = display;
    pp.BackBufferCount = 1;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.hDeviceWindow = win;
    pp.Windowed = FALSE;
    pp.EnableAutoDepthStencil = TRUE;
    pp.AutoDepthStencilFormat = D3DFMT_D16;
    pp.FullScreen_RefreshRateInHz = 0; /* D3DPRESENT_RATE_DEFAULT */
    pp.PresentationInterval = D3DPRESENT_INTERVAL_DEFAULT;
    hr = IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, win,
                                 D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp,
                                 &dev);
    hr_say(h, hr);
    say("CreateDevice %s", h);
    if (FAILED(hr)) {
        /* Again without the depth buffer. */
        pp.EnableAutoDepthStencil = FALSE;
        pp.AutoDepthStencilFormat = 0;
        dev = NULL;
        hr = IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, win,
                                     D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp,
                                     &dev);
        hr_say(h, hr);
        say("CreateDevice without a depth buffer %s", h);
    }
    if (FAILED(hr) || dev == NULL)
        return;
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++)
        one_format(d3d, dev, display, formats[i].fmt, formats[i].name);
    IDirect3DDevice9_Release(dev);
}

/* What the adapter answers without a device, for an adapter (display)
   format of 16 and of 32 bits: CheckDeviceType in a window, each
   format's CheckDeviceFormat as a render-target texture and as a plain
   texture, and CheckDepthStencilMatch for the targets against D16 and
   D24X8. */
static const DWORD targets[] = {23, 22, 21};
static const DWORD depths[] = {80, 77};

static void adapter(IDirect3D9 *d3d, D3DFORMAT display, const char *name)
{
    char a[64], b[64];
    unsigned i, j;

    say("== adapter format %s", name);
    for (i = 0; i < 3; i++) {
        hr_say(a, IDirect3D9_CheckDeviceType(d3d, 0, D3DDEVTYPE_HAL, display,
                                             targets[i], TRUE));
        say("CheckDeviceType windowed back %lu %s", targets[i], a);
    }
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
        hr_say(a, IDirect3D9_CheckDeviceFormat(d3d, 0, D3DDEVTYPE_HAL, display,
                                               D3DUSAGE_RENDERTARGET,
                                               D3DRTYPE_TEXTURE,
                                               formats[i].fmt));
        hr_say(b, IDirect3D9_CheckDeviceFormat(d3d, 0, D3DDEVTYPE_HAL, display, 0,
                                               D3DRTYPE_TEXTURE,
                                               formats[i].fmt));
        say("  %s (%lu) check rt texture %s texture %s", formats[i].name,
            formats[i].fmt, a, b);
    }
    for (i = 0; i < 3; i++)
        for (j = 0; j < 2; j++) {
            hr_say(a, IDirect3D9_CheckDepthStencilMatch(
                          d3d, 0, D3DDEVTYPE_HAL, display, targets[i],
                          depths[j]));
            say("CheckDepthStencilMatch target %lu depth %lu %s", targets[i],
                depths[j], a);
        }
}

/* Full-screen CreateDevice with back buffers the card may not have, and
   one with too many back buffers: what each answers. */
static void creates(IDirect3D9 *d3d)
{
    static const struct {
        DWORD fmt, count;
    } cases[] = {{21, 1}, {24, 1}, {0x12345, 1}, {22, 5}, {23, 5}};
    D3DPRESENT_PARAMETERS pp;
    IDirect3DDevice9 *dev;
    char h[64];
    unsigned i;

    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        memset(&pp, 0, sizeof pp);
        pp.BackBufferWidth = 640;
        pp.BackBufferHeight = 480;
        pp.BackBufferFormat = cases[i].fmt;
        pp.BackBufferCount = cases[i].count;
        pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
        pp.hDeviceWindow = win;
        pp.Windowed = FALSE;
        dev = NULL;
        hr_say(h, IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, win,
                                          D3DCREATE_SOFTWARE_VERTEXPROCESSING,
                                          &pp, &dev));
        say("CreateDevice full screen back %lu count %lu %s", cases[i].fmt,
            cases[i].count, h);
        if (dev != NULL)
            IDirect3DDevice9_Release(dev);
    }
}

/* The modes of each display format, and CheckDeviceFormatConversion
   between the 16- and 32-bit formats. */
static void lists(IDirect3D9 *d3d)
{
    static const DWORD f[] = {23, 22, 21};
    char h[64];
    unsigned i, j;

    for (i = 0; i < 2; i++)
        say("GetAdapterModeCount %lu: %u", f[i],
            IDirect3D9_GetAdapterModeCount(d3d, 0, f[i]));
    for (i = 0; i < 3; i++)
        for (j = 0; j < 3; j++) {
            hr_say(h, IDirect3D9_CheckDeviceFormatConversion(
                          d3d, 0, D3DDEVTYPE_HAL, f[i], f[j]));
            say("CheckDeviceFormatConversion %lu to %lu %s", f[i], f[j], h);
        }
}

static void versions(IDirect3D9 *d3d)
{
    OSVERSIONINFOA v;
    D3DADAPTER_IDENTIFIER9 id;
    D3DDISPLAYMODE m;

    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu build %lu", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF);
    memset(&id, 0, sizeof id);
    if (SUCCEEDED(IDirect3D9_GetAdapterIdentifier(d3d, 0, 0,
                                                  &id))) {
        id.Description[MAX_DEVICE_IDENTIFIER_STRING - 1] = 0;
        id.Driver[MAX_DEVICE_IDENTIFIER_STRING - 1] = 0;
        say("adapter %s driver %s %lu.%lu.%lu.%lu", id.Description, id.Driver,
            (DWORD)(id.DriverVersion.HighPart >> 16),
            (DWORD)(id.DriverVersion.HighPart & 0xFFFF),
            (DWORD)(id.DriverVersion.LowPart >> 16),
            (DWORD)(id.DriverVersion.LowPart & 0xFFFF));
    }
    if (SUCCEEDED(IDirect3D9_GetAdapterDisplayMode(d3d, 0, &m)))
        say("desktop %lux%lu format %lu", m.Width, m.Height, (DWORD)m.Format);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcA(h, m, w, l);
}

void start(void)
{
    WNDCLASSA wc;
    DEVMODEA dm;
    HMODULE lib;
    CREATE9 create;
    IDirect3D9 *d3d;

    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\D3D9RT.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "D3D9RT";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "D3D9RT", "D3D9RT", WS_POPUP | WS_VISIBLE, 0, 0, 640,
                          480, NULL, NULL, wc.hInstance, NULL);
    /* A 16-bit desktop first: Windows 98 SE starts this machine in 256
       colours. */
    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmBitsPerPel = 16;
    dm.dmPelsWidth = 640;
    dm.dmPelsHeight = 480;
    dm.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    say("ChangeDisplaySettings 640x480x16 %ld", ChangeDisplaySettingsA(&dm, 0));
    lib = LoadLibraryA("d3d9.dll");
    create = lib ? (CREATE9)GetProcAddress(lib, "Direct3DCreate9") : NULL;
    d3d = create ? create(D3D_SDK_VERSION) : NULL;
    if (d3d != NULL)
        say("Direct3DCreate9(%u)", D3D_SDK_VERSION);
    if (d3d == NULL) {
        say("no Direct3D 9");
        say("done");
        ExitProcess(1);
    }
    versions(d3d);
    adapter(d3d, D3DFMT_R5G6B5, "R5G6B5");
    adapter(d3d, D3DFMT_X8R8G8B8, "X8R8G8B8");
    lists(d3d);
    creates(d3d);
    mode(d3d, D3DFMT_R5G6B5, "R5G6B5");
    mode(d3d, D3DFMT_X8R8G8B8, "X8R8G8B8");
    IDirect3D9_Release(d3d);
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}

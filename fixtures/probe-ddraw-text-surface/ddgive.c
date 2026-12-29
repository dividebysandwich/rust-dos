/* DDGIVE.EXE: which descriptions SetSurfaceDesc takes for a system memory
   surface, and what the surface is after them. In a full-screen 640x480
   mode of 16 bits, through IDirectDraw4 and IDirectDraw7, it makes a
   surface of 10x16 pixels with each of the caps in `kinds`, calls
   SetSurfaceDesc with each of the descriptions in `gifts` (some twice in
   a row, some on a surface that CreateSurface gave a pitch) and logs the
   result and what Lock gives then. It also makes surfaces of each pixel
   format with the caps that DDTEXT.EXE has no formats for. Writes
   C:\PRB\DDGIVE.TXT. Built without the C runtime (build.cmd). */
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
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static unsigned char memory[2][1700 * 40];

#define MEM DDSD_LPSURFACE
#define W DDSD_WIDTH
#define H DDSD_HEIGHT
#define P DDSD_PITCH
#define F DDSD_PIXELFORMAT

static const struct {
    DWORD flags, width, height;
    LONG pitch;
    DWORD bits;
    const char *name;
} gifts[] = {
    {MEM, 0, 0, 0, 0, "memory"},
    {MEM | W, 10, 0, 0, 0, "width 10"},
    {MEM | H, 0, 16, 0, 0, "height 16"},
    {MEM | H, 0, 8, 0, 0, "height 8"},
    {MEM | P, 0, 0, 1600, 0, "pitch 1600"},
    {MEM | W | H, 10, 16, 0, 0, "width 10, height 16"},
    {MEM | W | P, 10, 0, 1600, 0, "width 10, pitch 1600"},
    {MEM | H | P, 0, 16, 1600, 0, "height 16, pitch 1600"},
    {MEM | W | H | P, 10, 16, 1600, 0, "width 10, height 16, pitch 1600"},
    {MEM | W | H | P, 20, 32, 1600, 0, "width 20, height 32, pitch 1600"},
    {MEM | W | H | P, 10, 16, 20, 0, "width 10, height 16, pitch 20"},
    {MEM | W | H | P, 10, 16, 22, 0, "width 10, height 16, pitch 22"},
    {MEM | W | H | P, 10, 16, 21, 0, "width 10, height 16, pitch 21"},
    {MEM | W | H | P, 10, 16, 16, 0, "width 10, height 16, pitch 16"},
    {MEM | F, 0, 0, 0, 8, "format of 8 bits"},
    {MEM | F, 0, 0, 0, 16, "format of 16 bits"},
    {MEM | F, 0, 0, 0, 32, "format of 32 bits"},
    {MEM | W | H | P | F, 10, 16, 1600, 8, "width 10, height 16, pitch 1600, format of 8 bits"},
    {MEM | W | H | P | F, 10, 16, 1600, 32, "width 10, height 16, pitch 1600, format of 32 bits"},
    {W | H | P, 10, 16, 1600, 0, "width 10, height 16, pitch 1600, no memory"},
};

static const struct {
    DWORD caps;
    const char *name;
} kinds[] = {
    {DDSCAPS_SYSTEMMEMORY, "SYSTEMMEMORY"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN, "SYSTEMMEMORY OFFSCREENPLAIN"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE, "SYSTEMMEMORY TEXTURE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_3DDEVICE | DDSCAPS_OWNDC, "SYSTEMMEMORY 3DDEVICE OWNDC"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_BACKBUFFER, "SYSTEMMEMORY BACKBUFFER"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_BACKBUFFER | DDSCAPS_3DDEVICE,
     "SYSTEMMEMORY BACKBUFFER 3DDEVICE"},
    {DDSCAPS_SYSTEMMEMORY | DDSCAPS_BACKBUFFER | DDSCAPS_OWNDC, "SYSTEMMEMORY BACKBUFFER OWNDC"},
};

/* The desktop's format of 16 bits, for F with 16. */
static DDPIXELFORMAT screen16;

static void format(DDPIXELFORMAT *f, DWORD bits)
{
    if (bits == 16) {
        *f = screen16;
        return;
    }
    zero(f, sizeof *f);
    f->dwSize = sizeof *f;
    f->dwFlags = DDPF_RGB | (bits == 8 ? DDPF_PALETTEINDEXED8 : 0);
    f->dwRGBBitCount = bits;
    if (bits > 8) {
        f->dwRBitMask = 0xFF0000;
        f->dwGBitMask = 0x00FF00;
        f->dwBBitMask = 0x0000FF;
    }
}

/* What Lock gives. */
static void look(IDirectDrawSurface *s)
{
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, (DDSURFACEDESC *)&d, 0, NULL);
    if (FAILED(hr)) {
        put(" Lock %08X", hr);
        return;
    }
    put(" [%ux%u pitch %d, %u bits, %s]", d.dwWidth, d.dwHeight, d.lPitch,
        d.ddpfPixelFormat.dwRGBBitCount,
        d.lpSurface == memory[0]   ? "memory 1"
        : d.lpSurface == memory[1] ? "memory 2"
                                   : "its own");
    IDirectDrawSurface_Unlock(s, NULL);
}

static void give(IDirectDrawSurface *s, int gift, int which)
{
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = gifts[gift].flags;
    d.dwWidth = gifts[gift].width;
    d.dwHeight = gifts[gift].height;
    d.lPitch = gifts[gift].pitch;
    if (gifts[gift].flags & F)
        format(&d.ddpfPixelFormat, gifts[gift].bits);
    d.lpSurface = memory[which];
    hr = IDirectDrawSurface4_SetSurfaceDesc((IDirectDrawSurface4 *)s, &d, 0);
    put(" %08X", hr);
    look(s);
}

/* With `pitch`, CreateSurface gets memory with that pitch. */
static IDirectDrawSurface *make(void *dd, int v, DWORD caps, DWORD bits, LONG pitch)
{
    DDSURFACEDESC2 d;
    IDirectDrawSurface *s = 0;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = v >= 4 ? sizeof(DDSURFACEDESC2) : sizeof(DDSURFACEDESC);
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = 10;
    d.dwHeight = 16;
    if (v >= 4)
        d.ddsCaps.dwCaps = caps;
    else
        ((DDSURFACEDESC *)&d)->ddsCaps.dwCaps = caps;
    if (bits) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        format(&d.ddpfPixelFormat, bits);
    }
    if (pitch) {
        d.dwFlags |= DDSD_LPSURFACE | DDSD_PITCH;
        d.lPitch = pitch;
        d.lpSurface = memory[0];
    }
    hr = IDirectDraw_CreateSurface((IDirectDraw *)dd, (DDSURFACEDESC *)&d, &s, NULL);
    if (FAILED(hr)) {
        put(" CreateSurface %08X", hr);
        return 0;
    }
    return s;
}

static void gives(void *dd, int v)
{
    /* The first call's description, then the second's. */
    static const int twice[][2] = {{4, 0}, {6, 0}, {8, 0}, {9, 0}, {8, 5}, {8, 15}, {8, 10}, {17, 0}};
    IDirectDrawSurface *s;
    unsigned k, i;
    for (k = 0; k < 4; k++) {
        for (i = 0; i < sizeof gifts / sizeof gifts[0]; i++) {
            put("  IDirectDraw%u, %s, %s:", v, kinds[k].name, gifts[i].name);
            if ((s = make(dd, v, kinds[k].caps, 0, 0)) != 0) {
                give(s, i, 0);
                IDirectDrawSurface_Release(s);
            }
            put("\r\n");
        }
        for (i = 0; i < sizeof twice / sizeof twice[0]; i++) {
            put("  IDirectDraw%u, %s, %s, then %s:", v, kinds[k].name, gifts[twice[i][0]].name,
                gifts[twice[i][1]].name);
            if ((s = make(dd, v, kinds[k].caps, 0, 0)) != 0) {
                give(s, twice[i][0], 0);
                give(s, twice[i][1], 1);
                IDirectDrawSurface_Release(s);
            }
            put("\r\n");
        }
        for (i = 0; i < 2; i++) {
            put("  IDirectDraw%u, %s, made with memory and a pitch of 1600%s, then memory:", v,
                kinds[k].name, i ? ", a format of 16 bits" : "");
            if ((s = make(dd, v, kinds[k].caps, i ? 16 : 0, 1600)) != 0) {
                look(s);
                give(s, 0, 1);
                IDirectDrawSurface_Release(s);
            }
            put("\r\n");
        }
    }
}

static void formats(void *dd, int v)
{
    static const DWORD bits[] = {0, 8, 16, 32};
    IDirectDrawSurface *s;
    unsigned k, i;
    for (k = 3; k < sizeof kinds / sizeof kinds[0]; k++) {
        for (i = 0; i < 4; i++) {
            put("  IDirectDraw%u, %s, made with a format of %u bits:", v, kinds[k].name, bits[i]);
            if ((s = make(dd, v, kinds[k].caps, bits[i], 0)) != 0) {
                DDSURFACEDESC2 d;
                HRESULT hr;
                zero(&d, sizeof d);
                d.dwSize = v >= 4 ? sizeof(DDSURFACEDESC2) : sizeof(DDSURFACEDESC);
                hr = IDirectDrawSurface_Lock(s, NULL, (DDSURFACEDESC *)&d, 0, NULL);
                put(" Lock %08X pitch %d", hr, d.lPitch);
                IDirectDrawSurface_Unlock(s, NULL);
                IDirectDrawSurface_Release(s);
            }
            put("\r\n");
        }
    }
}

void start(void)
{
    typedef HRESULT(WINAPI * Create)(GUID *, IDirectDraw **, IUnknown *);
    static const GUID *const iids[] = {&IID_IDirectDraw4, &IID_IDirectDraw7};
    IDirectDraw *dd = 0;
    DDSURFACEDESC mode;
    Create create_dd;
    HWND hwnd;
    HRESULT hr;
    void *o;
    int i;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDGIVE.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    create_dd = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hwnd = CreateWindowExA(0, "STATIC", "DDGIVE", WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create_dd ? create_dd(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (SUCCEEDED(hr)) {
        IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
        zero(&mode, sizeof mode);
        mode.dwSize = sizeof mode;
        IDirectDraw_GetDisplayMode(dd, &mode);
        screen16 = mode.ddpfPixelFormat;
        put("SetDisplayMode %08X, masks %X %X %X\r\n", hr, screen16.dwRBitMask, screen16.dwGBitMask,
            screen16.dwBBitMask);
        formats(dd, 1);
        for (i = 0; i < 2; i++) {
            o = 0;
            if (FAILED(IDirectDraw_QueryInterface(dd, iids[i], &o)) || !o)
                continue;
            formats(o, i ? 7 : 4);
            gives(o, i ? 7 : 4);
            IDirectDraw_Release((IDirectDraw *)o);
        }
        IDirectDraw_RestoreDisplayMode(dd);
        IDirectDraw_Release(dd);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}

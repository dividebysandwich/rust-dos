/* DDPITCH.EXE: the lPitch that DirectDraw on Windows 98 SE gives a
   surface, for widths whose rows don't end on an 8-byte boundary.
   Cabela's Big Game Hunter 4 copies a system-memory surface of its
   sprites into a buffer whose rows it takes as the width in bytes
   rounded up to 8. For each pixel depth (8, 16, 24 and 32 bits) and
   width, the probe makes a system-memory offscreen surface, and a
   video-memory one where it can, locks it and logs the pitch Lock
   gives. Then the same for textures in system and video memory, the
   levels of a mipmapped texture, and a 16-bit z-buffer. It logs the
   desktop's depth and the DirectX version first. Writes
   C:\PRB\DDPITCH.TXT. Built without the C runtime (build.cmd). */
#define COBJMACROS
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

/* The pixel format of `bits` bits: palettised for 8, RGB otherwise. */
static void format(DDPIXELFORMAT *f, DWORD bits)
{
    zero(f, sizeof *f);
    f->dwSize = sizeof *f;
    f->dwRGBBitCount = bits;
    if (bits == 8) {
        f->dwFlags = DDPF_RGB | DDPF_PALETTEINDEXED8;
    } else if (bits == 16) {
        f->dwFlags = DDPF_RGB;
        f->dwRBitMask = 0xF800;
        f->dwGBitMask = 0x07E0;
        f->dwBBitMask = 0x001F;
    } else {
        f->dwFlags = DDPF_RGB;
        f->dwRBitMask = 0xFF0000;
        f->dwGBitMask = 0x00FF00;
        f->dwBBitMask = 0x0000FF;
    }
}

/* Log the pitch of the locked surface `s`, `width` pixels of `bits`. */
static void pitch(IDirectDrawSurface *s, DWORD bits, DWORD width)
{
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) {
        put("Lock %08X\r\n", hr);
        return;
    }
    put("pitch %u (row %u bytes), address mod 8 = %u\r\n", d.lPitch,
        (width * bits + 7) / 8, (DWORD)d.lpSurface % 8);
    IDirectDrawSurface_Unlock(s, NULL);
}

/* Make a `width` by 4 surface of `bits` bits with the caps `caps` and
   log its pitch. */
static void probe_caps(IDirectDraw *dd, DWORD bits, DWORD width, DWORD caps, const char *where)
{
    DDSURFACEDESC d;
    IDirectDrawSurface *s = 0;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = width;
    d.dwHeight = 4;
    d.ddsCaps.dwCaps = caps;
    format(&d.ddpfPixelFormat, bits);
    put("%s %2u bits width %3u: ", where, bits, width);
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    if (FAILED(hr)) {
        put("CreateSurface %08X\r\n", hr);
        return;
    }
    pitch(s, bits, width);
    IDirectDrawSurface_Release(s);
}

/* A mipmapped 16-bit texture `width` wide and 4 high in `memory`: the
   pitch of each level. */
static void mipmap(IDirectDraw *dd, DWORD width, DWORD memory, const char *where)
{
    DDSURFACEDESC d;
    DDSCAPS caps;
    IDirectDrawSurface *s = 0, *level, *next;
    HRESULT hr;
    DWORD w = width, n = 0;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT | DDSD_MIPMAPCOUNT;
    d.dwWidth = width;
    d.dwHeight = 4;
    d.dwMipMapCount = 3;
    d.ddsCaps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX | memory;
    format(&d.ddpfPixelFormat, 16);
    put("%s mipmap 16 bits width %3u: ", where, width);
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    if (FAILED(hr)) {
        put("CreateSurface %08X\r\n", hr);
        return;
    }
    put("\r\n");
    level = s;
    IDirectDrawSurface_AddRef(level);
    while (level && n < 3) {
        put("  level %u width %3u: ", n, w);
        pitch(level, 16, w);
        zero(&caps, sizeof caps);
        caps.dwCaps = DDSCAPS_MIPMAP;
        next = 0;
        if (FAILED(IDirectDrawSurface_GetAttachedSurface(level, &caps, &next)))
            next = 0;
        IDirectDrawSurface_Release(level);
        level = next;
        w = w > 1 ? w / 2 : 1;
        n++;
    }
    if (level)
        IDirectDrawSurface_Release(level);
    IDirectDrawSurface_Release(s);
}

/* A 16-bit z-buffer `width` wide and 4 high in video memory. */
static void zbuffer(IDirectDraw *dd, DWORD width)
{
    DDSURFACEDESC d;
    IDirectDrawSurface *s = 0;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH;
    d.dwWidth = width;
    d.dwHeight = 4;
    d.dwZBufferBitDepth = 16;
    d.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY;
    put("zbuffer 16 bits width %3u: ", width);
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    if (FAILED(hr)) {
        put("CreateSurface %08X\r\n", hr);
        return;
    }
    pitch(s, 16, width);
    IDirectDrawSurface_Release(s);
}

/* Make a `width` by 4 surface of `bits` bits in `memory` and log its
   pitch. */
static void probe(IDirectDraw *dd, DWORD bits, DWORD width, DWORD memory, const char *where)
{
    probe_caps(dd, bits, width, DDSCAPS_OFFSCREENPLAIN | memory, where);
}

static const DWORD widths[] = {1, 2, 3, 4, 5, 6, 7, 9, 10, 13, 65, 71, 74, 90, 98, 350};
static const DWORD depths[] = {8, 16, 24, 32};

void start(void)
{
    typedef HRESULT(WINAPI * Create)(GUID *, IDirectDraw **, IUnknown *);
    IDirectDraw *dd = 0;
    HWND hwnd;
    HRESULT hr;
    Create create_dd;
    unsigned i, j;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDPITCH.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    {
        HKEY key;
        char version[64];
        DWORD size = sizeof version, type;
        HDC screen = GetDC(0);
        version[0] = 0;
        if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &key) == 0) {
            RegQueryValueExA(key, "Version", 0, &type, (BYTE *)version, &size);
            RegCloseKey(key);
        }
        put("DirectX %s, desktop %u bits\r\n", version, GetDeviceCaps(screen, BITSPIXEL));
        ReleaseDC(0, screen);
    }
    create_dd = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hwnd = CreateWindowExA(0, "STATIC", "DDPITCH", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create_dd ? create_dd(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (SUCCEEDED(hr))
        hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
    put("SetCooperativeLevel %08X\r\n", hr);
    if (SUCCEEDED(hr)) {
        for (i = 0; i < sizeof depths / sizeof depths[0]; i++)
            for (j = 0; j < sizeof widths / sizeof widths[0]; j++)
                probe(dd, depths[i], widths[j], DDSCAPS_SYSTEMMEMORY, "system");
        for (i = 0; i < sizeof depths / sizeof depths[0]; i++)
            for (j = 0; j < sizeof widths / sizeof widths[0]; j++)
                probe(dd, depths[i], widths[j], DDSCAPS_VIDEOMEMORY, "video ");
        for (i = 0; i < sizeof depths / sizeof depths[0]; i++)
            for (j = 0; j < sizeof widths / sizeof widths[0]; j++)
                probe_caps(dd, depths[i], widths[j], DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY,
                           "texture system");
        for (i = 0; i < sizeof depths / sizeof depths[0]; i++)
            for (j = 0; j < sizeof widths / sizeof widths[0]; j++)
                probe_caps(dd, depths[i], widths[j], DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY,
                           "texture video ");
        for (j = 0; j < sizeof widths / sizeof widths[0]; j++) {
            mipmap(dd, widths[j], DDSCAPS_SYSTEMMEMORY, "system");
            mipmap(dd, widths[j], DDSCAPS_VIDEOMEMORY, "video ");
        }
        for (j = 0; j < sizeof widths / sizeof widths[0]; j++)
            zbuffer(dd, widths[j]);
    }
    if (dd)
        IDirectDraw_Release(dd);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}

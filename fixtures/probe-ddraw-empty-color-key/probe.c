#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static HRESULT create(IDirectDraw *dd, DWORD memory, IDirectDrawSurface **s)
{
    DDSURFACEDESC d;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = d.dwHeight = 32;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | memory;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = DDPF_RGB;
    d.ddpfPixelFormat.dwRGBBitCount = 16;
    d.ddpfPixelFormat.dwRBitMask = 0xF800;
    d.ddpfPixelFormat.dwGBitMask = 0x07E0;
    d.ddpfPixelFormat.dwBBitMask = 0x001F;
    return IDirectDraw_CreateSurface(dd, &d, s, NULL);
}

static HRESULT pixels(IDirectDrawSurface *s, WORD *a, WORD *b, BOOL write)
{
    DDSURFACEDESC d;
    HRESULT hr;
    WORD *p;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr))
        return hr;
    p = d.lpSurface;
    if (write) {
        p[0] = *a;
        p[1] = *b;
    } else {
        *a = p[0];
        *b = p[1];
    }
    return IDirectDrawSurface_Unlock(s, p);
}

static char *run(IDirectDraw *dd, DWORD memory, const char *label, char *out)
{
    IDirectDrawSurface *src = NULL, *dst = NULL;
    DDCOLORKEY key = {0xF81F, 0xF81F}, got = {0, 0};
    WORD a = 0, b = 0;
    HRESULT cr, init, set, clear, get, blt, read;
    cr = create(dd, memory, &src);
    if (SUCCEEDED(cr))
        cr = create(dd, memory, &dst);
    out += wsprintfA(out, "%s Create %08lx\r\n", label, cr);
    if (SUCCEEDED(cr)) {
        pixels(dst, &a, &b, FALSE);
        out += wsprintfA(out, "Initial destination: %04x %04x\r\n", a, b);
        a = 0xF81F;
        b = 0x07E0;
        init = pixels(src, &a, &b, TRUE);
        a = b = 0x001F;
        if (SUCCEEDED(init))
            init = pixels(dst, &a, &b, TRUE);
        set = IDirectDrawSurface_SetColorKey(src, DDCKEY_SRCBLT, &key);
        clear = IDirectDrawSurface_SetColorKey(src, 0, NULL);
        get = IDirectDrawSurface_GetColorKey(src, DDCKEY_SRCBLT, &got);
        blt = IDirectDrawSurface_Blt(dst, NULL, src, NULL,
                                    DDBLT_KEYSRC | DDBLT_WAIT, NULL);
        a = b = 0;
        read = pixels(dst, &a, &b, FALSE);
        out += wsprintfA(out, "Init %08lx Set %08lx Clear(0,NULL) %08lx\r\n"
                              "Get %08lx key %04lx Blt %08lx\r\n"
                              "Read %08lx: %04x %04x\r\n",
                         init, set, clear, get, got.dwColorSpaceLowValue, blt,
                         read, a, b);
    }
    if (dst)
        IDirectDrawSurface_Release(dst);
    if (src)
        IDirectDrawSurface_Release(src);
    return out;
}

void entry(void)
{
    IDirectDraw *dd = NULL;
    HWND hwnd;
    HRESULT hr;
    char out[1024], *next;

    hwnd = CreateWindowExA(0, "STATIC", "Color key probe", WS_POPUP,
                           0, 0, 640, 480, NULL, NULL, NULL, NULL);
    if (!hwnd)
        ExitProcess(1);
    hr = DirectDrawCreate(NULL, &dd, NULL);
    if (SUCCEEDED(hr))
        hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_FULLSCREEN |
                                            DDSCL_EXCLUSIVE);
    if (SUCCEEDED(hr))
        hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    next = out + wsprintfA(out, "640x480x16 exclusive setup %08lx\r\n", hr);
    if (SUCCEEDED(hr)) {
        next = run(dd, DDSCAPS_SYSTEMMEMORY, "System-to-system", next);
        run(dd, DDSCAPS_VIDEOMEMORY, "Video-to-video", next);
    }
    if (dd)
        IDirectDraw_Release(dd);
    DestroyWindow(hwnd);
    MessageBoxA(NULL, out, "Synthetic keyed copy", MB_OK);
    ExitProcess(0);
}

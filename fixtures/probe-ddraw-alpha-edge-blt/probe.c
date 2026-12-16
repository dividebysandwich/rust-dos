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
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = 640;
    d.dwHeight = 480;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | memory;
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

static char *run(IDirectDraw *dd, DWORD memory, char *out)
{
    IDirectDrawSurface *src = NULL, *dst = NULL;
    RECT rect = {0, 0, 640, 480};
    const DWORD flags[] = {
        DDBLT_ALPHAEDGEBLEND, DDBLT_ALPHAEDGEBLEND | DDBLT_WAIT,
        DDBLT_WAIT, DDBLT_ALPHAEDGEBLEND, DDBLT_ALPHAEDGEBLEND,
        DDBLT_ALPHADEST, DDBLT_ALPHASRC, DDBLT_ALPHASRCCONSTOVERRIDE
    };
    DDPIXELFORMAT pf;
    HRESULT hr = create(dd, DDSCAPS_SYSTEMMEMORY, &src);
    unsigned i;
    if (SUCCEEDED(hr))
        hr = create(dd, memory, &dst);
    out += wsprintfA(out, "Create %08lx %08lx\r\n", memory, hr);
    zero(&pf, sizeof pf);
    pf.dwSize = sizeof pf;
    if (dst)
        IDirectDrawSurface_GetPixelFormat(dst, &pf);
    out += wsprintfA(out, "dst format %lu %lx/%lx/%lx\r\n",
                     pf.dwRGBBitCount, pf.dwRBitMask, pf.dwGBitMask,
                     pf.dwBBitMask);
    for (i = 0; SUCCEEDED(hr) && i < sizeof flags / sizeof *flags; ++i) {
        WORD a = 0xf81f, b = 0x07e0;
        HRESULT sw = pixels(src, &a, &b, TRUE);
        HRESULT dw, blt, rd;
        DDBLTFX fx;
        zero(&fx, sizeof fx);
        fx.dwSize = sizeof fx;
        fx.dwAlphaEdgeBlendBitDepth = 8;
        fx.dwAlphaEdgeBlend = 128;
        a = b = 0x001f;
        dw = pixels(dst, &a, &b, TRUE);
        rect.right = i == 4 ? 2 : 640;
        blt = IDirectDrawSurface_Blt(dst, &rect, src, &rect, flags[i],
                                    i == 3 || i == 4 ? &fx : NULL);
        rd = pixels(dst, &a, &b, FALSE);
        out += wsprintfA(out, "%08lx src %08lx dst %08lx blt %08lx read %08lx %04x %04x\r\n",
                        flags[i], sw, dw, blt, rd, a, b);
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
    DDCAPS caps;
    HRESULT hr;
    HANDLE log;
    DWORD written;
    char out[4096], *next;
    HWND hwnd = CreateWindowExA(0, "STATIC", "Blt probe",
                               WS_POPUP | WS_VISIBLE, 0, 0, 640, 480,
                               NULL, NULL, NULL, NULL);
    hr = DirectDrawCreate(NULL, &dd, NULL);
    if (SUCCEEDED(hr))
        hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_FULLSCREEN |
                                            DDSCL_EXCLUSIVE);
    if (SUCCEEDED(hr))
        hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    next = out + wsprintfA(out, "setup %08lx\r\n", hr);
    if (SUCCEEDED(hr)) {
        zero(&caps, sizeof caps);
        caps.dwSize = sizeof caps;
        hr = IDirectDraw_GetCaps(dd, &caps, NULL);
        next += wsprintfA(next, "HAL %08lx caps %08lx vidram %08lx\r\n",
                          hr, caps.dwCaps, caps.dwVidMemTotal);
        next = run(dd, DDSCAPS_VIDEOMEMORY, next);
        next = run(dd, DDSCAPS_SYSTEMMEMORY, next);
    }
    if (dd)
        IDirectDraw_Release(dd);
    DestroyWindow(hwnd);
    next += wsprintfA(next, "done\r\n");
    log = CreateFileA("C:\\ATVBLT.LOG", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    if (log != INVALID_HANDLE_VALUE) {
        WriteFile(log, out, next - out, &written, NULL);
        CloseHandle(log);
    }
    ExitProcess(0);
}

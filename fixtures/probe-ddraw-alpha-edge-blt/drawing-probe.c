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

static HRESULT create(IDirectDraw *dd, DWORD memory, BOOL alpha, IDirectDrawSurface **s)
{
    DDSURFACEDESC d;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = 640;
    d.dwHeight = 480;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | memory;
    if (alpha) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
        d.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_ALPHAPIXELS;
        d.ddpfPixelFormat.dwRGBBitCount = 16;
        d.ddpfPixelFormat.dwRBitMask = 0x7c00;
        d.ddpfPixelFormat.dwGBitMask = 0x03e0;
        d.ddpfPixelFormat.dwBBitMask = 0x001f;
        d.ddpfPixelFormat.dwRGBAlphaBitMask = 0x8000;
    }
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

static char *run(IDirectDraw *dd, DWORD src_mem, DWORD dst_mem, BOOL alpha,
                 char *out)
{
    IDirectDrawSurface *src = NULL, *dst = NULL;
    RECT rect = {0, 0, 640, 480};
    const DWORD flags[] = {
        0, DDBLT_KEYDEST,
        DDBLT_COLORFILL, DDBLT_COLORFILL | DDBLT_ALPHAEDGEBLEND,
        DDBLT_KEYSRCOVERRIDE, DDBLT_KEYSRCOVERRIDE | DDBLT_ALPHAEDGEBLEND,
        DDBLT_ROP, DDBLT_ROP | DDBLT_ALPHAEDGEBLEND
    };
    const DWORD sizes[] = {0, sizeof(DDBLTFX)};
    DDCOLORKEY dest_key = {0x001f, 0x001f};
    DDCOLORKEY key = {0xf81f, 0xf81f};
    HRESULT hr = create(dd, src_mem, alpha, &src);
    unsigned i, j;
    if (SUCCEEDED(hr))
        hr = create(dd, dst_mem, alpha, &dst);
    out += wsprintfA(out, "Create %08lx->%08lx alpha %u %08lx\r\n",
                     src_mem, dst_mem, alpha, hr);
    if (SUCCEEDED(hr)) {
        hr = IDirectDrawSurface_SetColorKey(src, DDCKEY_SRCBLT, &key);
        out += wsprintfA(out, "set color key %08lx\r\n", hr);
        hr = IDirectDrawSurface_SetColorKey(dst, DDCKEY_DESTBLT, &dest_key);
        out += wsprintfA(out, "set destination key %08lx\r\n", hr);
        for (i = 0; i < sizeof flags / sizeof *flags; ++i) {
            for (j = 0; j < sizeof sizes / sizeof *sizes; ++j) {
                DDBLTFX effect;
                WORD a = 0xf81f, b = 0x07e0;
                HRESULT rd;
                zero(&effect, sizeof effect);
                effect.dwSize = sizes[j];
                effect.dwROP = SRCCOPY;
                effect.dwFillColor = 0x4210;
                effect.ddckSrcColorkey = key;
                effect.dwAlphaEdgeBlendBitDepth = 8;
                effect.dwAlphaEdgeBlend = 128;
                effect.dwAlphaDestConstBitDepth = 8;
                effect.dwAlphaDestConst = 96;
                effect.dwAlphaSrcConstBitDepth = 8;
                effect.dwAlphaSrcConst = 160;
                if (flags[i] & DDBLT_ALPHADESTSURFACEOVERRIDE)
                    effect.lpDDSAlphaDest = dst;
                if (flags[i] & DDBLT_ALPHASRCSURFACEOVERRIDE)
                    effect.lpDDSAlphaSrc = src;
                hr = pixels(src, &a, &b, TRUE);
                a = 0x001f;
                b = (flags[i] & DDBLT_KEYDEST) ? 0x03e0 : 0x001f;
                if (SUCCEEDED(hr))
                    hr = pixels(dst, &a, &b, TRUE);
                if (FAILED(hr)) {
                    out += wsprintfA(out, "init failed %08lx\r\n", hr);
                    break;
                }
                hr = IDirectDrawSurface_Blt(dst, &rect,
                    flags[i] & DDBLT_COLORFILL ? NULL : src,
                    flags[i] & DDBLT_COLORFILL ? NULL : &rect,
                    flags[i], &effect);
                rd = pixels(dst, &a, &b, FALSE);
                out += wsprintfA(out, "%08lx size %lu %08lx %08lx %04x %04x\r\n",
                                flags[i], sizes[j], hr, rd, a, b);
            }
        }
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
    static char out[32768];
    char *next;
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
        next = run(dd, DDSCAPS_SYSTEMMEMORY, DDSCAPS_VIDEOMEMORY, FALSE, next);
        next = run(dd, DDSCAPS_VIDEOMEMORY, DDSCAPS_VIDEOMEMORY, FALSE, next);
        next = run(dd, DDSCAPS_SYSTEMMEMORY, DDSCAPS_SYSTEMMEMORY, TRUE, next);
    }
    if (dd)
        IDirectDraw_Release(dd);
    DestroyWindow(hwnd);
    next += wsprintfA(next, "done\r\n");
    log = CreateFileA("C:\\ATVFX.LOG", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    if (log != INVALID_HANDLE_VALUE) {
        WriteFile(log, out, next - out, &written, NULL);
        FlushFileBuffers(log);
        CloseHandle(log);
    }
    ExitProcess(0);
}

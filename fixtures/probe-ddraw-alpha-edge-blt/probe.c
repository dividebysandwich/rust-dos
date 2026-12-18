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

/* Blt has the same vtable slot and ABI on each surface revision. */
static char *cases(IDirectDrawSurface *src, IDirectDrawSurface *dst,
                   IDirectDrawSurface *si, IDirectDrawSurface *di, char *out)
{
    RECT rect = {0, 0, 640, 480};
    const DWORD flags[] = {
        DDBLT_WAIT, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100,
        0x11, 0x30, 0x50, 0x42, 0x108, 0x1ff, DDBLT_WAIT | 0x10
    };
    unsigned i, mode;
    for (mode = 0; mode < 4; ++mode) {
        for (i = 0; i < sizeof flags / sizeof *flags; ++i) {
            WORD a = 0xf81f, b = 0x07e0;
            HRESULT hr = pixels(src, &a, &b, TRUE);
            DDBLTFX fx;
            zero(&fx, sizeof fx);
            fx.dwSize = mode == 2 ? 0 : sizeof fx;
            fx.dwAlphaEdgeBlendBitDepth = 8;
            fx.dwAlphaEdgeBlend = 128;
            if (mode == 3 && (flags[i] & DDBLT_ALPHADESTSURFACEOVERRIDE))
                fx.lpDDSAlphaDest = di;
            if (mode == 3 && (flags[i] & DDBLT_ALPHASRCSURFACEOVERRIDE))
                fx.lpDDSAlphaSrc = si;
            a = b = 0x001f;
            if (SUCCEEDED(hr))
                hr = pixels(dst, &a, &b, TRUE);
            if (FAILED(hr)) {
                out += wsprintfA(out, "initialize %08lx\r\n", hr);
                return out;
            }
            hr = IDirectDrawSurface_Blt(di, &rect, si, &rect, flags[i],
                                        mode ? &fx : NULL);
            out += wsprintfA(out, "%u %08lx %08lx ", mode, flags[i], hr);
            hr = pixels(dst, &a, &b, FALSE);
            out += wsprintfA(out, "%08lx %04x %04x\r\n", hr, a, b);
        }
    }
    return out;
}

static const struct {
    unsigned version;
    GUID iid;
} interfaces[] = {
    {1, {0x6C14DB81, 0xA733, 0x11CE,
         {0xA5, 0x21, 0, 0x20, 0xAF, 0x0B, 0xE5, 0x60}}},
    {2, {0x57805885, 0x6EEC, 0x11CF,
         {0x94, 0x41, 0xA8, 0x23, 3, 0xC1, 0x0E, 0x27}}},
    {3, {0xDA044E00, 0x69B2, 0x11D0,
         {0xA1, 0xD5, 0, 0xAA, 0, 0xB8, 0xDF, 0xBB}}},
    {4, {0x0B2B8630, 0xAD35, 0x11D0,
         {0x8E, 0xA6, 0, 0x60, 0x97, 0x97, 0xEA, 0x5B}}},
    {7, {0x06675A80, 0x3B9B, 0x11D2,
         {0xB9, 0x2F, 0, 0x60, 0x97, 0x97, 0xEA, 0x5B}}}
};

static char *run(IDirectDraw *dd, DWORD memory, char *out)
{
    IDirectDrawSurface *src = NULL, *dst = NULL;
    DDPIXELFORMAT pf;
    HRESULT hr = create(dd, DDSCAPS_SYSTEMMEMORY, &src);
    unsigned i;
    if (SUCCEEDED(hr))
        hr = create(dd, memory, &dst);
    out += wsprintfA(out, "Create %08lx %08lx\r\n", memory, hr);
    if (SUCCEEDED(hr)) {
        zero(&pf, sizeof pf);
        pf.dwSize = sizeof pf;
        hr = IDirectDrawSurface_GetPixelFormat(dst, &pf);
        out += wsprintfA(out, "dst format %08lx %lu %lx/%lx/%lx\r\n",
                        hr, pf.dwRGBBitCount, pf.dwRBitMask, pf.dwGBitMask,
                        pf.dwBBitMask);
        for (i = 0; i < sizeof interfaces / sizeof *interfaces; ++i) {
            IDirectDrawSurface *si = NULL, *di = NULL;
            const GUID *iid = &interfaces[i].iid;
            HRESULT sq = IDirectDrawSurface_QueryInterface(
                src, iid, (void **)&si);
            HRESULT dq = IDirectDrawSurface_QueryInterface(
                dst, iid, (void **)&di);
            out += wsprintfA(out, "surface %u src %08lx dst %08lx\r\n",
                            interfaces[i].version, sq, dq);
            if (SUCCEEDED(sq) && SUCCEEDED(dq))
                out = cases(src, dst, si, di, out);
            if (di)
                IDirectDrawSurface_Release(di);
            if (si)
                IDirectDrawSurface_Release(si);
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
        FlushFileBuffers(log);
        CloseHandle(log);
    }
    ExitProcess(0);
}

/*
 * Probe legacy DirectDraw under DirectX 7 on Windows 95 OSR2.5.
 * Distinct fill colors show whether a source rotation flag still
 * lets the fill write. A rotated source copy checks what the driver
 * does when there is a source.
 *
 * Build with 32-bit MinGW, -march=i386 -fno-builtin -nostdlib,
 * -Wl,--entry,_entry,--subsystem,windows -lddraw -lkernel32.
 * Run DIPPROBE.EXE and read C:\DIPPROBE.TXT in the guest.
 */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#define DIRECTDRAW_VERSION 0x0700
#include <windows.h>
#include <ddraw.h>

static void zero(void *data, unsigned size)
{
    volatile unsigned char *p = data;
    for (unsigned i = 0; i < size; ++i) p[i] = 0;
}

static void put(HANDLE f, const char *s)
{
    DWORD n = 0, out;
    while (s[n]) ++n;
    WriteFile(f, s, n, &out, 0);
}

static void result(HANDLE f, const char *name, DWORD value)
{
    const char digits[] = "0123456789ABCDEF";
    char hex[9];
    for (unsigned i = 0; i < 8; ++i)
        hex[i] = digits[(value >> (28 - i * 4)) & 15];
    hex[8] = 0;
    put(f, name);
    put(f, hex);
    put(f, "\r\n");
}

void entry(void)
{
    HANDLE f = CreateFileA("C:\\DIPPROBE.TXT", GENERIC_WRITE, 0, 0,
        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    if (f == INVALID_HANDLE_VALUE) ExitProcess(1);
    LPDIRECTDRAW dd = 0;
    HRESULT hr = DirectDrawCreate(0, &dd, 0);
    result(f, "DirectDrawCreate: ", hr);
    if (FAILED(hr)) goto end;
    hr = IDirectDraw_SetCooperativeLevel(dd, 0, DDSCL_NORMAL);
    result(f, "SetCooperativeLevel: ", hr);
    if (FAILED(hr)) goto end;
    DDSURFACEDESC d;
    zero(&d, sizeof(d));
    d.dwSize = sizeof(d);
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.dwWidth = 16;
    d.dwHeight = 16;
    LPDIRECTDRAWSURFACE dst = 0, src = 0;
    hr = IDirectDraw_CreateSurface(dd, &d, &dst, 0);
    result(f, "CreateSurface(dst): ", hr);
    if (FAILED(hr)) goto end;
    hr = IDirectDraw_CreateSurface(dd, &d, &src, 0);
    result(f, "CreateSurface(src): ", hr);
    if (FAILED(hr)) goto end;

    DDBLTFX fx;
    zero(&fx, sizeof(fx));
    fx.dwSize = sizeof(fx);
    const DWORD variants[] = {0, DDBLTFX_ROTATE90};
    const DWORD colors[] = {0x001f, 0x003f};
    const char *labels[] = {
        "fill without transform: ",
        "fill with rotate90: ",
    };
    for (unsigned i = 0; i < 2; ++i) {
        fx.dwDDFX = variants[i];
        fx.dwFillColor = colors[i];
        hr = IDirectDrawSurface_Blt(dst, 0, 0, 0,
            DDBLT_COLORFILL | DDBLT_DDFX | DDBLT_WAIT, &fx);
        result(f, labels[i], hr);
        if (SUCCEEDED(hr)) {
            DDSURFACEDESC lock;
            zero(&lock, sizeof(lock));
            lock.dwSize = sizeof(lock);
            if (SUCCEEDED(IDirectDrawSurface_Lock(dst, 0, &lock, DDLOCK_WAIT, 0))) {
                const unsigned char *pixel = lock.lpSurface;
                result(f, "first pixel low byte: ", pixel[0]);
                IDirectDrawSurface_Unlock(dst, 0);
            }
        }
    }
    fx.dwDDFX = DDBLTFX_ROTATE90;
    hr = IDirectDrawSurface_Blt(dst, 0, src, 0, DDBLT_DDFX | DDBLT_WAIT, &fx);
    result(f, "source copy with rotate90: ", hr);
    IDirectDrawSurface_Release(src);
    IDirectDrawSurface_Release(dst);
    IDirectDraw_Release(dd);
end:
    CloseHandle(f);
    ExitProcess(0);
}

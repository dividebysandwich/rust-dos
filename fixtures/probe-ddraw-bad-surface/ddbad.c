/* DDBAD.EXE: what DirectDraw's Blt and BltFast do on Windows 98 SE when
   the source surface pointer isn't a surface: a small number (Jane's
   F/A-18 passes 8Dh and 63h, uninitialised fields), NULL, readable
   memory that holds no surface, and an address with no memory. Each
   line gives the HRESULT; the probe writes the line before the call, so
   a call that ends the program leaves its line unfinished. Writes
   C:\PRB\DDBAD.TXT. Built without the C runtime (build.cmd). The first
   run also called BltFast with NULL, which ended the probe on Windows
   98 SE (results-win98se-86box-first.txt), so the probe no longer does. */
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

static HRESULT create(IDirectDraw *dd, IDirectDrawSurface **s)
{
    DDSURFACEDESC d;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = d.dwHeight = 32;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    return IDirectDraw_CreateSurface(dd, &d, s, NULL);
}

static IDirectDrawSurface *dst, *src;
static DDBLTFX fx;

/* Blt(dst, NULL, source, NULL, flags, fx or NULL). */
static void blt(const char *what, IDirectDrawSurface *source, DWORD flags, BOOL with_fx)
{
    HRESULT hr;
    put("Blt %s flags %08X:", what, flags);
    hr = IDirectDrawSurface_Blt(dst, NULL, source, NULL, flags, with_fx ? &fx : NULL);
    put(" %08X\r\n", hr);
}

static void blt_fast(const char *what, IDirectDrawSurface *source)
{
    HRESULT hr;
    put("BltFast %s:", what);
    hr = IDirectDrawSurface_BltFast(dst, 0, 0, source, NULL, DDBLTFAST_WAIT);
    put(" %08X\r\n", hr);
}

void start(void)
{
    typedef HRESULT(WINAPI * Create)(GUID *, IDirectDraw **, IUnknown *);
    IDirectDraw *dd = 0;
    HWND hwnd;
    HRESULT hr;
    Create create_dd;
    void *heap;
    IDirectDrawSurface *small1 = (IDirectDrawSurface *)0x8D;
    IDirectDrawSurface *small2 = (IDirectDrawSurface *)0x63;
    IDirectDrawSurface *nowhere = (IDirectDrawSurface *)0x7FFE0000;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDBAD.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    create_dd = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hwnd = CreateWindowExA(0, "STATIC", "DDBAD", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create_dd ? create_dd(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (SUCCEEDED(hr))
        hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
    put("SetCooperativeLevel %08X\r\n", hr);
    if (SUCCEEDED(hr))
        hr = create(dd, &dst);
    if (SUCCEEDED(hr))
        hr = create(dd, &src);
    put("CreateSurface x2 %08X\r\n", hr);
    if (SUCCEEDED(hr)) {
        heap = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, 256);
        zero(&fx, sizeof fx);
        fx.dwSize = sizeof fx;
        fx.dwROP = SRCCOPY;
        blt("a surface", src, DDBLT_WAIT, FALSE);
        blt("a surface, ROP SRCCOPY", src, DDBLT_WAIT | DDBLT_ROP, TRUE);
        blt("NULL", 0, DDBLT_WAIT, FALSE);
        blt("NULL, ROP SRCCOPY", 0, DDBLT_WAIT | DDBLT_ROP, TRUE);
        blt("zeroed heap memory", heap, DDBLT_WAIT, FALSE);
        blt("zeroed heap memory, ROP SRCCOPY", heap, DDBLT_WAIT | DDBLT_ROP, TRUE);
        blt("8Dh", small1, DDBLT_WAIT, FALSE);
        blt("8Dh, ROP SRCCOPY", small1, DDBLT_WAIT | DDBLT_ROP, TRUE);
        blt("63h, ROP SRCCOPY", small2, DDBLT_WAIT | DDBLT_ROP, TRUE);
        blt("7FFE0000h", nowhere, DDBLT_WAIT, FALSE);
        blt_fast("a surface", src);
        blt_fast("zeroed heap memory", heap);
        blt_fast("8Dh", small1);
        blt_fast("7FFE0000h", nowhere);
        IDirectDrawSurface_Release(src);
        IDirectDrawSurface_Release(dst);
    }
    if (dd)
        IDirectDraw_Release(dd);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}

/* texmem.c: how much texture memory Direct3D 9 and DirectDraw report on
   Windows 98 SE, for #3291: IDirect3DDevice9::GetAvailableTextureMem as
   D3DPOOL_DEFAULT textures are made until the device runs out, and
   IDirectDraw7::GetAvailableVidMem for local, non-local (AGP) and
   texture memory. Writes C:\TEXMEM\RESULTS.TXT. No C runtime. */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <ddraw.h>
#include <d3d9.h>

static HANDLE out;

/* ZeroMemory's memset, without the C runtime. */
#pragma function(memset)
void *memset(void *dst, int c, size_t n)
{
    unsigned char *p = dst;
    while (n--)
        *p++ = (unsigned char)c;
    return dst;
}

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

static void putf(const char *fmt, DWORD a, DWORD b, DWORD c, DWORD d)
{
    char line[300];
    wsprintfA(line, fmt, a, b, c, d);
    put(line);
}

typedef IDirect3D9 *(WINAPI *Create9)(UINT);
typedef HRESULT(WINAPI *CreateEx)(GUID *, void **, REFIID, IUnknown *);

static void ddraw_memory(void)
{
    static const struct { DWORD caps; const char *name; } kinds[] = {
        {DDSCAPS_VIDEOMEMORY, "VIDEOMEMORY"},
        {DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM, "VIDEOMEMORY|LOCALVIDMEM"},
        {DDSCAPS_VIDEOMEMORY | DDSCAPS_NONLOCALVIDMEM, "VIDEOMEMORY|NONLOCALVIDMEM"},
        {DDSCAPS_TEXTURE, "TEXTURE"},
        {DDSCAPS_TEXTURE | DDSCAPS_LOCALVIDMEM, "TEXTURE|LOCALVIDMEM"},
        {DDSCAPS_TEXTURE | DDSCAPS_NONLOCALVIDMEM, "TEXTURE|NONLOCALVIDMEM"},
    };
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    CreateEx create = lib ? (CreateEx)GetProcAddress(lib, "DirectDrawCreateEx") : NULL;
    IDirectDraw7 *dd = NULL;
    DDCAPS caps;
    DDSCAPS2 want;
    DWORD total, free;
    int i;
    HRESULT hr;
    if (!create) {
        put("DirectDrawCreateEx: missing\r\n");
        return;
    }
    hr = create(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
    putf("DirectDrawCreateEx: %08lX\r\n", hr, 0, 0, 0);
    if (FAILED(hr))
        return;
    ZeroMemory(&caps, sizeof caps);
    caps.dwSize = sizeof caps;
    hr = IDirectDraw7_GetCaps(dd, &caps, NULL);
    putf("GetCaps %08lX: dwCaps %08lX dwCaps2 %08lX dwVidMemTotal %lu\r\n", hr, caps.dwCaps,
         caps.dwCaps2, caps.dwVidMemTotal);
    putf("  dwVidMemFree %lu ddsCaps %08lX\r\n", caps.dwVidMemFree, caps.ddsCaps.dwCaps, 0, 0);
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        ZeroMemory(&want, sizeof want);
        want.dwCaps = kinds[i].caps;
        total = free = 0;
        hr = IDirectDraw7_GetAvailableVidMem(dd, &want, &total, &free);
        put("GetAvailableVidMem(");
        put(kinds[i].name);
        putf(") %08lX: total %lu free %lu\r\n", hr, total, free, 0);
    }
    IDirectDraw7_Release(dd);
}

static void d3d9_memory(HWND wnd)
{
    HMODULE lib = LoadLibraryA("D3D9.DLL");
    Create9 create = lib ? (Create9)GetProcAddress(lib, "Direct3DCreate9") : NULL;
    IDirect3D9 *d3d;
    IDirect3DDevice9 *dev = NULL;
    D3DPRESENT_PARAMETERS pp;
    D3DADAPTER_IDENTIFIER9 id;
    D3DCAPS9 caps;
    HRESULT hr;
    int n, made = 0;
    UINT size;
    if (!create) {
        put("Direct3DCreate9: missing\r\n");
        return;
    }
    d3d = create(D3D_SDK_VERSION);
    if (!d3d) {
        put("Direct3DCreate9: NULL\r\n");
        return;
    }
    if (SUCCEEDED(IDirect3D9_GetAdapterIdentifier(d3d, 0, 0, &id))) {
        put("Adapter: ");
        put(id.Description);
        put(" / ");
        put(id.Driver);
        putf(" %08lX.%08lX\r\n", id.DriverVersion.HighPart, id.DriverVersion.LowPart, 0, 0);
    }
    hr = IDirect3D9_GetDeviceCaps(d3d, 0, D3DDEVTYPE_HAL, &caps);
    putf("GetDeviceCaps(HAL) %08lX: Caps2 %08lX DevCaps %08lX\r\n", hr, caps.Caps2,
         caps.DevCaps, 0);
    ZeroMemory(&pp, sizeof pp);
    pp.Windowed = TRUE;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.BackBufferFormat = D3DFMT_UNKNOWN;
    pp.hDeviceWindow = wnd;
    hr = IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, wnd,
                                 D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp, &dev);
    putf("CreateDevice(HAL, windowed) %08lX\r\n", hr, 0, 0, 0);
    if (FAILED(hr)) {
        IDirect3D9_Release(d3d);
        return;
    }
    putf("GetAvailableTextureMem before any texture: %lu (%lu MB)\r\n",
         IDirect3DDevice9_GetAvailableTextureMem(dev),
         IDirect3DDevice9_GetAvailableTextureMem(dev) >> 20, 0, 0);
    /* 256x256 X8R8G8B8 (256 KB) textures in D3DPOOL_DEFAULT, one MB at a
       time, until one fails or 1024 are made. */
    for (n = 0; n < 1024; n++) {
        IDirect3DTexture9 *t = NULL;
        hr = IDirect3DDevice9_CreateTexture(dev, 256, 256, 1, 0, D3DFMT_X8R8G8B8,
                                            D3DPOOL_DEFAULT, &t, NULL);
        if (FAILED(hr)) {
            putf("CreateTexture #%d failed %08lX after %d KB\r\n", n, hr, made * 256, 0);
            break;
        }
        made++;
        if (made % 16 == 0) {
            size = IDirect3DDevice9_GetAvailableTextureMem(dev);
            putf("  %4d MB of textures: GetAvailableTextureMem %lu (%lu MB)\r\n", made / 4, size,
                 size >> 20, 0);
        }
    }
    putf("Textures made: %d (%d KB)\r\n", made, made * 256, 0, 0);
    /* The textures stay until the device goes. */
    IDirect3DDevice9_Release(dev);
    IDirect3D9_Release(d3d);
}

void start(void)
{
    HWND wnd;
    CreateDirectoryA("C:\\TEXMEM", NULL);
    out = CreateFileA("C:\\TEXMEM\\RESULTS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    putf("GetVersion %08lX\r\n", GetVersion(), 0, 0, 0);
    ddraw_memory();
    wnd = CreateWindowA("STATIC", "texmem", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 320, 240,
                        NULL, NULL, GetModuleHandleA(NULL), NULL);
    d3d9_memory(wnd);
    put("Done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}

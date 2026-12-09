#define WIN32_LEAN_AND_MEAN
#define DIRECTDRAW_VERSION 0x0700
#define DIRECT3D_VERSION 0x0700
#define CINTERFACE
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>
#include <string.h>

typedef struct msvcrt_file FILE;
FILE *__cdecl fopen(const char *, const char *);
int __cdecl fprintf(FILE *, const char *, ...);
int __cdecl fclose(FILE *);
int _fltused = 1;
#pragma function(memset)

static FILE *out;

static void band(const char *source, D3DDEVICEDESC7 *caps)
{
    fprintf(out, "%s guard band LTRB: %.4f %.4f %.4f %.4f\n", source,
            caps->dvGuardBandLeft, caps->dvGuardBandTop,
            caps->dvGuardBandRight, caps->dvGuardBandBottom);
}

static HRESULT CALLBACK device(char *description, char *name,
                               D3DDEVICEDESC7 *caps, void *context)
{
    (void)description;
    (void)context;
    band(name, caps);
    return D3DENUMRET_OK;
}

static HRESULT CALLBACK device6(GUID *guid, char *description, char *name,
                                D3DDEVICEDESC *hal, D3DDEVICEDESC *hel, void *context)
{
    (void)guid;
    (void)description;
    (void)hel;
    (void)context;
    if (hal && hal->dwSize >= sizeof(*hal))
        fprintf(out, "D3D6 %s HAL guard band LTRB: %.4f %.4f %.4f %.4f\n", name,
                hal->dvGuardBandLeft, hal->dvGuardBandTop,
                hal->dvGuardBandRight, hal->dvGuardBandBottom);
    return D3DENUMRET_OK;
}

static int ok(const char *call, HRESULT hr)
{
    fprintf(out, "%s: %08lx\n", call, (unsigned long)hr);
    return SUCCEEDED(hr);
}

static void probe6(HMODULE dll)
{
    typedef HRESULT (WINAPI *Create)(GUID *, IDirectDraw **, IUnknown *);
    Create create = (Create)(void *)GetProcAddress(dll, "DirectDrawCreate");
    IDirectDraw *dd = NULL;
    IDirect3D3 *d3d = NULL;
    if (create && ok("DirectDrawCreate", create(NULL, &dd, NULL)) &&
        ok("QueryInterface D3D6", IDirectDraw_QueryInterface(dd, &IID_IDirect3D3, (void **)&d3d)))
        ok("EnumDevices D3D6", IDirect3D3_EnumDevices(d3d, device6, NULL));
    if (d3d) IDirect3D3_Release(d3d);
    if (dd) IDirectDraw_Release(dd);
}

static void probe(void)
{
    typedef HRESULT (WINAPI *Create)(GUID *, void **, REFIID, IUnknown *);
    HMODULE dll = LoadLibraryA("ddraw.dll");
    Create create = dll ? (Create)(void *)GetProcAddress(dll, "DirectDrawCreateEx") : NULL;
    IDirectDraw7 *dd = NULL;
    IDirect3D7 *d3d = NULL;
    IDirectDrawSurface7 *target = NULL;
    IDirect3DDevice7 *dev = NULL;
    DDSURFACEDESC2 desc;
    D3DDEVICEDESC7 caps;
    HWND window = CreateWindowExA(0, "Static", "Guard band probe", WS_POPUP,
        0, 0, 64, 64, NULL, NULL, GetModuleHandleA(NULL), NULL);

    if (!window || !create ||
        !ok("DirectDrawCreateEx", create(NULL, (void **)&dd, &IID_IDirectDraw7, NULL)) ||
        !ok("SetCooperativeLevel", IDirectDraw7_SetCooperativeLevel(dd, window, DDSCL_NORMAL)) ||
        !ok("QueryInterface", IDirectDraw7_QueryInterface(dd, &IID_IDirect3D7, (void **)&d3d)))
        goto done;

    ok("EnumDevices", IDirect3D7_EnumDevices(d3d, device, NULL));
    memset(&desc, 0, sizeof(desc));
    desc.dwSize = sizeof(desc);
    desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc.dwWidth = desc.dwHeight = 64;
    desc.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_VIDEOMEMORY;
    if (ok("CreateSurface", IDirectDraw7_CreateSurface(dd, &desc, &target, NULL)) &&
        ok("CreateDevice HAL", IDirect3D7_CreateDevice(d3d, &IID_IDirect3DHALDevice, target, &dev)) &&
        ok("GetCaps HAL", IDirect3DDevice7_GetCaps(dev, &caps)))
        band("HAL device", &caps);

done:
    if (dev) IDirect3DDevice7_Release(dev);
    if (target) IDirectDrawSurface7_Release(target);
    if (d3d) IDirect3D7_Release(d3d);
    if (dd) IDirectDraw7_Release(dd);
    if (window) DestroyWindow(window);
    if (dll) {
        probe6(dll);
        FreeLibrary(dll);
    }
}

void start(void)
{
    out = fopen("C:\\CLIP8.TXT", "w");
    if (out) {
        probe();
        fprintf(out, "done\n");
        fclose(out);
    }
    ExitProcess(0);
}

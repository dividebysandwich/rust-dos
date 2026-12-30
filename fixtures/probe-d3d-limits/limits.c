#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#define DIRECT3D_VERSION 0x0700
#include <windows.h>
#include <initguid.h>
#include <ddraw.h>
#include <d3d.h>

static HANDLE file;
static const unsigned sizes[] = {172, 204, 252};
static GUID model;
static D3DDEVICEDESC hw, sw;
static D3DFINDDEVICESEARCH search;
static D3DFINDDEVICERESULT found;
static DDSURFACEDESC surface;

static void line(const char *fmt, ...)
{
    char text[256];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(text, fmt, ap);
    va_end(ap);
    lstrcatA(text, "\r\n");
    WriteFile(file, text, lstrlenA(text), &n, NULL);
    FlushFileBuffers(file);
}

static void limits(const char *call, D3DDEVICEDESC *a, D3DDEVICEDESC *b)
{
    line("%s %08x hw=%u/%03x/%u/%u sw=%u/%03x/%u/%u", call, model.Data1,
         a->dwSize, a->dwFlags & 0x600, a->dwMaxBufferSize, a->dwMaxVertexCount,
         b->dwSize, b->dwFlags & 0x600, b->dwMaxBufferSize, b->dwMaxVertexCount);
}

static HRESULT WINAPI device(GUID *id, char *desc, char *name,
                             D3DDEVICEDESC *a, D3DDEVICEDESC *b, void *ctx)
{
    model = *id;
    limits("enum", a, b);
    return D3DENUMRET_OK;
}

// Ask twice. Both a cleared bit and a set bit must be observable,
// and neither limit starts at a value we expect to see returned.
static void seed(D3DDEVICEDESC *a, D3DDEVICEDESC *b, unsigned bytes, unsigned pass)
{
    a->dwSize = b->dwSize = bytes;
    a->dwFlags = b->dwFlags = pass ? 0x600 : 0;
    a->dwMaxBufferSize = 0x11111111 + pass;
    b->dwMaxBufferSize = 0x22222222 + pass;
    a->dwMaxVertexCount = 0x33333333 + pass;
    b->dwMaxVertexCount = 0x44444444 + pass;
}

static void inspect(IDirectDraw *dd, IDirectDrawSurface *s, unsigned v,
                    const GUID *api)
{
    IDirect3D *d;
    IUnknown *obj;
    HRESULT hr;
    unsigned i, pass, j, k;
    const GUID *ids[] = {&IID_IDirect3DHALDevice, &IID_IDirect3DRGBDevice,
                         &IID_IDirect3DRampDevice};

    line("interface %u", v);
    hr = IDirectDraw_QueryInterface(dd, api, (void **)&d);
    if (hr) { line("query %08x", hr); return; }
    if (v == 1) hr = IDirect3D_EnumDevices(d, device, NULL);
    if (v == 2) hr = IDirect3D2_EnumDevices((IDirect3D2 *)d, device, NULL);
    if (v == 3) hr = IDirect3D3_EnumDevices((IDirect3D3 *)d, device, NULL);
    if (hr) line("enum %08x", hr);
    for (i = 0; i < 3; i++) {
        model = *ids[i];
        search.dwSize = sizeof(search);
        search.dwFlags = D3DFDS_GUID;
        search.guid = model;
        for (j = 0; j < 3; j++) {
            unsigned size = sizes[j];
            D3DDEVICEDESC *b = (D3DDEVICEDESC *)((char *)&found.ddHwDesc + size);
            for (pass = 0; pass < 2; pass++) {
                seed(&found.ddHwDesc, b, size, pass);
                found.ddHwDesc.dwSize = 0x55555555;
                b->dwSize = 0x66666666;
                found.dwSize = 20 + 2 * size;
                if (v == 1) hr = IDirect3D_FindDevice(d, &search, &found);
                if (v == 2) hr = IDirect3D2_FindDevice((IDirect3D2 *)d, &search, &found);
                if (v == 3) hr = IDirect3D3_FindDevice((IDirect3D3 *)d, &search, &found);
                line("find size=%u hr=%08x", size, hr);
                if (!hr) limits(pass ? "find1" : "find0", &found.ddHwDesc, b);
            }
        }
        if (v == 1) hr = IDirectDrawSurface_QueryInterface(s, &model, (void **)&obj);
        if (v == 2) hr = IDirect3D2_CreateDevice((IDirect3D2 *)d, &model, s,
                                                (IDirect3DDevice2 **)&obj);
        if (v == 3) {
            IDirectDrawSurface4 *s4;
            hr = IDirectDrawSurface_QueryInterface(s, &IID_IDirectDrawSurface4, (void **)&s4);
            if (!hr) {
                hr = IDirect3D3_CreateDevice((IDirect3D3 *)d, &model, s4,
                                            (IDirect3DDevice3 **)&obj, NULL);
                IDirectDrawSurface4_Release(s4);
            }
        }
        if (!hr) {
            DWORD *a = (DWORD *)&hw, *b = (DWORD *)&sw;
            for (j = 0; j < 3; j++) {
                for (k = 0; k < 3; k++) {
                    for (pass = 0; pass < 2; pass++) {
                        unsigned m, changed = 0;
                        seed(&hw, &sw, sizes[j], pass);
                        sw.dwSize = sizes[k];
                        for (m = sizes[j]/4; m < 63; m++) a[m] = 0xabcd0000 + m;
                        for (m = sizes[k]/4; m < 63; m++) b[m] = 0x12340000 + m;
                        if (v == 1) hr = IDirect3DDevice_GetCaps((IDirect3DDevice *)obj, &hw, &sw);
                        if (v == 2) hr = IDirect3DDevice2_GetCaps((IDirect3DDevice2 *)obj, &hw, &sw);
                        if (v == 3) hr = IDirect3DDevice3_GetCaps((IDirect3DDevice3 *)obj, &hw, &sw);
                        if (!hr) limits(pass ? "caps1" : "caps0", &hw, &sw);
                        for (m = sizes[j]/4; m < 63; m++) changed += a[m] != 0xabcd0000 + m;
                        for (m = sizes[k]/4; m < 63; m++) changed += b[m] != 0x12340000 + m;
                        line("input=%u/%u hr=%08x changed=%u", sizes[j], sizes[k], hr, changed);
                    }
                }
            }
            IUnknown_Release(obj);
        }
        if (hr) line("device %08x %08x", model.Data1, hr);
    }
    IDirect3D_Release(d);
}

void start(void)
{
    IDirectDraw *dd;
    IDirectDrawSurface *s;
    HWND w = CreateWindowA("STATIC", "Limits", WS_POPUP | WS_VISIBLE,
                           0, 0, 640, 480, NULL, NULL, GetModuleHandleA(NULL), NULL);
    file = CreateFileA("C:\\LIMITS.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (DirectDrawCreate(NULL, &dd, NULL)) goto done;
    if (IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_FULLSCREEN | DDSCL_EXCLUSIVE)) goto done;
    if (IDirectDraw_SetDisplayMode(dd, 640, 480, 16)) goto done;
    surface.dwSize = sizeof(surface);
    surface.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    surface.dwWidth = surface.dwHeight = 64;
    surface.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE;
    if (IDirectDraw_CreateSurface(dd, &surface, &s, NULL)) goto done;
    inspect(dd, s, 1, &IID_IDirect3D);
    inspect(dd, s, 2, &IID_IDirect3D2);
    inspect(dd, s, 3, &IID_IDirect3D3);
done:
    line("done");
    CloseHandle(file);
    ExitProcess(0);
}

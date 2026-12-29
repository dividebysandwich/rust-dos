/* PV6.EXE: the colours Direct3D 6's ProcessVertices writes, with the
   vertex fog in the specular one's alpha: which source formats,
   operations, flags and states change them. Logs C:\PV6.LOG. */

#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <ddraw.h>
#include <d3d.h>

static const GUID dd7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID dd4 = {0x9c59509a, 0x39bd, 0x11d1, {0x8c, 0x4a, 0, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static FILE *out;
static IDirect3DDevice3 *dev;
static IDirect3D3 *d3d;
static IDirect3DViewport3 *vp;

/* Each vertex 5, 15 and 25 deep, in the format `fvf`. */
static IDirect3DVertexBuffer *source(DWORD fvf)
{
    static const float deep[3] = {5, 15, 25};
    D3DVERTEXBUFFERDESC d;
    IDirect3DVertexBuffer *b = 0;
    float *p;
    DWORD size;
    int i;
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    d.dwFVF = fvf;
    d.dwNumVertices = 3;
    hr = IDirect3D3_CreateVertexBuffer(d3d, &d, &b, 0, 0);
    if (hr) {
        fprintf(out, "source %lX: %08lX\n", fvf, hr);
        return 0;
    }
    IDirect3DVertexBuffer_Lock(b, DDLOCK_WAIT, (void **)&p, &size);
    for (i = 0; i < 3; ++i) {
        *p++ = 0;
        *p++ = 0;
        *p++ = deep[i];
        if ((fvf & D3DFVF_POSITION_MASK) == D3DFVF_XYZRHW)
            *p++ = 1 / deep[i];
        if (fvf & D3DFVF_NORMAL) {
            *p++ = 0;
            *p++ = 0;
            *p++ = -1;
        }
        if (fvf & D3DFVF_DIFFUSE)
            *(DWORD *)p++ = 0x80406020;
        if (fvf & D3DFVF_SPECULAR)
            *(DWORD *)p++ = 0x40102030;
        *p++ = 0.25f;
        *p++ = 0.75f;
    }
    IDirect3DVertexBuffer_Unlock(b);
    return b;
}

static void run(IDirect3DVertexBuffer *src, DWORD to, DWORD op, DWORD flags, const char *what)
{
    D3DVERTEXBUFFERDESC d;
    IDirect3DVertexBuffer *b = 0;
    BYTE *p;
    DWORD size;
    int i;
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    d.dwFVF = to;
    d.dwNumVertices = 3;
    hr = IDirect3D3_CreateVertexBuffer(d3d, &d, &b, 0, 0);
    if (hr) {
        fprintf(out, "destination %lX: %08lX\n", to, hr);
        return;
    }
    IDirect3DVertexBuffer_Lock(b, DDLOCK_WAIT, (void **)&p, &size);
    for (i = 0; i < 3; ++i) {
        DWORD *w = (DWORD *)(p + i * size / 3);
        memset(w, 0, size / 3);
        w[4] = 0x11223344;
        w[5] = 0x55667788;
    }
    IDirect3DVertexBuffer_Unlock(b);
    hr = IDirect3DVertexBuffer_ProcessVertices(b, op, 0, 3, src, 0, dev, flags);
    fprintf(out, "%s: %08lX", what, hr);
    IDirect3DVertexBuffer_Lock(b, DDLOCK_WAIT, (void **)&p, &size);
    for (i = 0; i < 3; ++i) {
        DWORD *w = (DWORD *)(p + i * size / 3);
        fprintf(out, "  %08lX %08lX", w[4], w[5]);
        if (to != 0x1C4)
            fprintf(out, " (z %.3f, rhw %.3f)", ((float *)w)[2], ((float *)w)[3]);
    }
    fprintf(out, "\n");
    IDirect3DVertexBuffer_Unlock(b);
    IDirect3DVertexBuffer_Release(b);
}

static DWORD bits(float f)
{
    return *(DWORD *)&f;
}

static void rs(D3DRENDERSTATETYPE state, DWORD value)
{
    IDirect3DDevice3_SetRenderState(dev, state, value);
}

static void light(D3DLIGHTSTATETYPE state, DWORD value)
{
    IDirect3DDevice3_SetLightState(dev, state, value);
}

static void device(REFCLSID id, const char *name, IDirectDrawSurface4 *target)
{
    static const DWORD formats[] = {0x112, 0x152, 0x192, 0x1D2, 0x1C4, 0x142, 0x1C2};
    static const DWORD ops[] = {1, 0x401};
    static const float unit[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    static const float view[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.01f, 1, 0, 0, -1.01f, 0};
    D3DVIEWPORT2 v;
    D3DMATERIAL m;
    D3DLIGHT2 l;
    IDirect3DMaterial3 *material;
    IDirect3DLight *lamp;
    D3DMATERIALHANDLE handle = 0;
    int f, o, g, s, k;
    char what[120];
    HRESULT hr = IDirect3D3_CreateDevice(d3d, id, target, &dev, 0);
    fprintf(out, "== %s: %08lX\n", name, hr);
    if (hr)
        return;
    IDirect3D3_CreateViewport(d3d, &vp, 0);
    IDirect3DDevice3_AddViewport(dev, vp);
    memset(&v, 0, sizeof v);
    v.dwSize = sizeof v;
    v.dwWidth = v.dwHeight = 64;
    v.dvClipX = -1;
    v.dvClipY = 1;
    v.dvClipWidth = v.dvClipHeight = 2;
    v.dvMaxZ = 1;
    IDirect3DViewport3_SetViewport2(vp, &v);
    IDirect3DDevice3_SetCurrentViewport(dev, vp);
    IDirect3DDevice3_SetTransform(dev, D3DTRANSFORMSTATE_WORLD, (D3DMATRIX *)unit);
    IDirect3DDevice3_SetTransform(dev, D3DTRANSFORMSTATE_VIEW, (D3DMATRIX *)unit);
    IDirect3DDevice3_SetTransform(dev, D3DTRANSFORMSTATE_PROJECTION, (D3DMATRIX *)view);
    memset(&m, 0, sizeof m);
    m.dwSize = sizeof m;
    m.diffuse.r = m.diffuse.g = 0.5f;
    m.diffuse.a = 0.25f;
    m.specular.b = 1;
    m.specular.a = 0.75f;
    m.power = 1;
    m.dwRampSize = 1;
    IDirect3D3_CreateMaterial(d3d, &material, 0);
    IDirect3DMaterial3_SetMaterial(material, &m);
    IDirect3DMaterial3_GetHandle(material, dev, &handle);
    memset(&l, 0, sizeof l);
    l.dwSize = sizeof l;
    l.dltType = D3DLIGHT_DIRECTIONAL;
    l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
    l.dvDirection.z = 1;
    l.dwFlags = D3DLIGHT_ACTIVE;
    IDirect3D3_CreateLight(d3d, &lamp, 0);
    IDirect3DLight_SetLight(lamp, (D3DLIGHT *)&l);
    IDirect3DViewport3_AddLight(vp, lamp);
    light(D3DLIGHTSTATE_FOGSTART, bits(10));
    light(D3DLIGHTSTATE_FOGEND, bits(20));
    for (f = 0; f < 7; ++f) {
        IDirect3DVertexBuffer *src = source(formats[f]);
        if (!src)
            continue;
        /* g: FOGENABLE and the vertex fog's mode; s: the material and
           SPECULARENABLE */
        for (g = 0; g < 4; ++g) {
            rs(D3DRENDERSTATE_FOGENABLE, g & 1);
            light(D3DLIGHTSTATE_FOGMODE, g & 2 ? D3DFOG_LINEAR : D3DFOG_NONE);
            for (o = 0; o < 2; ++o)
                for (s = 0; s < 4; ++s) {
                    light(D3DLIGHTSTATE_MATERIAL, s & 1 ? handle : 0);
                    rs(D3DRENDERSTATE_SPECULARENABLE, s >> 1);
                    for (k = 0; k < 2; ++k) {
                        sprintf(what, "from %lX, fog %d, mode %d, op %lX, material %d, specular %d, flags %d",
                                formats[f], g & 1, g >> 1, ops[o], s & 1, s >> 1, k);
                        run(src, 0x1C4, ops[o], k, what);
                    }
                }
        }
        IDirect3DVertexBuffer_Release(src);
    }
    fflush(out);
    IDirect3DDevice3_Release(dev);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    typedef HRESULT(WINAPI * create)(GUID *, void **, IUnknown *);
    IDirectDraw *dd7p;
    IDirectDraw4 *dd;
    IDirectDrawSurface4 *target, *system;
    DDSURFACEDESC2 d;
    HWND w = CreateWindow("STATIC", "PV6", WS_POPUP, 0, 0, 64, 64, 0, 0, inst, 0);
    create make = (create)GetProcAddress(LoadLibrary("DDRAW.DLL"), "DirectDrawCreate");
    HRESULT hr;
    out = fopen("C:\\PV6.LOG", "w");
    hr = make(0, (void **)&dd7p, 0);
    IDirectDraw_QueryInterface(dd7p, &dd4, (void **)&dd);
    fprintf(out, "DirectDraw %08lX\n", hr);
    IDirectDraw4_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT);
    hr = IDirectDraw4_SetDisplayMode(dd, 640, 480, 16, 0, 0);
    fprintf(out, "mode %08lX\n", hr);
    IDirectDraw4_QueryInterface(dd, &IID_IDirect3D3, (void **)&d3d);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    hr = IDirectDraw4_CreateSurface(dd, &d, &target, 0);
    fprintf(out, "video target %08lX\n", hr);
    if (!hr)
        device(&IID_IDirect3DHALDevice, "HAL", target);
    d.ddsCaps.dwCaps = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    hr = IDirectDraw4_CreateSurface(dd, &d, &system, 0);
    fprintf(out, "system target %08lX\n", hr);
    if (!hr)
        device(&IID_IDirect3DRGBDevice, "RGB", system);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

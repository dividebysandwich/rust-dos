/* PV7.EXE: the colours Direct3D 7's ProcessVertices writes, with the
   vertex fog in the specular one's alpha: which source formats,
   operations, flags and states change them. Logs C:\PV7.LOG. */

#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <ddraw.h>
#include <d3d.h>

static const GUID dd7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static FILE *out;
static IDirect3DDevice7 *dev;
static IDirect3D7 *d3d;

/* Each vertex 5, 15 and 25 deep, in the format `fvf`. */
static IDirect3DVertexBuffer7 *source(DWORD fvf)
{
    static const float deep[3] = {5, 15, 25};
    D3DVERTEXBUFFERDESC d;
    IDirect3DVertexBuffer7 *b = 0;
    float *p;
    DWORD size;
    int i;
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    d.dwFVF = fvf;
    d.dwNumVertices = 3;
    hr = IDirect3D7_CreateVertexBuffer(d3d, &d, &b, 0);
    if (hr) {
        fprintf(out, "source %lX: %08lX\n", fvf, hr);
        return 0;
    }
    IDirect3DVertexBuffer7_Lock(b, DDLOCK_WAIT, (void **)&p, &size);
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
    IDirect3DVertexBuffer7_Unlock(b);
    return b;
}

static void run(IDirect3DVertexBuffer7 *src, DWORD to, DWORD op, DWORD flags, const char *what)
{
    D3DVERTEXBUFFERDESC d;
    IDirect3DVertexBuffer7 *b = 0;
    BYTE *p;
    DWORD size;
    int i;
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    d.dwFVF = to;
    d.dwNumVertices = 3;
    hr = IDirect3D7_CreateVertexBuffer(d3d, &d, &b, 0);
    if (hr) {
        fprintf(out, "destination %lX: %08lX\n", to, hr);
        return;
    }
    IDirect3DVertexBuffer7_Lock(b, DDLOCK_WAIT, (void **)&p, &size);
    for (i = 0; i < 3; ++i) {
        DWORD *w = (DWORD *)(p + i * size / 3);
        memset(w, 0, size / 3);
        w[4] = 0x11223344;
        w[5] = 0x55667788;
    }
    IDirect3DVertexBuffer7_Unlock(b);
    hr = IDirect3DVertexBuffer7_ProcessVertices(b, op, 0, 3, src, 0, dev, flags);
    fprintf(out, "%s: %08lX", what, hr);
    IDirect3DVertexBuffer7_Lock(b, DDLOCK_WAIT, (void **)&p, &size);
    for (i = 0; i < 3; ++i) {
        DWORD *w = (DWORD *)(p + i * size / 3);
        fprintf(out, "  %08lX %08lX", w[4], w[5]);
        if (to != 0x1C4)
            fprintf(out, " (z %.3f, rhw %.3f)", ((float *)w)[2], ((float *)w)[3]);
    }
    fprintf(out, "\n");
    IDirect3DVertexBuffer7_Unlock(b);
    IDirect3DVertexBuffer7_Release(b);
}

static DWORD bits(float f)
{
    return *(DWORD *)&f;
}

static void rs(D3DRENDERSTATETYPE state, DWORD value)
{
    IDirect3DDevice7_SetRenderState(dev, state, value);
}

static void device(REFCLSID id, const char *name, IDirectDrawSurface7 *target)
{
    static const DWORD formats[] = {0x112, 0x152, 0x192, 0x1D2, 0x1C4};
    static const DWORD ops[] = {1, 5, 0x401, 0x405};
    static const char *fogs[] = {"no fog", "vertex", "table", "vertex, off"};
    static const float unit[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    static const float view[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.01f, 1, 0, 0, -1.01f, 0};
    D3DVIEWPORT7 vp = {0, 0, 64, 64, 0, 1};
    D3DMATERIAL7 m;
    D3DLIGHT7 l;
    int f, o, g, s, k;
    char what[120];
    HRESULT hr = IDirect3D7_CreateDevice(d3d, id, target, &dev);
    fprintf(out, "== %s: %08lX\n", name, hr);
    if (hr)
        return;
    IDirect3DDevice7_SetViewport(dev, &vp);
    IDirect3DDevice7_SetTransform(dev, D3DTRANSFORMSTATE_WORLD, (D3DMATRIX *)unit);
    IDirect3DDevice7_SetTransform(dev, D3DTRANSFORMSTATE_VIEW, (D3DMATRIX *)unit);
    IDirect3DDevice7_SetTransform(dev, D3DTRANSFORMSTATE_PROJECTION, (D3DMATRIX *)view);
    memset(&m, 0, sizeof m);
    m.diffuse.r = m.diffuse.g = 0.5f;
    m.diffuse.a = 0.25f;
    m.specular.b = 1;
    m.specular.a = 0.75f;
    m.power = 1;
    IDirect3DDevice7_SetMaterial(dev, &m);
    memset(&l, 0, sizeof l);
    l.dltType = D3DLIGHT_DIRECTIONAL;
    l.dcvDiffuse.r = l.dcvDiffuse.g = l.dcvDiffuse.b = 1;
    l.dcvSpecular = l.dcvDiffuse;
    l.dvDirection.z = 1;
    IDirect3DDevice7_SetLight(dev, 0, &l);
    IDirect3DDevice7_LightEnable(dev, 0, TRUE);
    rs(D3DRENDERSTATE_FOGSTART, bits(10));
    rs(D3DRENDERSTATE_FOGEND, bits(20));
    for (f = 0; f < 5; ++f) {
        IDirect3DVertexBuffer7 *src = source(formats[f]);
        if (!src)
            continue;
        for (g = 0; g < 4; ++g) {
            rs(D3DRENDERSTATE_FOGENABLE, g == 1 || g == 2);
            rs(D3DRENDERSTATE_FOGVERTEXMODE, g & 1 ? D3DFOG_LINEAR : D3DFOG_NONE);
            rs(D3DRENDERSTATE_FOGTABLEMODE, g == 2 ? D3DFOG_LINEAR : D3DFOG_NONE);
            for (o = 0; o < 4; ++o)
                for (s = 0; s < 4; ++s) {
                    /* s: LIGHTING and SPECULARENABLE */
                    rs(D3DRENDERSTATE_LIGHTING, s & 1);
                    rs(D3DRENDERSTATE_SPECULARENABLE, s >> 1);
                    for (k = 0; k < 2; ++k) {
                        sprintf(what, "from %lX, %s, op %lX, lighting %d, specular %d, flags %d",
                                formats[f], fogs[g], ops[o], s & 1, s >> 1, k);
                        run(src, 0x1C4, ops[o], k, what);
                    }
                }
        }
        IDirect3DVertexBuffer7_Release(src);
    }
    /* Vertex fog with table fog on too, sources without a normal, and a
       material whose power gives no highlight. */
    for (f = 0; f < 4; ++f) {
        static const DWORD more[] = {0x152, 0x1C2, 0x142, 0x1D2};
        IDirect3DVertexBuffer7 *src = source(more[f]);
        if (!src)
            continue;
        for (g = 0; g < 4; ++g) {
            rs(D3DRENDERSTATE_FOGENABLE, g & 1);
            rs(D3DRENDERSTATE_FOGVERTEXMODE, D3DFOG_LINEAR);
            rs(D3DRENDERSTATE_FOGTABLEMODE, g & 1 ? D3DFOG_LINEAR : D3DFOG_NONE);
            m.power = g & 2 ? 0.0f : 1.0f;
            IDirect3DDevice7_SetMaterial(dev, &m);
            for (s = 0; s < 4; ++s) {
                rs(D3DRENDERSTATE_LIGHTING, s & 1);
                rs(D3DRENDERSTATE_SPECULARENABLE, s >> 1);
                for (k = 0; k < 2; ++k) {
                    for (o = 0; o < 2; ++o) {
                        sprintf(what, "from %lX, %s, power %d, op %d, lighting %d, specular %d, flags %d",
                                more[f], g & 1 ? "vertex and table" : "no fog", !(g & 2), o ? 401 : 1, s & 1,
                                s >> 1, k);
                        run(src, 0x1C4, o ? 0x401 : 1, k, what);
                    }
                }
            }
        }
        IDirect3DVertexBuffer7_Release(src);
    }
    /* The position, from vertices that are transformed already too, into
       a buffer without a specular colour. */
    rs(D3DRENDERSTATE_FOGENABLE, TRUE);
    rs(D3DRENDERSTATE_FOGVERTEXMODE, D3DFOG_LINEAR);
    rs(D3DRENDERSTATE_FOGTABLEMODE, D3DFOG_NONE);
    for (f = 1; f < 5; f += 3) {
        IDirect3DVertexBuffer7 *src = source(formats[f]);
        sprintf(what, "from %lX to 144, vertex, op 1", formats[f]);
        if (src)
            run(src, 0x144, 1, 0, what);
    }
    fflush(out);
    IDirect3DDevice7_Release(dev);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    typedef HRESULT(WINAPI * create)(GUID *, void **, REFIID, IUnknown *);
    IDirectDraw7 *dd;
    IDirectDrawSurface7 *target, *system;
    DDSURFACEDESC2 d;
    HWND w = CreateWindow("STATIC", "PV7", WS_POPUP, 0, 0, 64, 64, 0, 0, inst, 0);
    create make = (create)GetProcAddress(LoadLibrary("DDRAW.DLL"), "DirectDrawCreateEx");
    HRESULT hr;
    out = fopen("C:\\PV7.LOG", "w");
    hr = make(0, (void **)&dd, &dd7, 0);
    fprintf(out, "DirectDraw %08lX\n", hr);
    IDirectDraw7_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT);
    hr = IDirectDraw7_SetDisplayMode(dd, 640, 480, 16, 0, 0);
    fprintf(out, "mode %08lX\n", hr);
    IDirectDraw7_QueryInterface(dd, &IID_IDirect3D7, (void **)&d3d);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    hr = IDirectDraw7_CreateSurface(dd, &d, &target, 0);
    fprintf(out, "video target %08lX\n", hr);
    if (!hr)
        device(&IID_IDirect3DHALDevice, "HAL", target);
    d.ddsCaps.dwCaps = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    hr = IDirectDraw7_CreateSurface(dd, &d, &system, 0);
    fprintf(out, "system target %08lX\n", hr);
    if (!hr)
        device(&IID_IDirect3DRGBDevice, "RGB", system);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

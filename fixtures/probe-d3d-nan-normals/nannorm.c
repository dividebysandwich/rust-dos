/* NANNORM.EXE: the colours Direct3D lights vertices with whose normals hold
   no numbers, as a program gives them that puts colours where the normal
   goes. Writes C:\NANNORM.TXT (README.md). */
#define COBJMACROS
#define DIRECT3D_VERSION 0x0700
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>
#include <stdio.h>

#define COUNT(a) ((int)(sizeof(a) / sizeof *(a)))

/* The normal as the bits the program gives. */
typedef struct {
    float x, y, z;
    DWORD normal[3];
    float u, v;
} VERTEX;

#define ONE_BACK 0xBF800000 /* -1 */

static const struct {
    const char *name;
    DWORD bits[3];
} normals[] = {
    { "0 0 -1", { 0, 0, ONE_BACK } },
    { "0 0 0", { 0, 0, 0 } },
    { "0 0 1", { 0, 0, 0x3F800000 } },
    { "0 FFFFFFFF 0", { 0, 0xFFFFFFFF, 0 } },
    { "0 FFFFFFFF -1", { 0, 0xFFFFFFFF, ONE_BACK } },
    { "0 7FFFFFFF -1", { 0, 0x7FFFFFFF, ONE_BACK } },
    { "0 7FC00000 0", { 0, 0x7FC00000, 0 } },
    { "FFC00000 three times", { 0xFFC00000, 0xFFC00000, 0xFFC00000 } },
    { "7FC00000 three times", { 0x7FC00000, 0x7FC00000, 0x7FC00000 } },
    { "FFFFFFFF 0 -1", { 0xFFFFFFFF, 0, ONE_BACK } },
    { "7F800001 0 -1", { 0x7F800001, 0, ONE_BACK } },
    { "0 0 FFC00000", { 0, 0, 0xFFC00000 } },
    { "0 0 7FC00000", { 0, 0, 0x7FC00000 } },
    { "0 7F800001 0", { 0, 0x7F800001, 0 } },
    { "0 0 -infinity", { 0, 0, 0xFF800000 } },
    { "0 infinity -1", { 0, 0x7F800000, ONE_BACK } },
    { "0 FF202020 0", { 0, 0xFF202020, 0 } },
};

static FILE *out;
static IDirect3D3 *d3d;
static IDirect3DDevice3 *dev;
static IDirectDrawSurface4 *target;
static IDirect3DLight *light;
static IDirect3DMaterial3 *material;
static IDirect3DVertexBuffer *from, *to;

static void fill(VERTEX *v, float x, float y, const DWORD *normal)
{
    memset(v, 0, sizeof *v);
    v->x = x, v->y = y, v->z = .5f;
    memcpy(v->normal, normal, sizeof v->normal);
}

/* The colours ProcessVertices lights a vertex with. */
static void processed(const DWORD *normal)
{
    void *p;
    DWORD size;
    HRESULT hr = IDirect3DVertexBuffer_Lock(from, DDLOCK_WAIT, &p, &size);
    if (!hr) {
        fill(p, 0, 0, normal);
        IDirect3DVertexBuffer_Unlock(from);
        IDirect3DDevice3_BeginScene(dev);
        hr = IDirect3DVertexBuffer_ProcessVertices(to, D3DVOP_TRANSFORM | D3DVOP_LIGHT, 0, 1, from, 0, dev, 0);
        IDirect3DDevice3_EndScene(dev);
    }
    if (!hr)
        hr = IDirect3DVertexBuffer_Lock(to, DDLOCK_WAIT, &p, &size);
    if (hr) {
        fprintf(out, " %08lX", (long)hr);
        return;
    }
    fprintf(out, " %06lX/%06lX", ((D3DTLVERTEX *)p)->color & 0xFFFFFF, ((D3DTLVERTEX *)p)->specular & 0xFFFFFF);
    IDirect3DVertexBuffer_Unlock(to);
}

static WORD index[6] = { 0, 1, 2, 2, 1, 3 };

static void quad(VERTEX *v, const DWORD *normal)
{
    fill(&v[0], -1, 1, normal);
    fill(&v[1], 1, 1, normal);
    fill(&v[2], -1, -1, normal);
    fill(&v[3], 1, -1, normal);
}

/* The 5-6-5 pixel in the middle of a quad whose vertices have the normal. */
static void drawn(const DWORD *normal)
{
    VERTEX v[4];
    DDSURFACEDESC2 sd;
    DDBLTFX fx;
    HRESULT hr;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0x001F;
    IDirectDrawSurface4_Blt(target, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    quad(v, normal);
    IDirect3DDevice3_BeginScene(dev);
    hr = IDirect3DDevice3_DrawIndexedPrimitive(dev, D3DPT_TRIANGLELIST, D3DFVF_VERTEX, v, 4, index, 6, 0);
    IDirect3DDevice3_EndScene(dev);
    /* A card draws after the call that asked for it has come back. */
    Sleep(20);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    if (!hr)
        hr = IDirectDrawSurface4_Lock(target, 0, &sd, DDLOCK_WAIT, 0);
    if (hr) {
        fprintf(out, " %08lX", (long)hr);
        return;
    }
    fprintf(out, " %04X", ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[32]);
    IDirectDrawSurface4_Unlock(target, 0);
}

static void set_material(void)
{
    D3DMATERIAL m;
    D3DMATERIALHANDLE h;
    memset(&m, 0, sizeof m);
    m.dwSize = sizeof m;
    m.diffuse.r = m.diffuse.g = m.diffuse.b = m.diffuse.a = .5f;
    m.ambient.r = m.ambient.g = m.ambient.b = .5f;
    m.specular.r = m.specular.g = m.specular.b = .25f;
    m.emissive.r = .125f;
    m.power = 5;
    m.dwRampSize = 16;
    IDirect3DMaterial3_SetMaterial(material, &m);
    IDirect3DMaterial3_GetHandle(material, dev, &h);
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_MATERIAL, h);
}

static void set_light(int type, int two)
{
    D3DLIGHT2 l;
    memset(&l, 0, sizeof l);
    l.dwSize = two ? sizeof l : sizeof(D3DLIGHT);
    l.dltType = type;
    l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
    l.dvPosition.z = -4.5f;
    l.dvDirection.z = 1;
    l.dvRange = 100;
    l.dvAttenuation0 = 1;
    l.dvFalloff = 1;
    l.dvTheta = .5f, l.dvPhi = 1;
    l.dwFlags = D3DLIGHT_ACTIVE;
    fprintf(out, " %s, light type %d: %08lX\n", two ? "D3DLIGHT2" : "D3DLIGHT", type,
            (long)IDirect3DLight_SetLight(light, (D3DLIGHT *)&l));
}

static void device(IDirectDraw4 *dd, const GUID *id, const char *name, int hal)
{
    static const float one[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
    IDirect3DViewport3 *view;
    DDSURFACEDESC2 sd;
    D3DVIEWPORT2 vp;
    D3DVERTEXBUFFERDESC bd;
    HRESULT hr;
    int two, type, i, t;
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 64, sd.dwHeight = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | (hal ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0xF800;
    sd.ddpfPixelFormat.dwGBitMask = 0x07E0;
    sd.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = IDirectDraw4_CreateSurface(dd, &sd, &target, 0);
    if (!hr)
        hr = IDirect3D3_CreateDevice(d3d, id, target, &dev, 0);
    fprintf(out, "IDirect3DDevice3 %s: %08lX\n", name, (long)hr);
    if (hr)
        return;
    IDirect3D3_CreateViewport(d3d, &view, 0);
    IDirect3DDevice3_AddViewport(dev, view);
    memset(&vp, 0, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = 64, vp.dwHeight = 16;
    vp.dvClipX = -1, vp.dvClipY = 1, vp.dvClipWidth = 2, vp.dvClipHeight = 2, vp.dvMaxZ = 1;
    IDirect3DViewport3_SetViewport2(view, &vp);
    IDirect3DDevice3_SetCurrentViewport(dev, view);
    IDirect3D3_CreateLight(d3d, &light, 0);
    IDirect3DViewport3_AddLight(view, light);
    IDirect3D3_CreateMaterial(d3d, &material, 0);
    memset(&bd, 0, sizeof bd);
    bd.dwSize = sizeof bd;
    bd.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    bd.dwNumVertices = 1;
    bd.dwFVF = D3DFVF_VERTEX;
    IDirect3D3_CreateVertexBuffer(d3d, &bd, &from, 0, 0);
    bd.dwFVF = D3DFVF_TLVERTEX;
    IDirect3D3_CreateVertexBuffer(d3d, &bd, &to, 0, 0);
    for (t = D3DTRANSFORMSTATE_WORLD; t <= D3DTRANSFORMSTATE_PROJECTION; t++)
        IDirect3DDevice3_SetTransform(dev, t, (D3DMATRIX *)one);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_ZENABLE, 0);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_DITHERENABLE, 0);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_SPECULARENABLE, 1);
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, 0x808080);
    set_material();
    for (two = 0; two < 2; two++)
        for (type = D3DLIGHT_POINT; type <= D3DLIGHT_GLSPOT; type++) {
            set_light(type, two);
            for (i = 0; i < COUNT(normals); i++) {
                fprintf(out, "  %s:", normals[i].name);
                processed(normals[i].bits);
                drawn(normals[i].bits);
                fprintf(out, "\n");
                fflush(out);
            }
        }
    IDirect3DVertexBuffer_Release(from);
    IDirect3DVertexBuffer_Release(to);
    IDirect3DViewport3_DeleteLight(view, light);
    IDirect3DLight_Release(light);
    IDirect3DMaterial3_Release(material);
    IDirect3DDevice3_DeleteViewport(dev, view);
    IDirect3DViewport3_Release(view);
    IDirect3DDevice3_Release(dev);
    IDirectDrawSurface4_Release(target);
}

/* The same quad drawn by a device of IDirect3D2, with each kind of light. */
static void device2(IDirectDraw *dd, const GUID *id, const char *name, int hal)
{
    static const float one[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
    IDirect3D2 *d3d2;
    IDirect3DDevice2 *dev2 = 0;
    IDirect3DViewport2 *view;
    IDirect3DMaterial2 *mat;
    IDirectDrawSurface *surface;
    DDSURFACEDESC sd;
    D3DVIEWPORT2 vp;
    D3DMATERIAL m;
    D3DMATERIALHANDLE h;
    HRESULT hr;
    int type, two, i, t;
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 64, sd.dwHeight = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | (hal ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0xF800;
    sd.ddpfPixelFormat.dwGBitMask = 0x07E0;
    sd.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d3d2);
    if (!hr)
        hr = IDirectDraw_CreateSurface(dd, &sd, &surface, 0);
    if (!hr)
        hr = IDirect3D2_CreateDevice(d3d2, id, surface, &dev2);
    fprintf(out, "IDirect3DDevice2 %s: %08lX\n", name, (long)hr);
    if (hr)
        return;
    IDirect3D2_CreateViewport(d3d2, &view, 0);
    IDirect3DDevice2_AddViewport(dev2, view);
    memset(&vp, 0, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = 64, vp.dwHeight = 16;
    vp.dvClipX = -1, vp.dvClipY = 1, vp.dvClipWidth = 2, vp.dvClipHeight = 2, vp.dvMaxZ = 1;
    IDirect3DViewport2_SetViewport2(view, &vp);
    IDirect3DDevice2_SetCurrentViewport(dev2, view);
    IDirect3D2_CreateLight(d3d2, &light, 0);
    IDirect3DViewport2_AddLight(view, light);
    IDirect3D2_CreateMaterial(d3d2, &mat, 0);
    memset(&m, 0, sizeof m);
    m.dwSize = sizeof m;
    m.diffuse.r = m.diffuse.g = m.diffuse.b = m.diffuse.a = .5f;
    m.ambient.r = m.ambient.g = m.ambient.b = .5f;
    m.specular.r = m.specular.g = m.specular.b = .25f;
    m.emissive.r = .125f;
    m.power = 5;
    m.dwRampSize = 16;
    IDirect3DMaterial2_SetMaterial(mat, &m);
    IDirect3DMaterial2_GetHandle(mat, dev2, &h);
    IDirect3DDevice2_SetLightState(dev2, D3DLIGHTSTATE_MATERIAL, h);
    IDirect3DDevice2_SetLightState(dev2, D3DLIGHTSTATE_AMBIENT, 0x808080);
    for (t = D3DTRANSFORMSTATE_WORLD; t <= D3DTRANSFORMSTATE_PROJECTION; t++)
        IDirect3DDevice2_SetTransform(dev2, t, (D3DMATRIX *)one);
    IDirect3DDevice2_SetRenderState(dev2, D3DRENDERSTATE_ZENABLE, 0);
    IDirect3DDevice2_SetRenderState(dev2, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice2_SetRenderState(dev2, D3DRENDERSTATE_DITHERENABLE, 0);
    IDirect3DDevice2_SetRenderState(dev2, D3DRENDERSTATE_SPECULARENABLE, 1);
    for (two = 0; two < 2; two++)
        for (type = D3DLIGHT_POINT; type <= D3DLIGHT_DIRECTIONAL; type++) {
            set_light(type, two);
            for (i = 0; i < COUNT(normals); i++) {
                VERTEX v[4];
                DDBLTFX fx;
                memset(&fx, 0, sizeof fx);
                fx.dwSize = sizeof fx;
                fx.dwFillColor = 0x001F;
                IDirectDrawSurface_Blt(surface, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
                quad(v, normals[i].bits);
                IDirect3DDevice2_BeginScene(dev2);
                hr = IDirect3DDevice2_DrawIndexedPrimitive(dev2, D3DPT_TRIANGLELIST, D3DVT_VERTEX, v, 4, index, 6, 0);
                IDirect3DDevice2_EndScene(dev2);
                Sleep(20);
                memset(&sd, 0, sizeof sd);
                sd.dwSize = sizeof sd;
                if (!hr)
                    hr = IDirectDrawSurface_Lock(surface, 0, &sd, DDLOCK_WAIT, 0);
                fprintf(out, "  %s:", normals[i].name);
                if (hr) {
                    fprintf(out, " %08lX\n", (long)hr);
                    continue;
                }
                fprintf(out, " %04X\n", ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[32]);
                IDirectDrawSurface_Unlock(surface, 0);
                fflush(out);
            }
        }
    IDirect3DDevice2_Release(dev2);
    IDirectDrawSurface_Release(surface);
}

/* The same by IDirect3DDevice7, whose lights have an ambient colour of
   their own (green here), without and with D3DRENDERSTATE_NORMALIZENORMALS. */
static void device7(const GUID *id, const char *name, int hal)
{
    static const float one[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
    IDirectDraw7 *dd;
    IDirect3D7 *d3d7;
    IDirect3DDevice7 *dev7 = 0;
    IDirectDrawSurface7 *surface;
    IDirect3DVertexBuffer7 *from7, *to7;
    D3DVERTEXBUFFERDESC bd;
    DDSURFACEDESC2 sd;
    D3DVIEWPORT7 vp;
    D3DMATERIAL7 m;
    HRESULT hr;
    int type, unit, i, t;
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 64, sd.dwHeight = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | (hal ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0xF800;
    sd.ddpfPixelFormat.dwGBitMask = 0x07E0;
    sd.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = DirectDrawCreateEx(0, (void **)&dd, &IID_IDirectDraw7, 0);
    if (!hr)
        hr = IDirectDraw7_SetCooperativeLevel(dd, 0, DDSCL_NORMAL);
    if (!hr)
        hr = IDirectDraw7_QueryInterface(dd, &IID_IDirect3D7, (void **)&d3d7);
    if (!hr)
        hr = IDirectDraw7_CreateSurface(dd, &sd, &surface, 0);
    if (!hr)
        hr = IDirect3D7_CreateDevice(d3d7, id, surface, &dev7);
    fprintf(out, "IDirect3DDevice7 %s: %08lX\n", name, (long)hr);
    if (hr)
        return;
    memset(&vp, 0, sizeof vp);
    vp.dwWidth = 64, vp.dwHeight = 16, vp.dvMaxZ = 1;
    IDirect3DDevice7_SetViewport(dev7, &vp);
    memset(&bd, 0, sizeof bd);
    bd.dwSize = sizeof bd;
    bd.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    bd.dwNumVertices = 1;
    bd.dwFVF = D3DFVF_VERTEX;
    IDirect3D7_CreateVertexBuffer(d3d7, &bd, &from7, 0);
    bd.dwFVF = D3DFVF_TLVERTEX;
    IDirect3D7_CreateVertexBuffer(d3d7, &bd, &to7, 0);
    memset(&m, 0, sizeof m);
    m.diffuse.r = m.diffuse.g = m.diffuse.b = m.diffuse.a = .5f;
    m.ambient.r = m.ambient.g = m.ambient.b = .5f;
    m.specular.r = m.specular.g = m.specular.b = .25f;
    m.emissive.r = .125f;
    m.power = 5;
    IDirect3DDevice7_SetMaterial(dev7, &m);
    for (t = D3DTRANSFORMSTATE_WORLD; t <= D3DTRANSFORMSTATE_PROJECTION; t++)
        IDirect3DDevice7_SetTransform(dev7, t, (D3DMATRIX *)one);
    IDirect3DDevice7_SetRenderState(dev7, D3DRENDERSTATE_ZENABLE, 0);
    IDirect3DDevice7_SetRenderState(dev7, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice7_SetRenderState(dev7, D3DRENDERSTATE_DITHERENABLE, 0);
    IDirect3DDevice7_SetRenderState(dev7, D3DRENDERSTATE_SPECULARENABLE, 1);
    IDirect3DDevice7_SetRenderState(dev7, D3DRENDERSTATE_LIGHTING, 1);
    IDirect3DDevice7_SetRenderState(dev7, D3DRENDERSTATE_AMBIENT, 0x808080);
    for (unit = 0; unit < 2; unit++)
        for (type = D3DLIGHT_POINT; type <= D3DLIGHT_DIRECTIONAL; type++) {
            D3DLIGHT7 l;
            memset(&l, 0, sizeof l);
            l.dltType = type;
            l.dcvDiffuse.r = l.dcvDiffuse.g = l.dcvDiffuse.b = 1;
            l.dcvSpecular = l.dcvDiffuse;
            l.dcvAmbient.g = .25f;
            l.dvPosition.z = -4.5f;
            l.dvDirection.z = 1;
            l.dvRange = 100;
            l.dvAttenuation0 = 1;
            l.dvFalloff = 1;
            l.dvTheta = .5f, l.dvPhi = 1;
            hr = IDirect3DDevice7_SetLight(dev7, 0, &l);
            IDirect3DDevice7_LightEnable(dev7, 0, TRUE);
            IDirect3DDevice7_SetRenderState(dev7, D3DRENDERSTATE_NORMALIZENORMALS, unit);
            fprintf(out, " D3DLIGHT7, light type %d, NORMALIZENORMALS %d: %08lX\n", type, unit, (long)hr);
            for (i = 0; i < COUNT(normals); i++) {
                VERTEX v[4];
                DDBLTFX fx;
                void *p;
                DWORD size;
                fprintf(out, "  %s:", normals[i].name);
                hr = IDirect3DVertexBuffer7_Lock(from7, DDLOCK_WAIT, &p, &size);
                if (!hr) {
                    fill(p, 0, 0, normals[i].bits);
                    IDirect3DVertexBuffer7_Unlock(from7);
                    IDirect3DDevice7_BeginScene(dev7);
                    hr = IDirect3DVertexBuffer7_ProcessVertices(to7, D3DVOP_TRANSFORM | D3DVOP_LIGHT, 0, 1, from7, 0,
                                                                dev7, 0);
                    IDirect3DDevice7_EndScene(dev7);
                }
                if (!hr)
                    hr = IDirect3DVertexBuffer7_Lock(to7, DDLOCK_WAIT, &p, &size);
                if (hr)
                    fprintf(out, " %08lX", (long)hr);
                else {
                    fprintf(out, " %06lX/%06lX", ((D3DTLVERTEX *)p)->color & 0xFFFFFF,
                            ((D3DTLVERTEX *)p)->specular & 0xFFFFFF);
                    IDirect3DVertexBuffer7_Unlock(to7);
                }
                memset(&fx, 0, sizeof fx);
                fx.dwSize = sizeof fx;
                fx.dwFillColor = 0x001F;
                IDirectDrawSurface7_Blt(surface, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
                quad(v, normals[i].bits);
                IDirect3DDevice7_BeginScene(dev7);
                hr = IDirect3DDevice7_DrawIndexedPrimitive(dev7, D3DPT_TRIANGLELIST, D3DFVF_VERTEX, v, 4, index, 6, 0);
                IDirect3DDevice7_EndScene(dev7);
                Sleep(20);
                memset(&sd, 0, sizeof sd);
                sd.dwSize = sizeof sd;
                if (!hr)
                    hr = IDirectDrawSurface7_Lock(surface, 0, &sd, DDLOCK_WAIT, 0);
                if (hr) {
                    fprintf(out, " %08lX\n", (long)hr);
                    continue;
                }
                fprintf(out, " %04X\n", ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[32]);
                IDirectDrawSurface7_Unlock(surface, 0);
                fflush(out);
            }
        }
    IDirect3DVertexBuffer7_Release(from7);
    IDirect3DVertexBuffer7_Release(to7);
    IDirect3DDevice7_Release(dev7);
    IDirectDrawSurface7_Release(surface);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    IDirectDraw *dd1;
    IDirectDraw4 *dd;
    HRESULT hr;
    out = fopen("C:\\NANNORM.TXT", "w");
    if (!out)
        return 1;
    hr = DirectDrawCreate(0, &dd1, 0);
    if (!hr)
        hr = IDirectDraw_SetCooperativeLevel(dd1, 0, DDSCL_NORMAL);
    if (!hr)
        hr = IDirectDraw_QueryInterface(dd1, &IID_IDirectDraw4, (void **)&dd);
    if (!hr)
        hr = IDirectDraw4_QueryInterface(dd, &IID_IDirect3D3, (void **)&d3d);
    fprintf(out, "Direct3D %08lX\n", (long)hr);
    if (!hr) {
        device(dd, &IID_IDirect3DRGBDevice, "RGB", 0);
        device(dd, &IID_IDirect3DHALDevice, "HAL", 1);
        device2(dd1, &IID_IDirect3DRGBDevice, "RGB", 0);
        device2(dd1, &IID_IDirect3DHALDevice, "HAL", 1);
        device7(&IID_IDirect3DRGBDevice, "RGB", 0);
        device7(&IID_IDirect3DHALDevice, "HAL", 1);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

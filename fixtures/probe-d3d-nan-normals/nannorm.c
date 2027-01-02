/* NANNORM.EXE: the colours Direct3D lights vertices with whose normals hold
   no numbers, as a program gives them that puts colours where the normal
   goes. Writes C:\NANNORM.TXT (README.md). */
#define COBJMACROS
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

/* The 5-6-5 pixel in the middle of a quad whose vertices have the normal. */
static void drawn(const DWORD *normal)
{
    static WORD index[6] = { 0, 1, 2, 2, 1, 3 };
    VERTEX v[4];
    DDSURFACEDESC2 sd;
    DDBLTFX fx;
    HRESULT hr;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0x001F;
    IDirectDrawSurface4_Blt(target, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    fill(&v[0], -1, 1, normal);
    fill(&v[1], 1, 1, normal);
    fill(&v[2], -1, -1, normal);
    fill(&v[3], 1, -1, normal);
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
    fprintf(out, "device %s: %08lX\n", name, (long)hr);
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
        for (type = D3DLIGHT_POINT; type <= D3DLIGHT_DIRECTIONAL; type++) {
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
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

/* OLDLIGHT.EXE: the colours Direct3D 6 lights vertices with, for lights of
   Direct3D 3's D3DLIGHT and Direct3D 5's D3DLIGHT2 of each type, range and
   attenuation, normals of several lengths, and objects that a world matrix
   moves, turns and scales. Writes C:\OLDLIGHT.TXT (README.md). */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>
#include <stdio.h>
#include <math.h>

#define COUNT(a) ((int)(sizeof(a) / sizeof *(a)))
typedef struct { float x, y, z, nx, ny, nz; } VERTEX;
#define FVF (D3DFVF_XYZ | D3DFVF_NORMAL)

static FILE *out;
static IDirect3D3 *d3d;
static IDirect3DDevice3 *dev;
static IDirect3DViewport3 *view;
static IDirectDrawSurface4 *target;
static IDirect3DLight *light;
static IDirect3DMaterial3 *material;
static IDirect3DVertexBuffer *from, *to;

/* Set a matrix: `m`, or the identity. */
static void matrix(D3DTRANSFORMSTATETYPE t, const float *m)
{
    static const float one[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 };
    IDirect3DDevice3_SetTransform(dev, t, (D3DMATRIX *)(m ? m : one));
}

static void set_material(float diffuse, float ambient, float specular, float power)
{
    D3DMATERIAL m;
    D3DMATERIALHANDLE h;
    memset(&m, 0, sizeof m);
    m.dwSize = sizeof m;
    m.diffuse.r = m.diffuse.g = m.diffuse.b = m.diffuse.a = diffuse;
    m.ambient.r = m.ambient.g = m.ambient.b = m.ambient.a = ambient;
    m.specular.r = m.specular.g = m.specular.b = m.specular.a = specular;
    m.power = power;
    m.dwRampSize = 16;
    IDirect3DMaterial3_SetMaterial(material, &m);
    IDirect3DMaterial3_GetHandle(material, dev, &h);
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_MATERIAL, h);
}

/* A light of D3DLIGHT's size, or D3DLIGHT2's with `flags`. */
static HRESULT set_light(int type, float c, const float *place, const float *dir, float range, DWORD flags)
{
    D3DLIGHT2 l;
    memset(&l, 0, sizeof l);
    l.dwSize = flags ? sizeof l : sizeof(D3DLIGHT);
    l.dltType = type;
    l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = c;
    l.dcvColor.a = 1;
    l.dvPosition.x = place[0], l.dvPosition.y = place[1], l.dvPosition.z = place[2];
    l.dvDirection.x = dir[0], l.dvDirection.y = dir[1], l.dvDirection.z = dir[2];
    l.dvRange = range;
    l.dvAttenuation0 = 1;
    l.dwFlags = flags;
    return IDirect3DLight_SetLight(light, (D3DLIGHT *)&l);
}

/* The colours ProcessVertices lights `v` with. */
static HRESULT process(const VERTEX *v, int n, DWORD *diffuse, DWORD *specular)
{
    void *p;
    DWORD size;
    int i;
    HRESULT hr = IDirect3DVertexBuffer_Lock(from, DDLOCK_WAIT, &p, &size);
    if (hr)
        return hr;
    memcpy(p, v, n * sizeof *v);
    IDirect3DVertexBuffer_Unlock(from);
    IDirect3DDevice3_BeginScene(dev);
    hr = IDirect3DVertexBuffer_ProcessVertices(to, D3DVOP_TRANSFORM | D3DVOP_LIGHT, 0, n, from, 0, dev, 0);
    IDirect3DDevice3_EndScene(dev);
    if (hr || (hr = IDirect3DVertexBuffer_Lock(to, DDLOCK_WAIT, &p, &size)))
        return hr;
    for (i = 0; i < n; i++) {
        diffuse[i] = ((D3DTLVERTEX *)p)[i].color;
        specular[i] = ((D3DTLVERTEX *)p)[i].specular;
    }
    IDirect3DVertexBuffer_Unlock(to);
    return 0;
}

/* The 5-6-5 pixel in the middle of a quad whose vertices all have the
   normal `n`, drawn with DrawIndexedPrimitive. */
static int drawn(const float *n)
{
    static const float corner[4][2] = { { -1, 1 }, { 1, 1 }, { -1, -1 }, { 1, -1 } };
    static WORD index[6] = { 0, 1, 2, 2, 1, 3 };
    VERTEX v[4];
    DDSURFACEDESC2 sd;
    DDBLTFX fx;
    int i, p;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0x001F;
    IDirectDrawSurface4_Blt(target, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    for (i = 0; i < 4; i++) {
        v[i].x = corner[i][0], v[i].y = corner[i][1], v[i].z = .5f;
        v[i].nx = n[0], v[i].ny = n[1], v[i].nz = n[2];
    }
    IDirect3DDevice3_BeginScene(dev);
    if (IDirect3DDevice3_DrawIndexedPrimitive(dev, D3DPT_TRIANGLELIST, FVF, v, 4, index, 6, 0))
        return -1;
    IDirect3DDevice3_EndScene(dev);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    if (IDirectDrawSurface4_Lock(target, 0, &sd, DDLOCK_WAIT, 0))
        return -2;
    p = ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[32];
    IDirectDrawSurface4_Unlock(target, 0);
    return p;
}

/* A normal of each length, turned from the light by each angle. */
static void sweep(const char *what)
{
    static const float lengths[] = { .5f, 1, 1.1f, 1.5f, 2, 3 };
    static const int angles[] = { 0, 5, 10, 15, 20, 30, 45, 60, 75, 85, 95 };
    int i, j;
    for (i = 0; i < COUNT(lengths); i++) {
        VERTEX v[COUNT(angles)];
        DWORD d[COUNT(angles)], s[COUNT(angles)];
        HRESULT hr;
        memset(v, 0, sizeof v);
        for (j = 0; j < COUNT(angles); j++) {
            double a = angles[j] * 3.14159265358979 / 180;
            v[j].z = .5f;
            v[j].nx = (float)(sin(a) * lengths[i]);
            v[j].nz = (float)(-cos(a) * lengths[i]);
        }
        hr = process(v, COUNT(angles), d, s);
        fprintf(out, "  %s, length %.1f: %08lX", what, lengths[i], (long)hr);
        for (j = 0; j < COUNT(angles) && !hr; j++)
            fprintf(out, " | %d %06lX %06lX", angles[j], d[j] & 0xFFFFFF, s[j] & 0xFFFFFF);
        fprintf(out, " | drawn %04X %04X %04X\n", drawn(&v[0].nx), drawn(&v[4].nx), drawn(&v[7].nx));
        fflush(out);
    }
}

/* Vertices off the axis, nearer and further, facing the eye or turned
   10 degrees, under lights of each type, size and attenuation. */
static void lights(void)
{
    static const float at[][3] = { { 0, 0, .5f }, { 1, 1, .5f }, { -1, .5f, .5f }, { 0, 0, 5.5f }, { 3, 0, 15.5f } };
    static const float atts[][3] = { { 1, 0, 0 }, { 0, 1, 0 }, { 0, 0, 1 }, { 1, .5f, 0 }, { 0, 0, 0 }, { 2, 0, 0 } };
    static const float ranges[] = { 0, 100, 8 };
    int two, type, a, r, i, n;
    for (two = 0; two < 2; two++)
        for (type = 1; type <= 5; type++)
            for (a = 0; a < COUNT(atts); a++)
                for (r = 0; r < COUNT(ranges); r++) {
                    VERTEX v[2 * COUNT(at)];
                    DWORD d[2 * COUNT(at)], s[2 * COUNT(at)];
                    D3DLIGHT2 l;
                    HRESULT set, hr;
                    if (r && a != 0 && a != 3)
                        continue;
                    memset(&l, 0, sizeof l);
                    l.dwSize = two ? sizeof l : sizeof(D3DLIGHT);
                    l.dltType = type;
                    l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = .9f;
                    l.dvPosition.z = -4.5f;
                    l.dvDirection.z = 1;
                    l.dvRange = ranges[r];
                    l.dvFalloff = 1;
                    l.dvAttenuation0 = atts[a][0], l.dvAttenuation1 = atts[a][1], l.dvAttenuation2 = atts[a][2];
                    l.dvTheta = .5f, l.dvPhi = 1;
                    l.dwFlags = D3DLIGHT_ACTIVE;
                    set = IDirect3DLight_SetLight(light, (D3DLIGHT *)&l);
                    memset(v, 0, sizeof v);
                    for (i = 0; i < 2 * COUNT(at); i++) {
                        const float *p = at[i / 2];
                        v[i].x = p[0], v[i].y = p[1], v[i].z = p[2];
                        v[i].nx = i & 1 ? .173648f : 0, v[i].nz = i & 1 ? -.984808f : -1;
                    }
                    n = COUNT(v);
                    hr = process(v, n, d, s);
                    fprintf(out, "  %s type %d, attenuation %g %g %g, range %g: %08lX %08lX", two ? "D3DLIGHT2" : "D3DLIGHT",
                            type, atts[a][0], atts[a][1], atts[a][2], ranges[r], (long)set, (long)hr);
                    for (i = 0; i < n && !hr; i++)
                        fprintf(out, " %02lX/%02lX", d[i] & 255, s[i] & 255);
                    fprintf(out, "\n");
                    fflush(out);
                }
}

/* Lights off the axis, on objects moved and turned by a world matrix,
   and vertices off the axis that all face the eye, turned three ways:
   which way a highlight's half-way vector points. */
static void ways(void)
{
    static const float at[][3] = { { 0, 0, 0 }, { 2, 0, 0 }, { 0, 2, 3 } };
    static const float normals[][3] = { { 0, 0, -1 }, { .5f, 0, -.866025f }, { 0, .5f, -.866025f }, { -.5f, 0, -.866025f } };
    static const float worlds[][16] = {
        { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 },
        { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 3, 1, 2, 1 },
        { .8f, 0, .6f, 0, 0, 1, 0, 0, -.6f, 0, .8f, 0, 0, 0, 4, 1 },
        { 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 4, 1 },
    };
    static const float place[][3] = { { 4, 0, -3 }, { -3, 5, -6 }, { 0, 0, -5 } };
    static const float dirs[][3] = { { 0, 0, 0 }, { -.6f, 0, .8f }, { 0, -.6f, .8f } };
    int two, type, w, p, q, i, j;
    for (two = 0; two < 2; two++)
        for (type = 1; type <= 4; type++)
            for (w = 0; w < COUNT(worlds); w++)
                for (p = 0; p < COUNT(place); p++)
                    for (q = 0; q < COUNT(dirs); q++) {
                        VERTEX v[COUNT(at) * COUNT(normals)];
                        DWORD d[COUNT(v)], s[COUNT(v)];
                        D3DLIGHT2 l;
                        HRESULT set, hr;
                        if ((type == 3 && (p || !q)) || (type == 2 && !q) || (type == 4 && q > 1))
                            continue;
                        memset(&l, 0, sizeof l);
                        l.dwSize = two ? sizeof l : sizeof(D3DLIGHT);
                        l.dltType = type;
                        l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
                        l.dvPosition.x = place[p][0], l.dvPosition.y = place[p][1], l.dvPosition.z = place[p][2];
                        l.dvDirection.x = dirs[q][0], l.dvDirection.y = dirs[q][1], l.dvDirection.z = dirs[q][2];
                        l.dvRange = 1000;
                        l.dvAttenuation0 = 1;
                        l.dvTheta = 3, l.dvPhi = 3.1f;
                        l.dwFlags = D3DLIGHT_ACTIVE;
                        set = IDirect3DLight_SetLight(light, (D3DLIGHT *)&l);
                        matrix(D3DTRANSFORMSTATE_WORLD, worlds[w]);
                        for (i = 0; i < COUNT(at); i++)
                            for (j = 0; j < COUNT(normals); j++) {
                                VERTEX *t = &v[i * COUNT(normals) + j];
                                t->x = at[i][0], t->y = at[i][1], t->z = at[i][2];
                                t->nx = normals[j][0], t->ny = normals[j][1], t->nz = normals[j][2];
                            }
                        hr = process(v, COUNT(v), d, s);
                        fprintf(out, "  way %s type %d, world %d, at %g %g %g, to %g %g %g: %08lX %08lX", two ? "D3DLIGHT2" : "D3DLIGHT", type, w,
                                place[p][0], place[p][1], place[p][2], dirs[q][0], dirs[q][1], dirs[q][2], (long)set, (long)hr);
                        for (i = 0; i < COUNT(v) && !hr; i++)
                            fprintf(out, " %02lX/%02lX", d[i] & 255, s[i] & 255);
                        fprintf(out, "\n");
                        fflush(out);
                    }
    /* Attenuation and range on the object that is scaled by 2: the vertices
       are 4.03 to 5.7 from the light in the object's space. */
    for (two = 0; two < 2; two++)
        for (type = 1; type <= 2; type++)
            for (p = 0; p < 2; p++)
                for (q = 0; q < 4; q++) {
                    static const float atts[][3] = { { 1, 0, 0 }, { 0, 1, 0 }, { 0, 0, 1 }, { .2f, .5f, .3f } };
                    static const float ranges[] = { 1000, 20, 9, 7, 5 };
                    for (w = 0; w < COUNT(ranges); w++) {
                        VERTEX v[COUNT(at)];
                        DWORD d[COUNT(v)], s[COUNT(v)];
                        D3DLIGHT2 l;
                        HRESULT hr;
                        if (!two && w)
                            continue;
                        memset(&l, 0, sizeof l);
                        l.dwSize = two ? sizeof l : sizeof(D3DLIGHT);
                        l.dltType = type;
                        l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
                        l.dvPosition.x = place[p][0], l.dvPosition.y = place[p][1], l.dvPosition.z = place[p][2];
                        l.dvDirection.x = dirs[1][0], l.dvDirection.y = dirs[1][1], l.dvDirection.z = dirs[1][2];
                        l.dvRange = ranges[w];
                        l.dvAttenuation0 = atts[q][0], l.dvAttenuation1 = atts[q][1], l.dvAttenuation2 = atts[q][2];
                        l.dvTheta = 3, l.dvPhi = 3.1f;
                        l.dwFlags = D3DLIGHT_ACTIVE;
                        IDirect3DLight_SetLight(light, (D3DLIGHT *)&l);
                        matrix(D3DTRANSFORMSTATE_WORLD, worlds[3]);
                        for (i = 0; i < COUNT(at); i++) {
                            v[i].x = at[i][0], v[i].y = at[i][1], v[i].z = at[i][2];
                            v[i].nx = v[i].ny = 0, v[i].nz = -1;
                        }
                        hr = process(v, COUNT(v), d, s);
                        fprintf(out, "  scaled %s type %d, at %g %g %g, attenuation %g %g %g, range %g: %08lX", two ? "D3DLIGHT2" : "D3DLIGHT", type,
                                place[p][0], place[p][1], place[p][2], atts[q][0], atts[q][1], atts[q][2], ranges[w], (long)hr);
                        for (i = 0; i < COUNT(v) && !hr; i++)
                            fprintf(out, " %02lX/%02lX", d[i] & 255, s[i] & 255);
                        fprintf(out, "\n");
                        fflush(out);
                    }
                }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

static void one(IDirectDraw4 *dd, const GUID *id, const char *name, int hal)
{
    static const float zero[3], toward[3] = { 0, 0, 1 }, place[3] = { 0, 0, -9.5f };
    static const float powers[] = { 1, 5, 20, 40 };
    DDSURFACEDESC2 sd;
    D3DVIEWPORT2 vp;
    D3DVERTEXBUFFERDESC bd;
    HRESULT hr;
    char text[64];
    int i;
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
    bd.dwNumVertices = 64;
    bd.dwFVF = FVF;
    IDirect3D3_CreateVertexBuffer(d3d, &bd, &from, 0, 0);
    bd.dwFVF = D3DFVF_TLVERTEX;
    IDirect3D3_CreateVertexBuffer(d3d, &bd, &to, 0, 0);
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
    matrix(D3DTRANSFORMSTATE_VIEW, 0);
    matrix(D3DTRANSFORMSTATE_PROJECTION, 0);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_ZENABLE, 0);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_DITHERENABLE, 0);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_SPECULARENABLE, 1);
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, 0);
    for (i = 0; i < COUNT(powers); i++) {
        set_material(.5f, 0, .5f, powers[i]);
        hr = set_light(D3DLIGHT_DIRECTIONAL, .5f, zero, toward, 0, 0);
        sprintf(text, "directional %08lX, power %.0f", (long)hr, powers[i]);
        sweep(text);
    }
    set_light(D3DLIGHT_POINT, .5f, place, zero, 0, 0);
    sweep("point, range 0, power 40");
    set_light(D3DLIGHT_POINT, .5f, place, zero, 100, 0);
    sweep("point, range 100, power 40");
    set_light(D3DLIGHT_POINT, .5f, place, zero, 100, D3DLIGHT_ACTIVE);
    sweep("point of D3DLIGHT2, range 100, power 40");
    set_material(.9f, 0, .9f, 5);
    lights();
    set_material(1, 0, 1, 3);
    ways();
    fflush(out);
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
    out = fopen("C:\\OLDLIGHT.TXT", "w");
    hr = DirectDrawCreate(0, &dd1, 0);
    if (!hr)
        hr = IDirectDraw_SetCooperativeLevel(dd1, 0, DDSCL_NORMAL);
    if (!hr)
        hr = IDirectDraw_QueryInterface(dd1, &IID_IDirectDraw4, (void **)&dd);
    if (!hr)
        hr = IDirectDraw4_QueryInterface(dd, &IID_IDirect3D3, (void **)&d3d);
    fprintf(out, "Direct3D %08lX\n", (long)hr);
    if (!hr) {
        fprintf(out, "Each entry: the angle, the diffuse and the specular colour.\n");
        one(dd, &IID_IDirect3DRGBDevice, "RGB", 0);
        one(dd, &IID_IDirect3DHALDevice, "HAL", 1);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

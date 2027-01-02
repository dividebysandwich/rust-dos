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
    /* A card draws after the call that asked for it has come back. */
    Sleep(20);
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
       are 3.5 to 8.15 from the light in the object's space. */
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

/* Print the colours that `v` is lit with. */
static void show(const VERTEX *v, int n)
{
    DWORD d[64], s[64];
    int i;
    HRESULT hr = process(v, n, d, s);
    fprintf(out, " %08lX", (long)hr);
    for (i = 0; i < n && !hr; i++)
        fprintf(out, " %06lX/%06lX", d[i] & 0xFFFFFF, s[i] & 0xFFFFFF);
    fprintf(out, "\n");
    fflush(out);
}

static const char *const NAMES[] = { "D3DLIGHT", "D3DLIGHT2" };

/* A light that is on, of D3DLIGHT or D3DLIGHT2 (`two`). */
static HRESULT place_light(IDirect3DLight *to_set, int two, int type, float r, float g, float b, const float *at,
                           const float *dir, const float *att, float range)
{
    D3DLIGHT2 l;
    memset(&l, 0, sizeof l);
    l.dwSize = two ? sizeof l : sizeof(D3DLIGHT);
    l.dltType = type;
    l.dcvColor.r = r, l.dcvColor.g = g, l.dcvColor.b = b;
    l.dvPosition.x = at[0], l.dvPosition.y = at[1], l.dvPosition.z = at[2];
    l.dvDirection.x = dir[0], l.dvDirection.y = dir[1], l.dvDirection.z = dir[2];
    l.dvRange = range;
    l.dvAttenuation0 = att[0], l.dvAttenuation1 = att[1], l.dvAttenuation2 = att[2];
    l.dvTheta = 3, l.dvPhi = 3.1f;
    l.dwFlags = D3DLIGHT_ACTIVE;
    return IDirect3DLight_SetLight(to_set, (D3DLIGHT *)&l);
}

/* Three places, each with four normals: the vertices of `ways`. */
static int figure(VERTEX *v)
{
    static const float at[][3] = { { 0, 0, 0 }, { 2, 0, 0 }, { 0, 2, 3 } };
    static const float normals[][3] = { { 0, 0, -1 }, { .5f, 0, -.866025f }, { 0, .5f, -.866025f }, { -.5f, 0, -.866025f } };
    int i;
    for (i = 0; i < 12; i++) {
        v[i].x = at[i / 4][0], v[i].y = at[i / 4][1], v[i].z = at[i / 4][2];
        v[i].nx = normals[i % 4][0], v[i].ny = normals[i % 4][1], v[i].nz = normals[i % 4][2];
    }
    return 12;
}

/* Cameras that turn and move, and that scale, and objects that the world
   matrix stretches or flattens. */
static void views(void)
{
    static const float view_m[][16] = {
        { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 },
        { .8f, 0, .6f, 0, 0, 1, 0, 0, -.6f, 0, .8f, 0, 1, -2, 6, 1 },
        { 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 4, 1 },
    };
    static const float world_m[][16] = {
        { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 },
        { .8f, 0, .6f, 0, 0, 1, 0, 0, -.6f, 0, .8f, 0, 0, 0, 4, 1 },
        { 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 4, 1 },
        { 1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 },
        { 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 },
    };
    static const int pairs[][2] = { { 1, 0 }, { 1, 1 }, { 1, 2 }, { 2, 0 }, { 0, 3 }, { 1, 3 }, { 0, 4 } };
    static const float at[][3] = { { 4, 0, -3 }, { -3, 5, -6 } }, to[3] = { -.6f, 0, .8f };
    static const float atts[][3] = { { 1, 0, 0 }, { 0, 1, 0 } };
    VERTEX v[12];
    int n = figure(v), k, two, type, p, a;
    for (k = 0; k < COUNT(pairs); k++)
        for (two = 0; two < 2; two++)
            for (type = 1; type <= 4; type++)
                for (p = 0; p < 2; p++)
                    for (a = 0; a < 2; a++) {
                        if ((type == 3 && p) || (type > 2 && a))
                            continue;
                        matrix(D3DTRANSFORMSTATE_VIEW, view_m[pairs[k][0]]);
                        matrix(D3DTRANSFORMSTATE_WORLD, world_m[pairs[k][1]]);
                        place_light(light, two, type, 1, 1, 1, at[p], to, atts[a], 20);
                        fprintf(out, "  view %d, world %d, %s type %d, at %g %g %g, attenuation %g %g %g:", pairs[k][0],
                                pairs[k][1], NAMES[two], type, at[p][0], at[p][1], at[p][2], atts[a][0], atts[a][1],
                                atts[a][2]);
                        show(v, n);
                    }
    /* A directional light that shines along the axis that worlds 3 and 4 stretch and flatten too. */
    for (k = 1; k < COUNT(world_m); k++)
        for (two = 0; two < 2; two++)
            for (a = 0; a < 2; a++) {
                static const float tilted[] = { -.48f, .6f, .64f };
                matrix(D3DTRANSFORMSTATE_VIEW, view_m[a]);
                matrix(D3DTRANSFORMSTATE_WORLD, world_m[k]);
                place_light(light, two, 3, 1, 1, 1, at[0], tilted, atts[0], 20);
                fprintf(out, "  tilted, view %d, world %d, %s type 3:", a, k, NAMES[two]);
                show(v, n);
            }
    matrix(D3DTRANSFORMSTATE_VIEW, 0);
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* A light from the side and an eye in front: normals that turn away from
   the light and still face the half-way vector. */
static void facing(void)
{
    static const float cosines[] = { .2f, .05f, 0, -.05f, -.1f, -.3f, -.6f };
    static const float moved[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 10, 1 };
    static const float at[3] = { 10, 0, 10 }, to[3] = { -1, 0, 0 }, even[3] = { 1, 0, 0 };
    VERTEX v[COUNT(cosines)];
    int two, type, power, i;
    memset(v, 0, sizeof v);
    for (i = 0; i < COUNT(cosines); i++)
        v[i].nx = cosines[i], v[i].nz = (float)-sqrt(1 - cosines[i] * cosines[i]);
    matrix(D3DTRANSFORMSTATE_WORLD, moved);
    for (power = 1; power <= 3; power += 2)
        for (two = 0; two < 2; two++)
            for (type = 1; type <= 4; type++) {
                set_material(1, 0, 1, (float)power);
                place_light(light, two, type, 1, 1, 1, at, to, even, 1000);
                fprintf(out, "  facing, power %d, %s type %d:", power, NAMES[two], type);
                show(v, COUNT(cosines));
            }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* One to three lights in the viewport, of both structures, with an ambient
   light and a material that glows. */
static void several(void)
{
    static const float colours[][3] = { { .9f, .3f, .1f }, { .8f, .6f, .2f }, { .3f, .5f, 1 } };
    static const float at[][3] = { { 4, 0, -3 }, { -3, 5, -6 }, { 0, -4, -5 } }, to[3] = { 0, 0, 1 }, even[3] = { 1, 0, 0 };
    static const char *const sets[] = { "1", "2", "11", "22", "12", "21", "111", "222", "121" };
    static const float bright[] = { .4f, 1 };
    IDirect3DLight *all[3];
    D3DMATERIAL m;
    D3DMATERIALHANDLE h;
    VERTEX v[12];
    int n = figure(v), i, k, b, glow;
    all[0] = light;
    for (i = 1; i < 3; i++)
        IDirect3D3_CreateLight(d3d, &all[i], 0);
    for (glow = 0; glow < 2; glow++)
        for (b = 0; b < 2; b++)
            for (k = 0; k < COUNT(sets); k++) {
                int count = strlen(sets[k]);
                memset(&m, 0, sizeof m);
                m.dwSize = sizeof m;
                m.diffuse.r = m.diffuse.g = m.diffuse.b = m.diffuse.a = bright[b];
                m.specular.r = m.specular.g = m.specular.b = bright[b];
                m.ambient.r = .5f, m.ambient.g = 1, m.ambient.b = .25f;
                if (glow)
                    m.emissive.r = .1f, m.emissive.g = .2f, m.emissive.b = .3f;
                m.power = 3;
                m.dwRampSize = 16;
                IDirect3DMaterial3_SetMaterial(material, &m);
                IDirect3DMaterial3_GetHandle(material, dev, &h);
                IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_MATERIAL, h);
                IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, glow ? 0x204060 : 0);
                for (i = 0; i < count; i++) {
                    if (i)
                        IDirect3DViewport3_AddLight(view, all[i]);
                    place_light(all[i], sets[k][i] == '2', D3DLIGHT_POINT, colours[i][0], colours[i][1], colours[i][2],
                                at[i], to, even, 1000);
                }
                fprintf(out, "  lights %s, material %g, glow %d:", sets[k], bright[b], glow);
                show(v, n);
                for (i = 1; i < count; i++)
                    IDirect3DViewport3_DeleteLight(view, all[i]);
            }
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, 0);
    for (i = 1; i < 3; i++)
        IDirect3DLight_Release(all[i]);
}

/* Narrow cones, which tell a spot from a point light: which way they point
   on an object that the world matrix leaves, turns, scales or stretches,
   and what falls off between the two angles. */
static void cones(void)
{
    static const float worlds[][16] = {
        { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 },
        { .8f, 0, .6f, 0, 0, 1, 0, 0, -.6f, 0, .8f, 0, 0, 0, 4, 1 },
        { 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 4, 1 },
        { 1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 },
    };
    static const struct { int two, type; } kinds[] = { { 0, 2 }, { 0, 0 }, { 0, 5 }, { 0, 6 }, { 1, 2 } };
    static const float falloffs[] = { 0, 1, 3 };
    VERTEX v[12];
    int i, k, f, w;
    memset(v, 0, sizeof v);
    for (i = 0; i < 12; i++)
        v[i].x = (float)(i % 4 * 2 - 3), v[i].y = (float)(i / 4 * 2 - 2), v[i].nz = -1;
    set_material(1, 0, 1, 3);
    for (w = 0; w < COUNT(worlds); w++)
        for (k = 0; k < COUNT(kinds); k++)
            for (f = 0; f < COUNT(falloffs); f++) {
                D3DLIGHT2 l;
                HRESULT hr;
                matrix(D3DTRANSFORMSTATE_WORLD, worlds[w]);
                memset(&l, 0, sizeof l);
                l.dwSize = kinds[k].two ? sizeof l : sizeof(D3DLIGHT);
                l.dltType = kinds[k].type;
                l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
                l.dvPosition.x = .5f, l.dvPosition.y = -1, l.dvPosition.z = -5;
                l.dvDirection.x = .1f, l.dvDirection.y = .3f, l.dvDirection.z = 1;
                l.dvRange = 1000, l.dvAttenuation0 = 1, l.dvFalloff = falloffs[f];
                l.dvTheta = .5f, l.dvPhi = 1, l.dwFlags = D3DLIGHT_ACTIVE;
                hr = IDirect3DLight_SetLight(light, (D3DLIGHT *)&l);
                fprintf(out, "  cone, world %d, %s type %d, falloff %g: %08lX", w, NAMES[kinds[k].two], kinds[k].type,
                        falloffs[f], (long)hr);
                show(v, 12);
            }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* Attenuations that give less than 0, with an ambient light that a light
   below 0 would take from. */
static void under(void)
{
    static const float at[] = { 4, 0, -3 }, to[] = { 0, 0, 1 };
    static const float atts[][3] = { { -1, 0, 0 }, { -.25f, 0, 0 }, { 1, -.25f, 0 }, { 0, -1, 0 }, { 1, -3, 0 } };
    VERTEX v[12];
    int n = figure(v), two, type, a;
    set_material(1, 1, 1, 3);
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, 0x808080);
    for (two = 0; two < 2; two++)
        for (type = 1; type < 3; type++)
            for (a = 0; a < COUNT(atts); a++) {
                HRESULT hr = place_light(light, two, type, 1, 1, 1, at, to, atts[a], 20);
                fprintf(out, "  under, %s type %d, attenuation %g %g %g: %08lX", NAMES[two], type, atts[a][0], atts[a][1],
                        atts[a][2], (long)hr);
                show(v, n);
            }
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, 0);
}

/* What SetLight takes, and what GetLight gives back in each size. */
static void set_and_get(void)
{
    static const struct { DWORD size; int type; float range; DWORD flags; } sets[] = {
        { 80, 1, 50, 1 }, { 80, 1, 50, 0 }, { 80, 1, 50, 2 }, { 80, 1, 50, 3 }, { 76, 2, 60, 0 }, { 80, 5, 70, 1 },
        { 76, 5, 70, 0 }, { 80, 0, 80, 1 }, { 76, 0, 80, 0 }, { 80, 6, 80, 1 }, { 76, 6, 80, 0 }, { 0, 1, 90, 1 },
        { 100, 1, 90, 1 }, { 80, 1, -1, 1 }, { 76, 1, -1, 0 }, { 80, 1, 1e30f, 1 }, { 80, 1, 50, 0 }, { 76, 1, 60, 0 },
        { 80, 1, 1.8e19f, 1 }, { 80, 1, 1.9e19f, 1 }, { 80, 3, -1, 1 }, { 80, 3, 1e30f, 1 }, { 80, 4, 1e30f, 1 },
        { 76, 1, 1e30f, 0 }, { 80, 2, 1.8e19f, 1 }, { 80, 2, -1, 1 }, { 80, 2, 1.9e19f, 1 }, { 80, 2, 1e30f, 1 },
        { 80, 3, 1.8e19f, 1 }, { 80, 3, 1.9e19f, 1 }, { 80, 4, 1.8e19f, 1 }, { 80, 4, 1.9e19f, 1 }, { 80, 4, -1, 1 },
    };
    static const DWORD gets[] = { 76, 80 };
    VERTEX v[12];
    int n = figure(v), i, j;
    set_material(1, 0, 1, 3);
    for (i = 0; i < COUNT(sets); i++) {
        D3DLIGHT2 l;
        memset(&l, 0, sizeof l);
        l.dwSize = sets[i].size, l.dltType = sets[i].type, l.dvRange = sets[i].range, l.dwFlags = sets[i].flags;
        l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
        l.dvPosition.x = 4, l.dvPosition.z = -3;
        l.dvDirection.z = 1, l.dvAttenuation0 = 1, l.dvTheta = 3, l.dvPhi = 3.1f;
        fprintf(out, "  set %lu bytes, type %d, range %g, flags %lu: %08lX", sets[i].size, sets[i].type, sets[i].range,
                sets[i].flags, (long)IDirect3DLight_SetLight(light, (D3DLIGHT *)&l));
        for (j = 0; j < 2; j++) {
            HRESULT hr;
            memset(&l, 0xEE, sizeof l);
            l.dwSize = gets[j];
            hr = IDirect3DLight_GetLight(light, (D3DLIGHT *)&l);
            fprintf(out, ", get %lu %08lX size %lu type %d range %g flags %lX", gets[j], (long)hr, l.dwSize, l.dltType,
                    l.dvRange, l.dwFlags);
        }
        fprintf(out, ", lit");
        show(v, n);
    }
}

/* The third round: what the first two left open. */

/* A light nearer than 1 to the vertices, where a D3DLIGHT's highlight is
   divided by a distance below 1: half a unit and a tenth away, on an object
   that is moved (world 0) and on one that is also scaled by 100 (world 1),
   where the same place in the world is a hundredth as far in the object's
   space. The light and the material are dim, so that a multiple shows. */
static void near_lights(void)
{
    static const float worlds[][16] = {
        { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 },
        { 100, 0, 0, 0, 0, 100, 0, 0, 0, 0, 100, 0, 0, 0, 4, 1 },
    };
    static const float scales[] = { 1, 100 }, away[] = { .5f, .1f, 2, 5 }, to[3] = { 0, 0, 1 }, even[3] = { 1, 0, 0 };
    VERTEX v[3];
    int w, two, type, d;
    set_material(1, 0, 1, 3);
    for (w = 0; w < 2; w++)
        for (two = 0; two < 2; two++)
            for (type = 1; type <= 2; type++)
                for (d = 0; d < COUNT(away); d++) {
                    float at[3] = { 0, 0, 0 };
                    at[2] = 4 - away[d];
                    memset(v, 0, sizeof v);
                    v[0].nz = -1;
                    v[1].nx = .5f, v[1].nz = -.866025f;
                    v[2].x = .2f / scales[w], v[2].nz = -1;
                    matrix(D3DTRANSFORMSTATE_WORLD, worlds[w]);
                    place_light(light, two, type, .05f, .05f, .05f, at, to, even, 20);
                    fprintf(out, "  near, world %d, %s type %d, distance %g:", w, NAMES[two], type, away[d]);
                    show(v, 3);
                }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* Objects that the world matrix both turns and stretches: stretched along y
   and then turned about x (world 0), whose rows are at right angles and of
   the lengths 1, 2 and 1, and turned and then stretched (world 1), whose
   rows aren't at right angles. */
static void turned(void)
{
    static const float worlds[][16] = {
        { 1, 0, 0, 0, 0, 1.6f, 1.2f, 0, 0, -.6f, .8f, 0, 0, 0, 4, 1 },
        { 1, 0, 0, 0, 0, 1.6f, .6f, 0, 0, -1.2f, .8f, 0, 0, 0, 4, 1 },
    };
    static const float at[3] = { 4, 0, -3 }, to[3] = { -.48f, .6f, .64f }, even[3] = { 1, 0, 0 };
    VERTEX v[12];
    int n = figure(v), w, two, type;
    set_material(1, 0, 1, 3);
    for (w = 0; w < 2; w++)
        for (two = 0; two < 2; two++)
            for (type = 1; type <= 4; type++) {
                matrix(D3DTRANSFORMSTATE_WORLD, worlds[w]);
                place_light(light, two, type, 1, 1, 1, at, to, even, 20);
                fprintf(out, "  turned, world %d, %s type %d:", w, NAMES[two], type);
                show(v, n);
            }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* Lights with D3DRENDERSTATE_SPECULARENABLE off, and then with a material
   whose specular colour is black while the state is on. */
static void dull(void)
{
    static const float moved[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 };
    static const float at[3] = { 4, 0, -3 }, to[3] = { -.6f, 0, .8f }, even[3] = { 1, 0, 0 };
    VERTEX v[12];
    int n = figure(v), two, type, black;
    matrix(D3DTRANSFORMSTATE_WORLD, moved);
    for (black = 0; black < 2; black++)
        for (two = 0; two < 2; two++)
            for (type = 1; type <= 3; type += 2) {
                set_material(1, 0, black ? 0 : 1, 3);
                IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_SPECULARENABLE, black);
                place_light(light, two, type, 1, 1, 1, at, to, even, 20);
                fprintf(out, "  dull, %s, %s type %d:", black ? "black" : "off", NAMES[two], type);
                show(v, n);
            }
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_SPECULARENABLE, 1);
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* A light whose colour is below 0, over an ambient light. */
static void dark(void)
{
    static const float moved[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 };
    static const float at[3] = { 4, 0, -3 }, to[3] = { -.6f, 0, .8f }, even[3] = { 1, 0, 0 };
    VERTEX v[12];
    int n = figure(v), two, type;
    matrix(D3DTRANSFORMSTATE_WORLD, moved);
    set_material(1, 1, 1, 3);
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, 0x808080);
    for (two = 0; two < 2; two++)
        for (type = 1; type <= 3; type += 2) {
            HRESULT hr = place_light(light, two, type, -.5f, -.25f, -1, at, to, even, 20);
            fprintf(out, "  dark, %s type %d: %08lX", NAMES[two], type, (long)hr);
            show(v, n);
        }
    IDirect3DDevice3_SetLightState(dev, D3DLIGHTSTATE_AMBIENT, 0);
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* A bright light and a D3DLIGHT2 whose fade is below 0, in both orders in
   the viewport: whether the sum is cut at 0 after each light or at the end.
   Then the second one alone. */
static void minus(void)
{
    static const float moved[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 };
    static const float at[3] = { 4, 0, -3 }, to[3] = { 0, 0, 1 }, even[3] = { 1, 0, 0 }, below[3] = { -2, 0, 0 };
    IDirect3DLight *other;
    VERTEX v[12];
    int n = figure(v), order;
    matrix(D3DTRANSFORMSTATE_WORLD, moved);
    set_material(1, 0, 1, 3);
    IDirect3D3_CreateLight(d3d, &other, 0);
    IDirect3DViewport3_AddLight(view, other);
    for (order = 0; order < 3; order++) {
        /* `light` is the first in the viewport. */
        if (order == 2)
            place_light(light, 1, D3DLIGHT_POINT, 0, 0, 0, at, to, even, 1000);
        else
            place_light(order ? other : light, 1, D3DLIGHT_POINT, .9f, .9f, .9f, at, to, even, 1000);
        place_light(order == 1 ? light : other, 1, D3DLIGHT_POINT, .9f, .9f, .9f, at, to, below, 1000);
        fprintf(out, "  minus, %s:", order == 0 ? "bright first" : order == 1 ? "bright second" : "alone");
        show(v, n);
    }
    IDirect3DViewport3_DeleteLight(view, other);
    IDirect3DLight_Release(other);
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* What SetLight makes of the other numbers of a light: a direction of no
   length, angles out of order or out of range, a falloff below 0, and a
   range that is no number. Before each, a light that is taken, so that a
   refused one shows by the colours staying. */
static void bad(void)
{
    static const float moved[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 };
    static const char *const what[] = {
        "direction 0 0 0", "theta 2 phi 1", "theta -1", "phi 3.5", "falloff -1", "range not a number", "phi 7",
    };
    VERTEX v[12];
    int n = figure(v), two, type, k;
    DWORD quiet = 0x7FC00000;
    matrix(D3DTRANSFORMSTATE_WORLD, moved);
    set_material(1, 0, 1, 3);
    for (two = 0; two < 2; two++)
        for (type = 2; type <= 3; type++)
            for (k = 0; k < COUNT(what); k++) {
                static const float at[3] = { 4, 0, -3 }, to[3] = { 0, 0, 1 }, even[3] = { 1, 0, 0 };
                D3DLIGHT2 l;
                /* A dim point light first. */
                place_light(light, two, D3DLIGHT_POINT, .25f, .25f, .25f, at, to, even, 20);
                memset(&l, 0, sizeof l);
                l.dwSize = two ? sizeof l : sizeof(D3DLIGHT);
                l.dltType = type;
                l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
                l.dvPosition.x = 0, l.dvPosition.y = 0, l.dvPosition.z = -3;
                l.dvDirection.z = 1;
                l.dvRange = 20, l.dvAttenuation0 = 1, l.dvFalloff = 1;
                l.dvTheta = .5f, l.dvPhi = 1, l.dwFlags = D3DLIGHT_ACTIVE;
                switch (k) {
                case 0: l.dvDirection.z = 0; break;
                case 1: l.dvTheta = 2; break;
                case 2: l.dvTheta = -1; break;
                case 3: l.dvPhi = 3.5f; break;
                case 4: l.dvFalloff = -1; break;
                case 5: memcpy(&l.dvRange, &quiet, 4); break;
                case 6: l.dvPhi = 7; break;
                }
                fprintf(out, "  bad, %s type %d, %s: %08lX, lit", NAMES[two], type, what[k],
                        (long)IDirect3DLight_SetLight(light, (D3DLIGHT *)&l));
                show(v, n);
            }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* The fourth round: what the third left open. */

/* An object whose world matrix has no inverse though no row of it is
   without length: its second row lies in the plane of the other two. */
static void squashed(void)
{
    static const float world[16] = { 1, 0, 0, 0, .5f, 0, .5f, 0, 0, 0, 1, 0, 0, 0, 4, 1 };
    static const float at[3] = { 4, 0, -3 }, dir[3] = { -.48f, .6f, .64f }, even[3] = { 1, 0, 0 };
    VERTEX v[12];
    int n = figure(v), two, type;
    set_material(1, 0, 1, 3);
    matrix(D3DTRANSFORMSTATE_WORLD, world);
    for (two = 0; two < 2; two++)
        for (type = 1; type <= 4; type++) {
            place_light(light, two, type, 1, 1, 1, at, dir, even, 20);
            fprintf(out, "  squashed, %s type %d:", NAMES[two], type);
            show(v, n);
        }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* What distance a D3DLIGHT2 fades by on the object whose rows aren't at
   right angles ("turned", world 1): an attenuation that goes with the share
   of the range, and a range of 7, which is between the distance in the
   world and the distance after the turn back for the first vertices. */
static void fading(void)
{
    static const float world[16] = { 1, 0, 0, 0, 0, 1.6f, .6f, 0, 0, -1.2f, .8f, 0, 0, 0, 4, 1 };
    static const float at[3] = { 4, 0, -3 }, dir[3] = { -.48f, .6f, .64f };
    static const float atts[][3] = { { 0, 1, 0 }, { 1, 0, 0 }, { 0, 0, 1 } }, ranges[] = { 20, 7, 12 };
    VERTEX v[12];
    int n = figure(v), type, k;
    set_material(1, 0, 1, 3);
    matrix(D3DTRANSFORMSTATE_WORLD, world);
    for (type = 1; type <= 2; type++)
        for (k = 0; k < 3; k++) {
            place_light(light, 1, type, 1, 1, 1, at, dir, atts[k], ranges[k]);
            fprintf(out, "  fading, D3DLIGHT2 type %d, attenuation %g %g %g, range %g:", type, atts[k][0], atts[k][1],
                    atts[k][2], ranges[k]);
            show(v, n);
        }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* Two bright lights that pass 1 together and a D3DLIGHT2 whose fade is
   -.5, which comes first, second or last in the viewport: whether the sum
   is cut at 1 before the last one takes from it. */
static void over(void)
{
    static const float moved[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 };
    static const float at[3] = { 4, 0, -3 }, dir[3] = { 0, 0, 1 }, even[3] = { 1, 0, 0 }, below[3] = { -.5f, 0, 0 };
    IDirect3DLight *all[3];
    VERTEX v[12];
    int n = figure(v), place, i;
    matrix(D3DTRANSFORMSTATE_WORLD, moved);
    set_material(1, 0, 1, 3);
    all[0] = light;
    for (i = 1; i < 3; i++) {
        IDirect3D3_CreateLight(d3d, &all[i], 0);
        IDirect3DViewport3_AddLight(view, all[i]);
    }
    for (place = 0; place < 3; place++) {
        for (i = 0; i < 3; i++)
            place_light(all[i], 1, D3DLIGHT_POINT, .9f, .9f, .9f, at, dir, i == place ? below : even, 1000);
        fprintf(out, "  over, the one below 0 at %d:", place);
        show(v, n);
    }
    for (i = 1; i < 3; i++) {
        IDirect3DViewport3_DeleteLight(view, all[i]);
        IDirect3DLight_Release(all[i]);
    }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* More of what SetLight makes of a light's numbers: the ends of a cone's
   angles, angles that are no numbers, a direction too short for a float's
   square, and the angles and the direction of the types that have no
   cone. */
static void edges(void)
{
    static const float moved[16] = { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 4, 1 };
    static const char *const what[] = {
        "theta 0", "theta 0 phi 0", "theta 1 phi 1", "phi pi", "theta not a number", "phi not a number",
        "direction 0 0 1e-25", "theta 2 phi 1", "direction 0 0 0",
    };
    VERTEX v[12];
    int n = figure(v), two, type, k;
    DWORD quiet = 0x7FC00000;
    matrix(D3DTRANSFORMSTATE_WORLD, moved);
    set_material(1, 0, 1, 3);
    for (two = 0; two < 2; two++)
        for (type = 1; type <= 4; type++)
            for (k = 0; k < COUNT(what); k++) {
                static const float at[3] = { 4, 0, -3 }, dir[3] = { 0, 0, 1 }, even[3] = { 1, 0, 0 };
                D3DLIGHT2 l;
                /* The last two are the third round's for types 2 and 3. */
                if (k >= 7 && (type == 2 || type == 3))
                    continue;
                place_light(light, two, D3DLIGHT_POINT, .25f, .25f, .25f, at, dir, even, 20);
                memset(&l, 0, sizeof l);
                l.dwSize = two ? sizeof l : sizeof(D3DLIGHT);
                l.dltType = type;
                l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
                l.dvPosition.z = -3;
                l.dvDirection.z = 1;
                l.dvRange = 20, l.dvAttenuation0 = 1, l.dvFalloff = 1;
                l.dvTheta = .5f, l.dvPhi = 1, l.dwFlags = D3DLIGHT_ACTIVE;
                switch (k) {
                case 0: l.dvTheta = 0; break;
                case 1: l.dvTheta = 0, l.dvPhi = 0; break;
                case 2: l.dvTheta = 1; break;
                case 3: l.dvPhi = 3.14159265f; break;
                case 4: memcpy(&l.dvTheta, &quiet, 4); break;
                case 5: memcpy(&l.dvPhi, &quiet, 4); break;
                case 6: l.dvDirection.z = 1e-25f; break;
                case 7: l.dvTheta = 2; break;
                case 8: l.dvDirection.z = 0; break;
                }
                fprintf(out, "  edge, %s type %d, %s: %08lX, lit", NAMES[two], type, what[k],
                        (long)IDirect3DLight_SetLight(light, (D3DLIGHT *)&l));
                show(v, n);
            }
    matrix(D3DTRANSFORMSTATE_WORLD, 0);
}

/* The same quad drawn by a device of each version, made through its own
   interface, and the pixel in its middle. A card draws after the call that
   asked for it has come back, so the read waits for it. */
static WORD middle(IDirectDrawSurface *s, int clear)
{
    DDSURFACEDESC sd;
    WORD p;
    if (clear) {
        DDBLTFX fx;
        memset(&fx, 0, sizeof fx);
        fx.dwSize = sizeof fx, fx.dwFillColor = 0x001F;
        IDirectDrawSurface_Blt(s, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
        return 0;
    }
    Sleep(20);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    if (IDirectDrawSurface_Lock(s, 0, &sd, DDLOCK_WAIT, 0))
        return 0xDEAD;
    p = ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[32];
    IDirectDrawSurface_Unlock(s, 0);
    return p;
}

/* `hal`: on the card's HAL device and a surface in video memory, where the
   others are the RGB device's (and version 3 the Ramp device's) on one in
   system memory. */
static void older(IDirectDraw4 *dd4, int version, int hal)
{
    const char *const card = hal ? " hal" : "";
    const GUID *const id = hal ? &IID_IDirect3DHALDevice : &IID_IDirect3DRGBDevice;
    static const float at[3] = { 0, 0, -9.5f }, to[3] = { 0, 0, 1 }, atts[][3] = { { 1, 0, 0 }, { 0, 1, 0 }, { 0, 0, 0 } };
    static const float ranges[] = { 0, 8, 100 };
    static const float corner[4][2] = { { -1, 1 }, { 1, 1 }, { -1, -1 }, { 1, -1 } };
    static const float worlds[][16] = {
        { 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1 }, { 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1 },
    };
    IDirectDraw *dd;
    IDirectDrawSurface *s;
    IDirect3D *d1 = 0;
    IDirect3D2 *d2 = 0;
    IDirect3DDevice *v1 = 0;
    IDirect3DDevice2 *v2 = 0;
    IDirect3DExecuteBuffer *eb = 0;
    IUnknown *vp = 0, *mat = 0;
    IDirect3DLight *l = 0;
    D3DMATRIXHANDLE mh[2] = { 0, 0 };
    DDSURFACEDESC sd;
    HRESULT hr;
    int shiny, two, a, r, w, i;
    IDirectDraw4_QueryInterface(dd4, &IID_IDirectDraw, (void **)&dd);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 64, sd.dwHeight = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | (hal ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0xF800, sd.ddpfPixelFormat.dwGBitMask = 0x07E0, sd.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = IDirectDraw_CreateSurface(dd, &sd, &s, 0);
    IDirectDraw_QueryInterface(dd, &IID_IDirect3D, (void **)&d1);
    IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d2);
    if (!hr && version == 1)
        hr = IDirectDrawSurface_QueryInterface(s, id, (void **)&v1);
    else if (!hr)
        hr = IDirect3D2_CreateDevice(d2, version == 3 ? &IID_IDirect3DRampDevice : id, s, &v2);
    fprintf(out, "version %d%s device: %08lX\n", version, card, (long)hr);
    if (hr)
        return;
    IDirect3D_CreateLight(d1, &l, 0);
    if (version == 1) {
        D3DVIEWPORT p;
        D3DEXECUTEBUFFERDESC ed;
        memset(&p, 0, sizeof p);
        p.dwSize = sizeof p, p.dwWidth = 64, p.dwHeight = 16;
        p.dvScaleX = 32, p.dvScaleY = 8, p.dvMaxX = 1, p.dvMaxY = 1, p.dvMaxZ = 1;
        IDirect3D_CreateViewport(d1, (IDirect3DViewport **)&vp, 0);
        IDirect3DDevice_AddViewport(v1, (IDirect3DViewport *)vp);
        IDirect3DViewport_SetViewport((IDirect3DViewport *)vp, &p);
        IDirect3DViewport_AddLight((IDirect3DViewport *)vp, l);
        IDirect3D_CreateMaterial(d1, (IDirect3DMaterial **)&mat, 0);
        for (i = 0; i < 2; i++)
            IDirect3DDevice_CreateMatrix(v1, &mh[i]);
        memset(&ed, 0, sizeof ed);
        ed.dwSize = sizeof ed, ed.dwFlags = D3DDEB_BUFSIZE, ed.dwBufferSize = 1024;
        fprintf(out, "version 1%s buffer: %08lX\n", card, (long)IDirect3DDevice_CreateExecuteBuffer(v1, &ed, &eb, 0));
    } else {
        D3DVIEWPORT2 p;
        memset(&p, 0, sizeof p);
        p.dwSize = sizeof p, p.dwWidth = 64, p.dwHeight = 16;
        p.dvClipX = -1, p.dvClipY = 1, p.dvClipWidth = 2, p.dvClipHeight = 2, p.dvMaxZ = 1;
        IDirect3D2_CreateViewport(d2, (IDirect3DViewport2 **)&vp, 0);
        IDirect3DDevice2_AddViewport(v2, (IDirect3DViewport2 *)vp);
        IDirect3DViewport2_SetViewport2((IDirect3DViewport2 *)vp, &p);
        IDirect3DViewport2_AddLight((IDirect3DViewport2 *)vp, l);
        IDirect3DDevice2_SetCurrentViewport(v2, (IDirect3DViewport2 *)vp);
        IDirect3D2_CreateMaterial(d2, (IDirect3DMaterial2 **)&mat, 0);
    }
    for (w = 0; w < 2; w++)
        for (shiny = 0; shiny < 2; shiny++)
            for (two = 0; two < 2; two++)
                for (a = 0; a < COUNT(atts); a++) {
                    fprintf(out, "  version %d%s, world %d, %s, %s, attenuation %g %g %g, range 0 8 100:", version, card,
                            w, shiny ? "specular" : "diffuse", NAMES[two], atts[a][0], atts[a][1], atts[a][2]);
                    /* After the three ranges of a point light, for the first
                       attenuation: a spot and a directional light. */
                    for (r = 0; r < (a ? COUNT(ranges) : COUNT(ranges) + 2); r++) {
                        const int type = r < 3 ? D3DLIGHT_POINT : r == 3 ? D3DLIGHT_SPOT : D3DLIGHT_DIRECTIONAL;
                        D3DVERTEX v[4];
                        D3DMATERIAL m;
                        D3DMATERIALHANDLE h = 0;
                        HRESULT set, drew;
                        memset(v, 0, sizeof v);
                        for (i = 0; i < 4; i++) {
                            v[i].x = corner[i][0] / worlds[w][0], v[i].y = corner[i][1] / worlds[w][0];
                            v[i].z = .5f / worlds[w][0], v[i].nz = -1;
                        }
                        memset(&m, 0, sizeof m);
                        m.dwSize = sizeof m, m.dwRampSize = 16, m.power = 5;
                        if (shiny)
                            m.specular.r = m.specular.g = m.specular.b = 1;
                        else
                            m.diffuse.r = m.diffuse.g = m.diffuse.b = 1;
                        m.diffuse.a = 1;
                        if (r == 3)
                            fprintf(out, "\n  version %d%s, world %d, %s, %s, a spot and a directional light:", version,
                                    card, w, shiny ? "specular" : "diffuse", NAMES[two]);
                        set = place_light(l, two, type, 1, 1, 1, at, to, atts[a], r < 3 ? ranges[r] : 100);
                        middle(s, 1);
                        if (version == 1) {
                            D3DEXECUTEBUFFERDESC ed;
                            D3DEXECUTEDATA data;
                            BYTE *p;
                            IDirect3DMaterial_SetMaterial((IDirect3DMaterial *)mat, &m);
                            IDirect3DMaterial_GetHandle((IDirect3DMaterial *)mat, v1, &h);
                            for (i = 0; i < 2; i++)
                                IDirect3DDevice_SetMatrix(v1, mh[i], (D3DMATRIX *)worlds[i ? 0 : w]);
                            memset(&ed, 0, sizeof ed);
                            ed.dwSize = sizeof ed;
                            IDirect3DExecuteBuffer_Lock(eb, &ed);
                            memcpy(ed.lpData, v, sizeof v);
                            p = (BYTE *)ed.lpData + sizeof v;
#define OP(o, size, n) (((D3DINSTRUCTION *)p)->bOpcode = (o), ((D3DINSTRUCTION *)p)->bSize = (size), ((D3DINSTRUCTION *)p)->wCount = (n), p += sizeof(D3DINSTRUCTION))
#define STATE(k, value) (((DWORD *)p)[0] = (k), ((DWORD *)p)[1] = (value), p += 8)
                            OP(D3DOP_STATETRANSFORM, 8, 3);
                            STATE(D3DTRANSFORMSTATE_WORLD, mh[0]);
                            STATE(D3DTRANSFORMSTATE_VIEW, mh[1]);
                            STATE(D3DTRANSFORMSTATE_PROJECTION, mh[1]);
                            OP(D3DOP_STATELIGHT, 8, 2);
                            STATE(D3DLIGHTSTATE_MATERIAL, h);
                            STATE(D3DLIGHTSTATE_AMBIENT, 0);
                            OP(D3DOP_STATERENDER, 8, 4);
                            STATE(D3DRENDERSTATE_ZENABLE, 0);
                            STATE(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
                            STATE(D3DRENDERSTATE_SPECULARENABLE, 1);
                            STATE(D3DRENDERSTATE_DITHERENABLE, 0);
                            OP(D3DOP_PROCESSVERTICES, sizeof(D3DPROCESSVERTICES), 1);
                            memset(p, 0, sizeof(D3DPROCESSVERTICES));
                            ((D3DPROCESSVERTICES *)p)->dwFlags = D3DPROCESSVERTICES_TRANSFORMLIGHT;
                            ((D3DPROCESSVERTICES *)p)->dwCount = 4;
                            p += sizeof(D3DPROCESSVERTICES);
                            OP(D3DOP_TRIANGLE, sizeof(D3DTRIANGLE), 2);
                            memset(p, 0, 2 * sizeof(D3DTRIANGLE));
                            ((D3DTRIANGLE *)p)[0].v2 = 1, ((D3DTRIANGLE *)p)[0].v3 = 2;
                            ((D3DTRIANGLE *)p)[1].v1 = 2, ((D3DTRIANGLE *)p)[1].v2 = 1, ((D3DTRIANGLE *)p)[1].v3 = 3;
                            p += 2 * sizeof(D3DTRIANGLE);
                            OP(D3DOP_EXIT, 0, 0);
                            memset(&data, 0, sizeof data);
                            data.dwSize = sizeof data, data.dwVertexCount = 4;
                            data.dwInstructionOffset = sizeof v;
                            data.dwInstructionLength = p - (BYTE *)ed.lpData - sizeof v;
                            IDirect3DExecuteBuffer_Unlock(eb);
                            IDirect3DExecuteBuffer_SetExecuteData(eb, &data);
                            IDirect3DDevice_BeginScene(v1);
                            drew = IDirect3DDevice_Execute(v1, eb, (IDirect3DViewport *)vp, D3DEXECUTE_CLIPPED);
                            IDirect3DDevice_EndScene(v1);
                        } else {
                            static WORD index[6] = { 0, 1, 2, 2, 1, 3 };
                            IDirect3DMaterial2_SetMaterial((IDirect3DMaterial2 *)mat, &m);
                            IDirect3DMaterial2_GetHandle((IDirect3DMaterial2 *)mat, v2, &h);
                            IDirect3DDevice2_BeginScene(v2);
                            IDirect3DDevice2_SetTransform(v2, D3DTRANSFORMSTATE_WORLD, (D3DMATRIX *)worlds[w]);
                            IDirect3DDevice2_SetTransform(v2, D3DTRANSFORMSTATE_VIEW, (D3DMATRIX *)worlds[0]);
                            IDirect3DDevice2_SetTransform(v2, D3DTRANSFORMSTATE_PROJECTION, (D3DMATRIX *)worlds[0]);
                            IDirect3DDevice2_SetLightState(v2, D3DLIGHTSTATE_MATERIAL, h);
                            IDirect3DDevice2_SetRenderState(v2, D3DRENDERSTATE_ZENABLE, 0);
                            IDirect3DDevice2_SetRenderState(v2, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
                            IDirect3DDevice2_SetRenderState(v2, D3DRENDERSTATE_SPECULARENABLE, 1);
                            IDirect3DDevice2_SetRenderState(v2, D3DRENDERSTATE_DITHERENABLE, 0);
                            drew = IDirect3DDevice2_DrawIndexedPrimitive(v2, D3DPT_TRIANGLELIST, D3DVT_VERTEX, v, 4, index, 6, 0);
                            IDirect3DDevice2_EndScene(v2);
                        }
                        if (set || drew)
                            fprintf(out, " set %08lX drew %08lX", (long)set, (long)drew);
                        fprintf(out, " %04X", middle(s, 0));
                    }
                    fprintf(out, "\n");
                    fflush(out);
                }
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
    if (!hal) {
        views();
        facing();
        several();
        cones();
        under();
        set_and_get();
        near_lights();
        turned();
        dull();
        dark();
        minus();
        bad();
        squashed();
        fading();
        over();
        edges();
    }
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
        older(dd, 2, 0);
        older(dd, 1, 0);
        older(dd, 3, 0); /* IDirect3D2's Ramp device */
        one(dd, &IID_IDirect3DHALDevice, "HAL", 1);
        older(dd, 2, 1);
        older(dd, 1, 1);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

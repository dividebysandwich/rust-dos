/* PV7MORE.EXE, and with -DD3D6 PV6MORE.EXE: what ProcessVertices writes
   for vertices off the view's axis, behind the eye and outside the view,
   with each fog mode, light, operation and texture transform. Logs all
   eight words of each vertex in C:\PV7MORE.LOG or C:\PV6MORE.LOG. */

#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <ddraw.h>
#include <d3d.h>

#ifdef D3D6
#define LOG "C:\\PV6MORE.LOG"
#define BUFFER IDirect3DVertexBuffer
#define SURFACE IDirectDrawSurface4
#define D3D(f) IDirect3D3_##f
#define DEV(f) IDirect3DDevice3_##f
#define VB(f) IDirect3DVertexBuffer_##f
#define DD(f) IDirectDraw4_##f
static const GUID dd4 = {0x9c59509a, 0x39bd, 0x11d1, {0x8c, 0x4a, 0, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static IDirect3DDevice3 *dev;
static IDirect3D3 *d3d;
static IDirectDraw4 *dd;
static IDirect3DViewport3 *vp;
static IDirect3DMaterial3 *material;
static IDirect3DLight *lamp;
static D3DMATERIALHANDLE handle;
#else
#define LOG "C:\\PV7MORE.LOG"
#define BUFFER IDirect3DVertexBuffer7
#define SURFACE IDirectDrawSurface7
#define D3D(f) IDirect3D7_##f
#define DEV(f) IDirect3DDevice7_##f
#define VB(f) IDirect3DVertexBuffer7_##f
#define DD(f) IDirectDraw7_##f
static const GUID dd7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static IDirect3DDevice7 *dev;
static IDirect3D7 *d3d;
static IDirectDraw7 *dd;
#endif

#define COUNT 5
static const float place[COUNT][3] = {{1, 2, 5}, {-3, 1, 15}, {0.5f, -2, 25}, {1, 1, -8}, {40, 0, 12}};
static FILE *out;
static float away = -1; /* the normals' z */
static DWORD gloss = 0x40102030; /* the sources' specular color */

static DWORD bits(float f)
{
    return *(DWORD *)&f;
}

static void rs(D3DRENDERSTATETYPE state, DWORD value)
{
    DEV(SetRenderState)(dev, state, value);
}

static BUFFER *buffer(DWORD fvf)
{
    D3DVERTEXBUFFERDESC d;
    BUFFER *b = 0;
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    d.dwFVF = fvf;
    d.dwNumVertices = COUNT;
#ifdef D3D6
    hr = D3D(CreateVertexBuffer)(d3d, &d, &b, 0, 0);
#else
    hr = D3D(CreateVertexBuffer)(d3d, &d, &b, 0);
#endif
    if (hr)
        fprintf(out, "buffer %lX: %08lX\n", fvf, hr);
    return b;
}

/* The vertices in the format `fvf`. An rhw is 0.5 whatever the depth. */
static void fill(float *p, DWORD fvf)
{
    int i;
    for (i = 0; i < COUNT; ++i) {
        *p++ = place[i][0];
        *p++ = place[i][1];
        *p++ = place[i][2];
        if ((fvf & D3DFVF_POSITION_MASK) == D3DFVF_XYZRHW)
            *p++ = 0.5f;
        if (fvf & D3DFVF_NORMAL) {
            *p++ = 0;
            *p++ = 0;
            *p++ = away;
        }
        if (fvf & D3DFVF_DIFFUSE)
            *(DWORD *)p++ = 0x80406020;
        if (fvf & D3DFVF_SPECULAR)
            *(DWORD *)p++ = gloss;
        if (fvf & D3DFVF_TEXCOUNT_MASK) {
            *p++ = 0.25f;
            *p++ = 0.75f;
        }
    }
}

static void clear_status(void)
{
    D3DCLIPSTATUS c;
    memset(&c, 0, sizeof c);
    c.dwFlags = D3DCLIPSTATUS_STATUS;
    c.dwStatus = 0;
    DEV(SetClipStatus)(dev, &c);
}

static void show(BUFFER *b, HRESULT hr, const char *what)
{
    D3DCLIPSTATUS c;
    BYTE *p;
    DWORD size;
    int i;
    memset(&c, 0, sizeof c);
    DEV(GetClipStatus)(dev, &c);
    fprintf(out, "%s: %08lX, clip status %lX\n", what, hr, c.dwStatus);
    VB(Lock)(b, DDLOCK_WAIT, (void **)&p, &size);
    for (i = 0; i < COUNT; ++i) {
        float *w = (float *)(p + i * 32);
        fprintf(out, "  %.3f %.3f %.4f %.4f  %08lX %08lX  %.3f %.3f\n", w[0], w[1], w[2], w[3],
                ((DWORD *)w)[4], ((DWORD *)w)[5], w[6], w[7]);
    }
    VB(Unlock)(b);
    VB(Release)(b);
    fflush(out);
}

static BUFFER *target(void)
{
    BUFFER *b = buffer(0x1C4);
    DWORD *w, size;
    int i;
    VB(Lock)(b, DDLOCK_WAIT, (void **)&w, &size);
    for (i = 0; i < COUNT * 8; ++i)
        w[i] = i % 8 == 4 ? 0x11223344 : i % 8 == 5 ? 0x55667788 : bits(9);
    VB(Unlock)(b);
    return b;
}

static void run(DWORD fvf, DWORD op, DWORD flags, const char *what)
{
    BUFFER *src = buffer(fvf), *b = target();
    char name[160];
    float *p;
    DWORD size;
    HRESULT hr;
    VB(Lock)(src, DDLOCK_WAIT, (void **)&p, &size);
    fill(p, fvf);
    VB(Unlock)(src);
    clear_status();
    hr = VB(ProcessVertices)(b, op, 0, COUNT, src, 0, dev, flags);
    sprintf(name, "%s, from %lX, op %lX, flags %lX", what, fvf, op, flags);
    show(b, hr, name);
    VB(Release)(src);
}

#ifndef D3D6
static void strided(DWORD fvf, DWORD op)
{
    static float data[COUNT * 12];
    D3DDRAWPRIMITIVESTRIDEDDATA s;
    BUFFER *b = target();
    char name[80];
    HRESULT hr;
    int at = 12, step = 20;
    if ((fvf & D3DFVF_POSITION_MASK) == D3DFVF_XYZRHW)
        at += 4;
    if (fvf & D3DFVF_NORMAL)
        at += 12;
    step = at + (fvf & D3DFVF_DIFFUSE ? 4 : 0) + (fvf & D3DFVF_SPECULAR ? 4 : 0) + 8;
    fill(data, fvf);
    memset(&s, 0, sizeof s);
    s.position.lpvData = data;
    s.normal.lpvData = (BYTE *)data + 12;
    s.diffuse.lpvData = (BYTE *)data + at;
    s.specular.lpvData = (BYTE *)data + at + 4;
    s.textureCoords[0].lpvData = (BYTE *)data + step - 8;
    s.position.dwStride = s.normal.dwStride = s.diffuse.dwStride = s.specular.dwStride = step;
    s.textureCoords[0].dwStride = step;
    clear_status();
    hr = VB(ProcessVerticesStrided)(b, op, 0, COUNT, &s, fvf, dev, 0);
    sprintf(name, "strided, from %lX, op %lX", fvf, op);
    show(b, hr, name);
}
#endif

/* The material: its power, emissive and ambient light, and whether it has
   a specular color. */
static void surface(float power, float glow, float ambient, float shine)
{
#ifdef D3D6
    D3DMATERIAL m;
    memset(&m, 0, sizeof m);
    m.dwSize = sizeof m;
    m.dwRampSize = 1;
#else
    D3DMATERIAL7 m;
    memset(&m, 0, sizeof m);
#endif
    m.diffuse.r = m.diffuse.g = 0.5f;
    m.diffuse.a = 0.25f;
    m.specular.b = shine;
    m.specular.a = 0.75f;
    m.emissive.r = glow;
    m.ambient.b = ambient;
    m.power = power;
#ifdef D3D6
    IDirect3DMaterial3_SetMaterial(material, &m);
    DEV(SetLightState)(dev, D3DLIGHTSTATE_MATERIAL, handle);
#else
    DEV(SetMaterial)(dev, &m);
#endif
}

/* A directional light `side` to the side for 1 forward, or none. */
static void light(float side, float alpha, int on)
{
#ifdef D3D6
    D3DLIGHT2 l;
    memset(&l, 0, sizeof l);
    l.dwSize = sizeof l;
    l.dcvColor.r = l.dcvColor.g = l.dcvColor.b = 1;
    l.dcvColor.a = alpha;
    l.dwFlags = on ? D3DLIGHT_ACTIVE : 0;
#else
    D3DLIGHT7 l;
    memset(&l, 0, sizeof l);
    l.dcvDiffuse.r = l.dcvDiffuse.g = l.dcvDiffuse.b = 1;
    l.dcvDiffuse.a = alpha;
    l.dcvSpecular = l.dcvDiffuse;
#endif
    l.dltType = D3DLIGHT_DIRECTIONAL;
    l.dvDirection.x = side;
    l.dvDirection.z = 1;
#ifdef D3D6
    IDirect3DLight_SetLight(lamp, (D3DLIGHT *)&l);
#else
    DEV(SetLight)(dev, 0, &l);
    DEV(LightEnable)(dev, 0, on);
#endif
}

static void fog(DWORD mode, DWORD table)
{
    rs(D3DRENDERSTATE_FOGENABLE, mode || table);
    rs(D3DRENDERSTATE_FOGTABLEMODE, table);
#ifdef D3D6
    DEV(SetLightState)(dev, D3DLIGHTSTATE_FOGMODE, mode);
    DEV(SetLightState)(dev, D3DLIGHTSTATE_FOGSTART, bits(10));
    DEV(SetLightState)(dev, D3DLIGHTSTATE_FOGEND, bits(20));
    DEV(SetLightState)(dev, D3DLIGHTSTATE_FOGDENSITY, bits(0.05f));
#else
    rs(D3DRENDERSTATE_FOGVERTEXMODE, mode);
    rs(D3DRENDERSTATE_FOGSTART, bits(10));
    rs(D3DRENDERSTATE_FOGEND, bits(20));
    rs(D3DRENDERSTATE_FOGDENSITY, bits(0.05f));
#endif
}

static void ambient(DWORD color)
{
#ifdef D3D6
    DEV(SetLightState)(dev, D3DLIGHTSTATE_AMBIENT, color);
#else
    rs(D3DRENDERSTATE_AMBIENT, color);
#endif
}

/* The blue of a pixel, 5:6:5, of a triangle drawn with the same light and
   material, at the first vertex's depth, on a target filled with FFFF. */
static void draw(SURFACE *screen)
{
    static float v[3][6] = {{-40, 40, 5, 0, 0, -1}, {40, 40, 5, 0, 0, -1}, {0, -80, 5, 0, 0, -1}};
    DDSURFACEDESC2 d;
    DDBLTFX fill;
    HRESULT hr;
    memset(&fill, 0, sizeof fill);
    fill.dwSize = sizeof fill;
    fill.dwFillColor = 0xFFFF;
#ifdef D3D6
    IDirectDrawSurface4_Blt(screen, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fill);
#else
    IDirectDrawSurface7_Blt(screen, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fill);
#endif
    rs(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    rs(D3DRENDERSTATE_ZENABLE, 0);
    DEV(BeginScene)(dev);
    hr = DEV(DrawPrimitive)(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZ | D3DFVF_NORMAL, v, 3, 0);
    DEV(EndScene)(dev);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
#ifdef D3D6
    IDirectDrawSurface4_Lock(screen, 0, &d, DDLOCK_WAIT, 0);
    fprintf(out, "  drawn: %08lX, pixel %04X\n", hr, ((WORD *)((BYTE *)d.lpSurface + 32 * d.lPitch))[32]);
    IDirectDrawSurface4_Unlock(screen, 0);
#else
    IDirectDrawSurface7_Lock(screen, 0, &d, DDLOCK_WAIT, 0);
    fprintf(out, "  drawn: %08lX, pixel %04X\n", hr, ((WORD *)((BYTE *)d.lpSurface + 32 * d.lPitch))[32]);
    IDirectDrawSurface7_Unlock(screen, 0);
#endif
}

/* A lit row from 112 and one from 1D2. */
static void lit(const char *what)
{
    run(0x112, 0x401, 0, what);
    run(0x1D2, 0x401, 0, what);
}

/* Vertex fog with a camera 3 further back in the world, view and projection
   matrix, and with projections whose w isn't the depth; and which colors
   leave a lit vertex without a highlight. */
static void cameras(const float *unit, const float *nearer, const float *view)
{
    static const float moved[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.01f, 1, 0, 0, 2.02f, 3};
    static const float wide[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.01f, 2, 0, 0, -1.01f, 0};
    static const float flat[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0.02f, 0, 0, 0, 0, 1};
    static const char *const names[] = {"none", "world", "view", "projection", "w twice the depth", "w 1"};
    char what[80];
    int i, k;
    for (i = 1; i < 4; ++i)
        for (k = 0; k < 6; ++k) {
            fog(i, 0);
            DEV(SetTransform)(dev, D3DTRANSFORMSTATE_WORLD, (D3DMATRIX *)(k == 1 ? nearer : unit));
            DEV(SetTransform)(dev, D3DTRANSFORMSTATE_VIEW, (D3DMATRIX *)(k == 2 ? nearer : unit));
            DEV(SetTransform)(dev, D3DTRANSFORMSTATE_PROJECTION,
                              (D3DMATRIX *)(k == 3 ? moved : k == 4 ? wide : k == 5 ? flat : view));
            sprintf(what, "camera: %s, fog mode %d", names[k], i);
            run(0x142, 1, 0, what);
        }
    fog(0, 0);
    DEV(SetTransform)(dev, D3DTRANSFORMSTATE_PROJECTION, (D3DMATRIX *)view);
    for (i = 0; i < 4; ++i)
        for (k = 0; k < 2; ++k) {
            surface(i & 2 ? 0 : 1, 0, 0, (float)k);
            away = i & 1 ? 1 : -1;
            gloss = i == 3 ? 0x40000000 : 0x40102030;
            sprintf(what, "material specular %d, power %d, normal %.0f, own %06lX", k, i & 2 ? 0 : 1, away,
                    gloss & 0xFFFFFF);
            lit(what);
            run(0x142, 0x401, 0, what);
        }
    away = -1;
    gloss = 0x40000000;
    surface(1, 0, 0, 1);
    lit("own 000000, material specular 1");
    gloss = 0x40102030;
    light(0, 0, 0);
    surface(1, 0, 0, 0);
    lit("light off, material specular 0");
    surface(1, 0, 0, 1);
    lit("light off, material specular 1");
    light(0, 0, 1);
}

/* On the device `id`, everything, or only the powers and `cameras`. */
static void device(REFCLSID id, const char *name, SURFACE *screen, int all)
{
    static const DWORD formats[] = {0x112, 0x152, 0x142, 0x1C2, 0x104, 0x144, 0x1C4};
    static const DWORD ops[] = {0, 1, 4, 5, 0x400, 0x401};
    /* A power of 0 first of all, after 1 and after 8. */
    static const float powers[] = {0, 0.001f, 0.0011f, 1, 0, 0.0005f, 0.5f, 8, 0, 0.0005f, -1, 0.0015f};
    static const float unit[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    static const float nearer[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 3, 1};
    static const float view[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.01f, 1, 0, 0, -1.01f, 0};
    static const float twice[16] = {2, 0, 0, 0, 0, 3, 0, 0, 0.5f, 0.25f, 1, 0, 0, 0, 0, 1};
    char what[120];
    int i, k;
    HRESULT hr;
#ifdef D3D6
    D3DVIEWPORT2 v;
    D3DMATERIAL m;
    hr = D3D(CreateDevice)(d3d, id, screen, &dev, 0);
#else
    D3DVIEWPORT7 v = {0, 0, 64, 64, 0, 1};
    hr = D3D(CreateDevice)(d3d, id, screen, &dev);
#endif
    fprintf(out, "== %s: %08lX\n", name, hr);
    if (hr)
        return;
#ifdef D3D6
    D3D(CreateViewport)(d3d, &vp, 0);
    DEV(AddViewport)(dev, vp);
    memset(&v, 0, sizeof v);
    v.dwSize = sizeof v;
    v.dwWidth = v.dwHeight = 64;
    v.dvClipX = -1;
    v.dvClipY = 1;
    v.dvClipWidth = v.dvClipHeight = 2;
    v.dvMaxZ = 1;
    IDirect3DViewport3_SetViewport2(vp, &v);
    DEV(SetCurrentViewport)(dev, vp);
    memset(&m, 0, sizeof m);
    m.dwSize = sizeof m;
    D3D(CreateMaterial)(d3d, &material, 0);
    IDirect3DMaterial3_SetMaterial(material, &m);
    IDirect3DMaterial3_GetHandle(material, dev, &handle);
    D3D(CreateLight)(d3d, &lamp, 0);
    light(0, 0, 1);
    IDirect3DViewport3_AddLight(vp, lamp);
#else
    DEV(SetViewport)(dev, &v);
#endif
    DEV(SetTransform)(dev, D3DTRANSFORMSTATE_WORLD, (D3DMATRIX *)unit);
    DEV(SetTransform)(dev, D3DTRANSFORMSTATE_VIEW, (D3DMATRIX *)unit);
    DEV(SetTransform)(dev, D3DTRANSFORMSTATE_PROJECTION, (D3DMATRIX *)view);
    ambient(0);
    rs(D3DRENDERSTATE_SPECULARENABLE, 1);
    fog(0, 0);
    light(1.732f, 0, 1);
    for (i = 0; i < 12; ++i) {
        surface(powers[i], 0, 0, 1);
        sprintf(what, "light 60 degrees off, power %.4f", powers[i]);
        run(0x112, 0x401, 0, what);
        draw(screen);
    }
    surface(1, 0, 0, 1);
    light(0, 0, 1);
    cameras(unit, nearer, view);
    if (!all) {
        DEV(Release)(dev);
        return;
    }

    for (i = 0; i < 7; ++i)
        for (k = 0; k < 6; ++k) {
            run(formats[i], ops[k], 0, "plain");
            if (ops[k] == 1)
                run(formats[i], 1, 1, "plain");
        }
    for (i = 1; i < 4; ++i)
        for (k = 0; k < 4; ++k) {
            fog(i, k == 3 ? 3 : 0);
            rs(D3DRENDERSTATE_RANGEFOGENABLE, k & 1);
            DEV(SetTransform)(dev, D3DTRANSFORMSTATE_VIEW, (D3DMATRIX *)(k == 2 ? nearer : unit));
            sprintf(what, "fog mode %d%s", i, k == 1 ? ", range" : k == 2 ? ", 3 further" : k == 3 ? ", table too, range" : "");
            run(0x142, 1, 0, what);
            run(0x152, 0x401, 0, what);
        }
    fog(0, 0);
    rs(D3DRENDERSTATE_RANGEFOGENABLE, 0);
    light(0, 1, 1);
    run(0x152, 0x401, 0, "light with an alpha of 1");
    light(0, 0, 0);
    run(0x152, 0x401, 0, "light off");
    light(0, 0, 1);
    away = 1;
    run(0x112, 0x401, 0, "normal turned away");
    away = -1;
    surface(1, 0, 0, 0);
    run(0x112, 0x401, 0, "no specular color");
    surface(1, 0.25f, 0.5f, 1);
    ambient(0x00808080);
    run(0x112, 0x401, 0, "ambient and emissive");
    run(0x142, 0x401, 0, "ambient and emissive");
    run(0x1C2, 0x401, 0, "ambient and emissive");
    ambient(0);
    surface(1, 0, 0, 1);
    for (i = 0; i < 2; ++i) {
        rs((D3DRENDERSTATETYPE)137, i);
        sprintf(what, "state 137 %d", i);
        run(0x152, 0x401, 0, what);
        run(0x152, 1, 0, what);
    }
#ifndef D3D6
    for (i = 0; i < 3; ++i)
        for (k = 0; k < 2; ++k) {
            rs(D3DRENDERSTATE_SPECULARMATERIALSOURCE, i);
            rs(D3DRENDERSTATE_COLORVERTEX, k);
            sprintf(what, "specular source %d, vertex colors %d", i, k);
            run(0x1D2, 0x401, 0, what);
            run(0x112, 0x401, 0, what);
        }
    rs(D3DRENDERSTATE_SPECULARMATERIALSOURCE, 2);
    strided(0x152, 1);
    strided(0x152, 0x401);
    strided(0x1C4, 1);
#endif
    DEV(SetTextureStageState)(dev, 0, D3DTSS_TEXCOORDINDEX, 0x20000);
    run(0x142, 1, 0, "camera position as coordinates");
    run(0x1C4, 1, 0, "camera position as coordinates");
    DEV(SetTextureStageState)(dev, 0, D3DTSS_TEXCOORDINDEX, 0);
    DEV(SetTransform)(dev, (D3DTRANSFORMSTATETYPE)16, (D3DMATRIX *)twice);
    DEV(SetTextureStageState)(dev, 0, D3DTSS_TEXTURETRANSFORMFLAGS, 2);
    run(0x142, 1, 0, "texture transform");
    run(0x1C4, 1, 0, "texture transform");
    DEV(Release)(dev);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show_cmd)
{
    SURFACE *s;
    DDSURFACEDESC2 d;
    HWND w = CreateWindow("STATIC", "PVMORE", WS_POPUP, 0, 0, 64, 64, 0, 0, inst, 0);
    HMODULE ddraw = LoadLibrary("DDRAW.DLL");
    HRESULT hr;
#ifdef D3D6
    typedef HRESULT(WINAPI * create)(GUID *, void **, IUnknown *);
    IDirectDraw *first;
    out = fopen(LOG, "w");
    hr = ((create)GetProcAddress(ddraw, "DirectDrawCreate"))(0, (void **)&first, 0);
    IDirectDraw_QueryInterface(first, &dd4, (void **)&dd);
    fprintf(out, "DirectDraw %08lX\n", hr);
#else
    typedef HRESULT(WINAPI * create)(GUID *, void **, REFIID, IUnknown *);
    out = fopen(LOG, "w");
    hr = ((create)GetProcAddress(ddraw, "DirectDrawCreateEx"))(0, (void **)&dd, &dd7, 0);
    fprintf(out, "DirectDraw %08lX\n", hr);
#endif
    DD(SetCooperativeLevel)(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT);
    hr = DD(SetDisplayMode)(dd, 640, 480, 16, 0, 0);
    fprintf(out, "mode %08lX\n", hr);
#ifdef D3D6
    DD(QueryInterface)(dd, &IID_IDirect3D3, (void **)&d3d);
#else
    DD(QueryInterface)(dd, &IID_IDirect3D7, (void **)&d3d);
#endif
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    hr = DD(CreateSurface)(dd, &d, &s, 0);
    fprintf(out, "target %08lX\n", hr);
    if (!hr)
        device(&IID_IDirect3DHALDevice, "HAL", s, 1);
    d.ddsCaps.dwCaps = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    hr = DD(CreateSurface)(dd, &d, &s, 0);
    fprintf(out, "target in system memory %08lX\n", hr);
    if (!hr)
        device(&IID_IDirect3DRGBDevice, "RGB", s, 0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

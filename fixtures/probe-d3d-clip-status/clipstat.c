/* clipstat: what Direct3D's clip status holds after SetClipStatus, draws,
 * ProcessVertices and execute buffers (#2905).
 *
 * It runs one list of cases on IDirect3DDevice2, 3 and 7, on the RGB
 * device and on the card's HAL, with and without a depth buffer. The
 * matrices are identities and the viewport is the 64x64 target, so a
 * vertex's position is its clip position with a w of 1. Each case sets
 * the clip status, makes its calls and logs what GetClipStatus gives.
 * Each device has a process of its own. Writes C:\PRB\CLIPSTAT.TXT. */
#define INITGUID
#define DIRECT3D_VERSION 0x0700
#include <windows.h>
#include <io.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ddraw.h>
#include <d3d.h>

/* The target's and the viewport's width and height. With another than 64
 * the RGB devices without a depth buffer run alone. */
#ifndef SIDE
#define SIDE 64
#endif
#define BIG 1000000.0f
#define ALL_UNION 0x00000FFF
#define ALL_INTER 0x00FFF000
#define ZNOT 0x01000000
#define UNWRITTEN 0x5A5A5A5A
#define RS_CLIPPING 136
#define RS_LIGHTING 137
#define RS_EXTENTS 138
#define RS_CLIPPLANEENABLE 152

static FILE *out;

struct vtx { float x, y, z; DWORD color; };
struct tlv { float x, y, z, rhw; DWORD color; };
#define FVF_L (D3DFVF_XYZ | D3DFVF_DIFFUSE)
#define FVF_T (D3DFVF_XYZRHW | D3DFVF_DIFFUSE)

static LPDIRECTDRAW dd1;
static LPDIRECTDRAW4 dd4;
static LPDIRECTDRAW7 dd7;
static LPDIRECT3D2 d32;
static LPDIRECT3D3 d33;
static LPDIRECT3D7 d37;
static LPDIRECTDRAWSURFACE target1, depth1;
static LPDIRECTDRAWSURFACE4 target4, depth4;
static LPDIRECTDRAWSURFACE7 target7, depth7;
static LPDIRECT3DDEVICE dev1;
static LPDIRECT3DDEVICE2 dev2;
static LPDIRECT3DDEVICE3 dev3;
static LPDIRECT3DDEVICE7 dev7;
static LPDIRECT3DVIEWPORT2 vp2;
static LPDIRECT3DVIEWPORT3 vp3;
static int ver;

/* The calls, whatever the interface. */
static HRESULT set_cs(D3DCLIPSTATUS *c)
{
    if (ver == 2) return IDirect3DDevice2_SetClipStatus(dev2, c);
    if (ver == 3) return IDirect3DDevice3_SetClipStatus(dev3, c);
    return IDirect3DDevice7_SetClipStatus(dev7, c);
}

static HRESULT get_cs(D3DCLIPSTATUS *c)
{
    if (ver == 2) return IDirect3DDevice2_GetClipStatus(dev2, c);
    if (ver == 3) return IDirect3DDevice3_GetClipStatus(dev3, c);
    return IDirect3DDevice7_GetClipStatus(dev7, c);
}

static HRESULT rs(DWORD s, DWORD v)
{
    if (ver == 2) return IDirect3DDevice2_SetRenderState(dev2, s, v);
    if (ver == 3) return IDirect3DDevice3_SetRenderState(dev3, s, v);
    return IDirect3DDevice7_SetRenderState(dev7, s, v);
}

static void begin(void)
{
    if (ver == 2) IDirect3DDevice2_BeginScene(dev2);
    else if (ver == 3) IDirect3DDevice3_BeginScene(dev3);
    else IDirect3DDevice7_BeginScene(dev7);
}

static void end(void)
{
    if (ver == 2) IDirect3DDevice2_EndScene(dev2);
    else if (ver == 3) IDirect3DDevice3_EndScene(dev3);
    else IDirect3DDevice7_EndScene(dev7);
}

/* `n` vertices of `fvf`, as `kind`, in the order of `idx` if given. */
static HRESULT prim(D3DPRIMITIVETYPE kind, DWORD fvf, void *v, DWORD n,
                    WORD *idx, DWORD ni, DWORD flags)
{
    HRESULT hr;
    begin();
    if (ver == 2) {
        /* Direct3D 5 takes its own vertex types. */
        static D3DLVERTEX l[16];
        static D3DTLVERTEX t[16];
        DWORD i;
        void *at;
        memset(l, 0, sizeof l);
        memset(t, 0, sizeof t);
        for (i = 0; i < n; i++) {
            if (fvf == FVF_L) {
                struct vtx *s = (struct vtx *)v + i;
                l[i].x = s->x; l[i].y = s->y; l[i].z = s->z;
                l[i].color = s->color;
            } else {
                struct tlv *s = (struct tlv *)v + i;
                t[i].sx = s->x; t[i].sy = s->y; t[i].sz = s->z;
                t[i].rhw = s->rhw; t[i].color = s->color;
            }
        }
        at = fvf == FVF_L ? (void *)l : (void *)t;
        if (idx)
            hr = IDirect3DDevice2_DrawIndexedPrimitive(dev2, kind,
                fvf == FVF_L ? D3DVT_LVERTEX : D3DVT_TLVERTEX, at, n, idx, ni,
                flags);
        else
            hr = IDirect3DDevice2_DrawPrimitive(dev2, kind,
                fvf == FVF_L ? D3DVT_LVERTEX : D3DVT_TLVERTEX, at, n, flags);
    } else if (ver == 3) {
        if (idx)
            hr = IDirect3DDevice3_DrawIndexedPrimitive(dev3, kind, fvf, v, n,
                                                       idx, ni, flags);
        else
            hr = IDirect3DDevice3_DrawPrimitive(dev3, kind, fvf, v, n, flags);
    } else {
        if (idx)
            hr = IDirect3DDevice7_DrawIndexedPrimitive(dev7, kind, fvf, v, n,
                                                       idx, ni, flags);
        else
            hr = IDirect3DDevice7_DrawPrimitive(dev7, kind, fvf, v, n, flags);
    }
    end();
    return hr;
}

static void num(float f)
{
    DWORD w;
    memcpy(&w, &f, 4);
    if (w == UNWRITTEN) fprintf(out, " -");
    else if (f >= BIG) fprintf(out, " big");
    else if (f <= -BIG) fprintf(out, " -big");
    else fprintf(out, " %.2f", f);
}

/* The case under way, for a fault's line, and the log on the disk. */
static char current[100];

static void flush(void)
{
    fflush(out);
    _commit(_fileno(out));
}

/* What GetClipStatus gives into a structure with `flags` and a pattern. */
static void show_as(const char *what, HRESULT hr, DWORD flags)
{
    D3DCLIPSTATUS c;
    DWORD *w = (DWORD *)&c;
    HRESULT g;
    int i;
    for (i = 0; i < 8; i++) w[i] = UNWRITTEN;
    c.dwFlags = flags;
    g = get_cs(&c);
    fprintf(out, "%-40s hr=%08lx get=%08lx f=%lx", what, hr, g, c.dwFlags);
    if (c.dwStatus == UNWRITTEN) fprintf(out, " s=-");
    else fprintf(out, " s=%07lx", c.dwStatus);
    fprintf(out, " x"); num(c.minx); num(c.maxx);
    fprintf(out, " y"); num(c.miny); num(c.maxy);
    fprintf(out, " z"); num(c.minz); num(c.maxz);
    fprintf(out, "\n");
    strcpy(current, what);
    flush();
}

static void show(const char *what, HRESULT hr) { show_as(what, hr, 3); }

static HRESULT set(DWORD flags, DWORD status, float lo, float hi)
{
    D3DCLIPSTATUS c;
    c.dwFlags = flags;
    c.dwStatus = status;
    c.minx = c.miny = c.minz = lo;
    c.maxx = c.maxy = c.maxz = hi;
    return set_cs(&c);
}

/* The status to start a case from, with an empty rectangle. */
static HRESULT base(DWORD status) { return set(3, status, BIG, -BIG); }

/* Triangles, named after where they are. */
struct shape { const char *name; float v[3][3]; };
static const struct shape shapes[] = {
    {"in",      {{-.5f, -.5f, .5f}, {.5f, -.5f, .5f}, {0, .5f, .5f}}},
    {"left",    {{-3, -.5f, .5f}, {-2, -.5f, .5f}, {-2.5f, .5f, .5f}}},
    {"right",   {{2, -.5f, .5f}, {3, -.5f, .5f}, {2.5f, .5f, .5f}}},
    {"top",     {{-.5f, 2, .5f}, {.5f, 2, .5f}, {0, 3, .5f}}},
    {"bottom",  {{-.5f, -3, .5f}, {.5f, -3, .5f}, {0, -2, .5f}}},
    {"front",   {{-.5f, -.5f, -1}, {.5f, -.5f, -1}, {0, .5f, -1}}},
    {"back",    {{-.5f, -.5f, 2}, {.5f, -.5f, 2}, {0, .5f, 2}}},
    {"lefttop", {{-3, 2, .5f}, {-2, 2, .5f}, {-2.5f, 3, .5f}}},
    {"xleft",   {{-1.5f, -.5f, .5f}, {.5f, -.5f, .5f}, {0, .5f, .5f}}},
    {"xboth",   {{-1.5f, -.5f, .5f}, {1.5f, -.5f, .5f}, {0, .5f, .5f}}},
    {"xfront",  {{-.75f, -.5f, -1}, {.5f, -.5f, .5f}, {0, .5f, .5f}}},
    {"xback",   {{-.75f, -.5f, 2}, {.5f, -.5f, .5f}, {0, .5f, .5f}}},
    {"xtop",    {{-.5f, -.5f, .5f}, {.5f, -.5f, .5f}, {0, 1.5f, .5f}}},
    {"edge",    {{-1, -1, 0}, {1, -1, 0}, {1, 1, 1}}},
    /* 15.36 to 48.64 on the screen. */
    {"frac",    {{-.52f, -.52f, .5f}, {.52f, -.52f, .5f}, {0, .52f, .5f}}},
    /* 15.5 to 49.5 across and 17.5 to 49.5 down, for the rounding. */
    {"half",    {{-.515625f, -.546875f, .5f}, {.546875f, -.546875f, .5f},
                 {0, .453125f, .5f}}},
};
#define NSHAPES (int)(sizeof shapes / sizeof shapes[0])
enum { IN_, LEFT, RIGHT, TOP, BOTTOM, FRONT, BACK, LEFTTOP, XLEFT, XBOTH, XFRONT, XBACK,
       XTOP, EDGE, FRAC, HALF };

static void fill(struct vtx *v, int s)
{
    int i;
    for (i = 0; i < 3; i++) {
        v[i].x = shapes[s].v[i][0];
        v[i].y = shapes[s].v[i][1];
        v[i].z = shapes[s].v[i][2];
        v[i].color = 0xFFFFFFFF;
    }
}

/* The same triangle, transformed already. */
static void fill_t(struct tlv *v, int s)
{
    int i;
    for (i = 0; i < 3; i++) {
        v[i].x = (shapes[s].v[i][0] + 1) * SIDE / 2;
        v[i].y = (1 - shapes[s].v[i][1]) * SIDE / 2;
        v[i].z = shapes[s].v[i][2];
        v[i].rhw = 1;
        v[i].color = 0xFFFFFFFF;
    }
}

static HRESULT tri(int s, DWORD flags)
{
    struct vtx v[3];
    fill(v, s);
    return prim(D3DPT_TRIANGLELIST, FVF_L, v, 3, NULL, 0, flags);
}

static HRESULT tri_t(int s, DWORD flags)
{
    struct tlv v[3];
    fill_t(v, s);
    return prim(D3DPT_TRIANGLELIST, FVF_T, v, 3, NULL, 0, flags);
}

/* What SetClipStatus keeps, and what GetClipStatus's flags do. */
static void set_get(void)
{
    char t[80];
    HRESULT hr;
    DWORD f, g;
    show("initial", 0);
    show("initial, again", 0);
    show("tri in, nothing set", tri(IN_, 0));
    show("tri left, nothing set", tri(LEFT, 0));
    for (f = 0; f <= 7; f++) {
        hr = set(3, 0x111111, 1, 2);
        hr = set(f, 0xABC, 7, 8);
        sprintf(t, "set flags %lu over 3/111111/1,2", f);
        show(t, hr);
    }
    for (f = 0; f <= 3; f++)
        for (g = 0; g <= 4; g++) {
            set(3, 0x111111, 1, 2);
            hr = set(f, 0xABC, 7, 8);
            sprintf(t, "set flags %lu, get with flags %lu", f, g);
            show_as(t, hr, g);
        }
    for (f = 0; f <= 3; f++) {
        base(ALL_INTER | ZNOT);
        hr = set(f, ALL_INTER | ZNOT, BIG, -BIG);
        hr = tri(XLEFT, 0);
        sprintf(t, "set flags %lu, tri xleft", f);
        show(t, hr);
    }
    base(0xFFFFFFFF);
    show("set status FFFFFFFF", 0);
    base(ALL_INTER | ZNOT);
    begin();
    end();
    show("set default, empty scene", 0);
}

static const DWORD starts[] = {0, ALL_INTER, ALL_INTER | ZNOT, ZNOT, ALL_UNION};
#define NSTARTS (int)(sizeof starts / sizeof starts[0])

static void draws(void)
{
    char t[80];
    HRESULT hr;
    int s, k;
    struct vtx v[12];
    struct tlv tl[6];
    static WORD first[3] = {0, 1, 2};
    static WORD both[6] = {0, 1, 2, 3, 4, 5};

    for (k = 0; k < NSTARTS; k++)
        for (s = 0; s < NSHAPES; s++) {
            base(starts[k]);
            hr = tri(s, 0);
            sprintf(t, "tri %s from %07lx", shapes[s].name, starts[k]);
            show(t, hr);
        }
    /* Several draws. */
    base(ALL_INTER);
    tri(LEFT, 0);
    show("tri left, left", tri(LEFT, 0));
    show("... then lefttop", tri(LEFTTOP, 0));
    show("... then top", tri(TOP, 0));
    show("... then left", tri(LEFT, 0));
    base(ALL_INTER);
    tri(LEFT, 0);
    show("tri left, in", tri(IN_, 0));
    base(ALL_INTER);
    tri(IN_, 0);
    show("tri in, left", tri(LEFT, 0));

    /* One draw of several triangles, and of vertices that none uses. */
    fill(v, LEFT);
    fill(v + 3, RIGHT);
    base(ALL_INTER);
    show("list left+right", prim(D3DPT_TRIANGLELIST, FVF_L, v, 6, NULL, 0, 0));
    base(ALL_INTER);
    show("indexed left+right",
         prim(D3DPT_TRIANGLELIST, FVF_L, v, 6, both, 6, 0));
    base(ALL_INTER);
    show("indexed left, unused right",
         prim(D3DPT_TRIANGLELIST, FVF_L, v, 6, first, 3, 0));
    fill(v + 3, IN_);
    base(ALL_INTER);
    show("indexed left, unused in",
         prim(D3DPT_TRIANGLELIST, FVF_L, v, 6, first, 3, 0));
    fill(v, IN_);
    fill(v + 3, LEFT);
    base(ALL_INTER);
    show("indexed in, unused left",
         prim(D3DPT_TRIANGLELIST, FVF_L, v, 6, first, 3, 0));
    fill(v, XLEFT);
    base(ALL_INTER);
    show("strip xleft", prim(D3DPT_TRIANGLESTRIP, FVF_L, v, 3, NULL, 0, 0));
    base(ALL_INTER);
    show("fan xleft", prim(D3DPT_TRIANGLEFAN, FVF_L, v, 3, NULL, 0, 0));

    /* The flags and states of a draw. */
    for (s = 0; s < 3; s++) {
        static const int which[3] = {IN_, LEFT, XLEFT};
        const char *n = shapes[which[s]].name;
        static const struct { const char *name; DWORD f; } fl[] = {
            {"WAIT", D3DDP_WAIT}, {"DONOTCLIP", D3DDP_DONOTCLIP},
            {"DONOTUPDATEEXTENTS", D3DDP_DONOTUPDATEEXTENTS},
            {"DONOTLIGHT", D3DDP_DONOTLIGHT},
        };
        for (k = 0; k < 4; k++) {
            /* The others with DONOTCLIP come last (unclipped). */
            if (k == 1 && which[s] != IN_)
                continue;
            base(ALL_INTER);
            hr = tri(which[s], fl[k].f);
            sprintf(t, "tri %s, %s", n, fl[k].name);
            show(t, hr);
        }
        base(ALL_INTER);
        rs(RS_EXTENTS, TRUE);
        hr = tri(which[s], 0);
        sprintf(t, "tri %s, EXTENTS on", n);
        show(t, hr);
        rs(RS_EXTENTS, FALSE);
        base(ALL_INTER);
        hr = tri(which[s], 0);
        sprintf(t, "tri %s, EXTENTS off again", n);
        show(t, hr);
    }
    if (ver > 2) {
        base(ALL_INTER);
        rs(RS_CLIPPING, FALSE);
        show("tri in, CLIPPING off", tri(IN_, 0));
        rs(RS_CLIPPING, TRUE);
    }

    if (ver == 7) {
        /* Direct3D 7 has the extents behind a state. */
        rs(RS_EXTENTS, TRUE);
        for (s = 0; s < NSHAPES; s++) {
            base(ALL_INTER);
            hr = tri(s, 0);
            sprintf(t, "EXTENTS on, tri %s", shapes[s].name);
            show(t, hr);
            base(ALL_INTER);
            hr = tri_t(s, 0);
            sprintf(t, "EXTENTS on, rhw %s", shapes[s].name);
            show(t, hr);
        }
        base(ALL_INTER);
        tri(LEFT, 0);
        show("EXTENTS on, tri left, in", tri(IN_, 0));
        base(ALL_INTER);
        show("EXTENTS on, tri in, DONOTUPDATEEXTENTS",
             tri(IN_, D3DDP_DONOTUPDATEEXTENTS));
        base(ALL_INTER);
        show("EXTENTS on, rhw in, DONOTUPDATEEXTENTS",
             tri_t(IN_, D3DDP_DONOTUPDATEEXTENTS));
        rs(RS_EXTENTS, FALSE);
    }

    /* Transformed vertices. */
    for (k = 0; k < 2; k++)
        for (s = 0; s < NSHAPES; s++) {
            base(k ? ALL_INTER | ZNOT : 0);
            hr = tri_t(s, 0);
            sprintf(t, "rhw %s from %07lx", shapes[s].name,
                    k ? ALL_INTER | ZNOT : 0ul);
            show(t, hr);
        }
    base(ALL_INTER);
    show("rhw in, DONOTCLIP", tri_t(IN_, D3DDP_DONOTCLIP));
    if (ver == 7) {
        /* Direct3D 7 passes over the flag. */
        base(ALL_INTER);
        show("tri left, flag DONOTCLIP", tri(LEFT, D3DDP_DONOTCLIP));
        base(ALL_INTER);
        show("tri xleft, flag DONOTCLIP", tri(XLEFT, D3DDP_DONOTCLIP));
        base(ALL_INTER);
        show("rhw left, flag DONOTCLIP", tri_t(LEFT, D3DDP_DONOTCLIP));
        base(ALL_INTER);
        show("rhw xleft, flag DONOTCLIP", tri_t(XLEFT, D3DDP_DONOTCLIP));
    }
    base(ALL_INTER);
    show("rhw in, DONOTUPDATEEXTENTS", tri_t(IN_, D3DDP_DONOTUPDATEEXTENTS));
    base(ALL_INTER);
    show("rhw xleft, DONOTUPDATEEXTENTS",
         tri_t(XLEFT, D3DDP_DONOTUPDATEEXTENTS));
    if (ver == 7) {
        base(ALL_INTER);
        rs(RS_EXTENTS, TRUE);
        show("rhw in, EXTENTS on", tri_t(IN_, 0));
        base(ALL_INTER);
        show("rhw xleft, EXTENTS on", tri_t(XLEFT, 0));
        rs(RS_EXTENTS, FALSE);
    }
    fill_t(tl, IN_);
    fill_t(tl + 3, LEFT);
    base(ALL_INTER);
    show("rhw indexed in, unused left",
         prim(D3DPT_TRIANGLELIST, FVF_T, tl, 6, first, 3, 0));
}

/* Points and lines, last: a driver may fail on them. */
static void points(void)
{
    struct vtx v[3];
    fill(v, XLEFT);
    base(ALL_INTER);
    show("points xleft", prim(D3DPT_POINTLIST, FVF_L, v, 3, NULL, 0, 0));
    base(ALL_INTER);
    show("line xleft", prim(D3DPT_LINELIST, FVF_L, v, 2, NULL, 0, 0));
    base(ALL_INTER);
    show("line strip xleft", prim(D3DPT_LINESTRIP, FVF_L, v, 3, NULL, 0, 0));
    fill(v, LEFT);
    base(ALL_INTER);
    show("points left", prim(D3DPT_POINTLIST, FVF_L, v, 3, NULL, 0, 0));
}

/* Draws outside with D3DDP_DONOTCLIP break the flag's promise. */
static void unclipped(void)
{
    static const int which[] = {LEFT, XLEFT, XBOTH, FRONT};
    char t[80];
    HRESULT hr;
    int k, s;
    for (k = 0; k < 2; k++)
        for (s = 0; s < 4; s++) {
            base(ALL_INTER);
            if (ver == 7) rs(RS_CLIPPING, FALSE);
            hr = k ? tri_t(which[s], ver == 7 ? 0 : D3DDP_DONOTCLIP)
                   : tri(which[s], ver == 7 ? 0 : D3DDP_DONOTCLIP);
            if (ver == 7) rs(RS_CLIPPING, TRUE);
            sprintf(t, "unclipped %s %s", k ? "rhw" : "tri",
                    shapes[which[s]].name);
            show(t, hr);
        }
}

/* A viewport that isn't the whole target: 40x40 at (8, 8). */
static void viewport(void)
{
    static const int which[] = {IN_, LEFT, XLEFT, XBOTH, XTOP};
    char t[80];
    HRESULT hr = 0;
    int k, s;
    if (ver == 7) {
        D3DVIEWPORT7 v;
        memset(&v, 0, sizeof v);
        v.dwX = v.dwY = 8;
        v.dwWidth = v.dwHeight = 40;
        v.dvMaxZ = 1;
        hr = IDirect3DDevice7_SetViewport(dev7, &v);
    } else {
        D3DVIEWPORT2 v;
        memset(&v, 0, sizeof v);
        v.dwSize = sizeof v;
        v.dwX = v.dwY = 8;
        v.dwWidth = v.dwHeight = 40;
        v.dvClipX = -1;
        v.dvClipY = 1;
        v.dvClipWidth = v.dvClipHeight = 2;
        v.dvMaxZ = 1;
        hr = ver == 2 ? IDirect3DViewport2_SetViewport2(vp2, &v)
                      : IDirect3DViewport3_SetViewport2(vp3, &v);
    }
    fprintf(out, "viewport 40x40 at 8,8: %08lx\n", hr);
    if (ver == 7) rs(RS_EXTENTS, TRUE);
    for (k = 0; k < 2; k++)
        for (s = 0; s < 5; s++) {
            base(ALL_INTER);
            hr = k ? tri_t(which[s], 0) : tri(which[s], 0);
            sprintf(t, "small viewport, %s %s", k ? "rhw" : "tri",
                    shapes[which[s]].name);
            show(t, hr);
        }
    if (ver == 7) rs(RS_EXTENTS, FALSE);
}

/* Whether a depth test changes D3DSTATUS_ZNOTVISIBLE. */
static void depths(int hal, int z)
{
    DDBLTFX fx;
    HRESULT hr;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillDepth = 0x8000;
    if (!z) return;
    if (ver == 7)
        hr = IDirectDrawSurface7_Blt(depth7, NULL, NULL, NULL,
                                     DDBLT_DEPTHFILL | DDBLT_WAIT, &fx);
    else if (ver == 3)
        hr = IDirectDrawSurface4_Blt(depth4, NULL, NULL, NULL,
                                     DDBLT_DEPTHFILL | DDBLT_WAIT, &fx);
    else
        hr = IDirectDrawSurface_Blt(depth1, NULL, NULL, NULL,
                                    DDBLT_DEPTHFILL | DDBLT_WAIT, &fx);
    fprintf(out, "depth fill %08lx\n", hr);
    rs(D3DRENDERSTATE_ZENABLE, TRUE);
    rs(D3DRENDERSTATE_ZWRITEENABLE, FALSE);
    rs(D3DRENDERSTATE_ZFUNC, D3DCMP_LESS);
    base(ZNOT);
    show("depth less, from ZNOTVISIBLE", tri(IN_, 0));
    base(0);
    show("depth less, from 0", tri(IN_, 0));
    /* 86Box ends with the next ones on its Voodoo 3. */
    if (hal) {
        rs(D3DRENDERSTATE_ZENABLE, FALSE);
        return;
    }
    rs(D3DRENDERSTATE_ZFUNC, D3DCMP_NEVER);
    base(ZNOT);
    show("depth never, from ZNOTVISIBLE", tri(IN_, 0));
    base(0);
    show("depth never, from 0", tri(IN_, 0));
    rs(D3DRENDERSTATE_ZFUNC, D3DCMP_ALWAYS);
    base(ZNOT);
    show("depth always, from ZNOTVISIBLE", tri(IN_, 0));
    base(0);
    show("depth always, from 0", tri(IN_, 0));
    rs(D3DRENDERSTATE_ZENABLE, FALSE);
}

/* The user's clip planes, which have bits of their own. */
static void planes(void)
{
    static D3DVALUE p[4] = {1, 0, 0, 0}; /* x >= 0 */
    if (ver != 7) return;
    IDirect3DDevice7_SetClipPlane(dev7, 0, p);
    rs(RS_CLIPPLANEENABLE, 1);
    base(ALL_INTER);
    show("plane x>=0, tri in", tri(IN_, 0));
    base(ALL_INTER);
    show("plane x>=0, tri left", tri(LEFT, 0));
    base(0);
    show("plane x>=0, tri left from 0", tri(LEFT, 0));
    rs(RS_CLIPPLANEENABLE, 0);
}

/* Vertex buffers. */
static LPDIRECT3DVERTEXBUFFER src3, dst3, raw3;
static LPDIRECT3DVERTEXBUFFER7 src7, dst7, raw7;

static HRESULT make_vb(void)
{
    HRESULT a, b, c;
    D3DVERTEXBUFFERDESC d;
    int i;
    for (i = 0; i < 3; i++) {
        memset(&d, 0, sizeof d);
        d.dwSize = sizeof d;
        d.dwCaps = D3DVBCAPS_SYSTEMMEMORY | (i == 2 ? D3DVBCAPS_DONOTCLIP : 0);
        d.dwFVF = i ? FVF_T : FVF_L;
        d.dwNumVertices = 6;
        if (ver == 3) {
            LPDIRECT3DVERTEXBUFFER *at = i == 0 ? &src3 : i == 1 ? &dst3 : &raw3;
            a = IDirect3D3_CreateVertexBuffer(d33, &d, at, 0, NULL);
        } else {
            LPDIRECT3DVERTEXBUFFER7 *at =
                i == 0 ? &src7 : i == 1 ? &dst7 : &raw7;
            a = IDirect3D7_CreateVertexBuffer(d37, &d, at, 0);
        }
        if (a) return a;
    }
    b = c = 0;
    return b | c;
}

static void load_vb(int s, int s2)
{
    void *at = NULL;
    if (ver == 3)
        IDirect3DVertexBuffer_Lock(src3, DDLOCK_WAIT, &at, NULL);
    else
        IDirect3DVertexBuffer7_Lock(src7, DDLOCK_WAIT, &at, NULL);
    if (at) {
        fill((struct vtx *)at, s);
        fill((struct vtx *)at + 3, s2);
    }
    if (ver == 3) IDirect3DVertexBuffer_Unlock(src3);
    else IDirect3DVertexBuffer7_Unlock(src7);
}

static HRESULT pv(int raw, DWORD op, DWORD n, DWORD flags)
{
    if (ver == 3)
        return IDirect3DVertexBuffer_ProcessVertices(
            raw ? raw3 : dst3, op, 0, n, src3, 0, dev3, flags);
    return IDirect3DVertexBuffer7_ProcessVertices(
        raw ? raw7 : dst7, op, 0, n, src7, 0, dev7, flags);
}

/* The source buffer, whose vertices are still to transform. */
static HRESULT draw_src(void)
{
    HRESULT hr;
    begin();
    if (ver == 3)
        hr = IDirect3DDevice3_DrawPrimitiveVB(dev3, D3DPT_TRIANGLELIST, src3,
                                              0, 6, 0);
    else
        hr = IDirect3DDevice7_DrawPrimitiveVB(dev7, D3DPT_TRIANGLELIST, src7,
                                              0, 6, 0);
    end();
    return hr;
}

static HRESULT draw_vb(DWORD first, DWORD n)
{
    HRESULT hr;
    WORD idx[3];
    idx[0] = (WORD)first;
    idx[1] = (WORD)(first + 1);
    idx[2] = (WORD)(first + 2);
    begin();
    if (n == 6) {
        if (ver == 3)
            hr = IDirect3DDevice3_DrawPrimitiveVB(dev3, D3DPT_TRIANGLELIST,
                                                  dst3, 0, 6, 0);
        else
            hr = IDirect3DDevice7_DrawPrimitiveVB(dev7, D3DPT_TRIANGLELIST,
                                                  dst7, 0, 6, 0);
    } else {
        if (ver == 3)
            hr = IDirect3DDevice3_DrawIndexedPrimitiveVB(
                dev3, D3DPT_TRIANGLELIST, dst3, idx, 3, 0);
        else
            hr = IDirect3DDevice7_DrawIndexedPrimitiveVB(
                dev7, D3DPT_TRIANGLELIST, dst7, 0, 6, idx, 3, 0);
    }
    end();
    return hr;
}

static void process(void)
{
    static const struct { const char *name; DWORD op; } ops[] = {
        {"T", D3DVOP_TRANSFORM},
        {"T|CLIP", D3DVOP_TRANSFORM | D3DVOP_CLIP},
        {"T|CLIP|LIGHT", D3DVOP_TRANSFORM | D3DVOP_CLIP | D3DVOP_LIGHT},
        {"T|EXTENTS", D3DVOP_TRANSFORM | D3DVOP_EXTENTS},
        {"T|CLIP|EXTENTS", D3DVOP_TRANSFORM | D3DVOP_CLIP | D3DVOP_EXTENTS},
    };
    char t[80];
    HRESULT hr;
    int s, k;
    DWORD f;
    if (ver == 2) return;
    hr = make_vb();
    fprintf(out, "CreateVertexBuffer %08lx\n", hr);
    if (hr) return;
    for (s = 0; s < NSHAPES; s++) {
        load_vb(s, s);
        for (k = 0; k < 5; k++) {
            base(ALL_INTER | ZNOT);
            hr = pv(0, ops[k].op, 3, 0);
            sprintf(t, "pv %s %s from 1FFF000", shapes[s].name, ops[k].name);
            show(t, hr);
        }
        base(0);
        hr = pv(0, ops[1].op, 3, 0);
        sprintf(t, "pv %s T|CLIP from 0", shapes[s].name);
        show(t, hr);
        /* Hidden & Dangerous's calls: flags 1, FFF000. */
        base(0);
        set(1, ALL_INTER, 0, 0);
        hr = pv(0, ops[2].op, 3, 0);
        sprintf(t, "pv %s, set 1/FFF000", shapes[s].name);
        show(t, hr);
        /* Direct3D 7's own code faults on this one. */
        if (ver == 7)
            continue;
        base(ALL_INTER);
        hr = pv(1, ops[1].op, 3, 0);
        sprintf(t, "pv %s T|CLIP, DONOTCLIP buffer", shapes[s].name);
        show(t, hr);
    }
    for (f = 0; f <= 3; f++) {
        load_vb(XLEFT, XLEFT);
        base(ALL_INTER);
        set(f, ALL_INTER, BIG, -BIG);
        hr = pv(0, ops[4].op, 3, 0);
        sprintf(t, "set flags %lu, pv xleft T|CLIP|EXTENTS", f);
        show(t, hr);
    }
    load_vb(LEFT, LEFT);
    base(ALL_INTER);
    pv(0, ops[1].op, 3, 0);
    show("pv left, left", pv(0, ops[1].op, 3, 0));
    load_vb(RIGHT, RIGHT);
    show("... then right", pv(0, ops[1].op, 3, 0));
    load_vb(LEFT, LEFT);
    show("... then left", pv(0, ops[1].op, 3, 0));
    load_vb(LEFT, IN_);
    base(ALL_INTER);
    show("pv left+in", pv(0, ops[1].op, 6, 0));
    base(ALL_INTER);
    show("pv none", pv(0, ops[1].op, 0, 0));
    if (ver > 2) {
        load_vb(LEFT, LEFT);
        rs(RS_CLIPPING, FALSE);
        base(ALL_INTER);
        show("pv left T|CLIP, CLIPPING off", pv(0, ops[1].op, 3, 0));
        rs(RS_CLIPPING, TRUE);
    }
    /* Drawing what ProcessVertices made: do its codes count again? */
    load_vb(LEFT, IN_);
    pv(0, ops[1].op, 6, 0);
    base(ALL_INTER);
    show("draw vb left+in", draw_vb(0, 6));
    base(ALL_INTER);
    show("draw vb left+in, uses left", draw_vb(0, 3));
    base(ALL_INTER);
    show("draw vb left+in, uses in", draw_vb(3, 3));
    load_vb(LEFT, LEFT);
    pv(0, ops[1].op, 6, 0);
    base(ALL_INTER);
    show("draw vb left+left", draw_vb(0, 6));
    base(0);
    show("draw vb left+left from 0", draw_vb(0, 6));
    load_vb(XLEFT, XLEFT);
    pv(0, ops[1].op, 6, 0);
    base(ALL_INTER);
    show("draw vb xleft+xleft", draw_vb(0, 6));
    if (ver == 7) rs(RS_EXTENTS, TRUE);
    base(ALL_INTER);
    show("draw vb xleft+xleft, EXTENTS on", draw_vb(0, 6));
    base(ALL_INTER);
    show("draw untransformed vb xleft+xleft", draw_src());
    load_vb(LEFT, LEFT);
    base(ALL_INTER);
    show("draw untransformed vb left+left", draw_src());
    /* Made without D3DVOP_CLIP. */
    pv(0, ops[0].op, 6, 0);
    base(ALL_INTER);
    show("draw vb left+left made without CLIP", draw_vb(0, 6));
    load_vb(IN_, IN_);
    pv(0, ops[0].op, 6, 0);
    base(ALL_INTER);
    show("draw vb in+in made without CLIP", draw_vb(0, 6));
    if (ver == 7) rs(RS_EXTENTS, FALSE);
    if (ver == 3) {
        IDirect3DVertexBuffer_Release(src3);
        IDirect3DVertexBuffer_Release(dst3);
        IDirect3DVertexBuffer_Release(raw3);
    } else {
        IDirect3DVertexBuffer7_Release(src7);
        IDirect3DVertexBuffer7_Release(dst7);
        IDirect3DVertexBuffer7_Release(raw7);
    }
}

/* Execute buffers: their status is D3DEXECUTEDATA's. */
struct code { BYTE b[1024]; DWORD n; };

static void put(struct code *c, const void *p, DWORD n)
{
    memcpy(c->b + c->n, p, n);
    c->n += n;
}

static void op(struct code *c, BYTE o, BYTE size, WORD count)
{
    D3DINSTRUCTION i;
    i.bOpcode = o;
    i.bSize = size;
    i.wCount = count;
    put(c, &i, sizeof i);
}

static void op_pv(struct code *c, DWORD flags, WORD start, DWORD count)
{
    D3DPROCESSVERTICES p;
    memset(&p, 0, sizeof p);
    p.dwFlags = flags;
    p.wStart = start;
    p.dwCount = count;
    op(c, D3DOP_PROCESSVERTICES, sizeof p, 1);
    put(c, &p, sizeof p);
}

static void op_status(struct code *c, DWORD flags, DWORD status)
{
    D3DSTATUS s;
    s.dwFlags = flags;
    s.dwStatus = status;
    s.drExtent.x1 = 2048;
    s.drExtent.y1 = 2048;
    s.drExtent.x2 = 0;
    s.drExtent.y2 = 0;
    op(c, D3DOP_SETSTATUS, sizeof s, 1);
    put(c, &s, sizeof s);
}

static void op_tri(struct code *c, WORD first)
{
    D3DTRIANGLE t;
    t.v1 = first;
    t.v2 = (WORD)(first + 1);
    t.v3 = (WORD)(first + 2);
    t.wFlags = D3DTRIFLAG_EDGEENABLETRIANGLE;
    op(c, D3DOP_TRIANGLE, sizeof t, 1);
    put(c, &t, sizeof t);
}

/* Skip the next `skip` bytes where status & mask == value. */
static void op_branch(struct code *c, DWORD mask, DWORD value, DWORD skip)
{
    D3DBRANCH b;
    b.dwMask = mask;
    b.dwValue = value;
    b.bNegate = FALSE;
    b.dwOffset = sizeof(D3DINSTRUCTION) + sizeof b + skip;
    op(c, D3DOP_BRANCHFORWARD, sizeof b, 1);
    put(c, &b, sizeof b);
}

/* Run `c` over the vertices of the shapes `a` and `b` of `kind`: a
 * D3DVERTEX to light, a D3DLVERTEX or a D3DTLVERTEX, all 32 bytes. The
 * data starts with the status `status` and `flags`. */
static void run(const char *what, struct code *c, DWORD kind, int a, int b,
                DWORD flags, DWORD status, DWORD how)
{
    static LPDIRECT3DEXECUTEBUFFER eb;
    D3DEXECUTEBUFFERDESC d;
    D3DEXECUTEDATA e;
    HRESULT hr, x, g;
    BYTE *at;
    int i;
    LPDIRECT3DVIEWPORT vp1;
    op(c, D3DOP_EXIT, 0, 0);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = D3DDEB_BUFSIZE;
    d.dwBufferSize = 2048;
    hr = IDirect3DDevice_CreateExecuteBuffer(dev1, &d, &eb, NULL);
    if (hr) {
        fprintf(out, "%s: CreateExecuteBuffer %08lx\n", what, hr);
        return;
    }
    hr = IDirect3DExecuteBuffer_Lock(eb, &d);
    if (hr) {
        fprintf(out, "%s: Lock %08lx\n", what, hr);
        IDirect3DExecuteBuffer_Release(eb);
        return;
    }
    at = (BYTE *)d.lpData;
    for (i = 0; i < 6; i++) {
        struct vtx v[3];
        struct tlv t[3];
        fill(v, i < 3 ? a : b);
        fill_t(t, i < 3 ? a : b);
        memset(at + 32 * i, 0, 32);
        if (kind == D3DPROCESSVERTICES_COPY) {
            memcpy(at + 32 * i, &t[i % 3], sizeof t[0]);
        } else {
            memcpy(at + 32 * i, &v[i % 3], 12);
            if (kind == D3DPROCESSVERTICES_TRANSFORMLIGHT)
                ((D3DVERTEX *)(at + 32 * i))->nz = -1;
            else
                ((D3DLVERTEX *)(at + 32 * i))->color = 0xFFFFFFFF;
        }
    }
    memcpy(at + 256, c->b, c->n);
    IDirect3DExecuteBuffer_Unlock(eb);
    memset(&e, 0, sizeof e);
    e.dwSize = sizeof e;
    e.dwVertexOffset = 0;
    e.dwVertexCount = 6;
    e.dwInstructionOffset = 256;
    e.dwInstructionLength = c->n;
    e.dsStatus.dwFlags = flags;
    e.dsStatus.dwStatus = status;
    e.dsStatus.drExtent.x1 = 1000;
    e.dsStatus.drExtent.y1 = 1001;
    e.dsStatus.drExtent.x2 = -1002;
    e.dsStatus.drExtent.y2 = -1003;
    hr = IDirect3DExecuteBuffer_SetExecuteData(eb, &e);
    base(ALL_INTER | ZNOT | 0x40);
    IDirect3DViewport2_QueryInterface(vp2, &IID_IDirect3DViewport,
                                      (void **)&vp1);
    IDirect3DDevice_BeginScene(dev1);
    x = IDirect3DDevice_Execute(dev1, eb, vp1, how);
    IDirect3DDevice_EndScene(dev1);
    IDirect3DViewport_Release(vp1);
    memset(&e, 0x5A, sizeof e);
    e.dwSize = sizeof e;
    g = IDirect3DExecuteBuffer_GetExecuteData(eb, &e);
    fprintf(out, "%-40s set=%08lx ex=%08lx get=%08lx f=%lx s=%07lx"
            " x %ld %ld y %ld %ld\n", what, hr, x, g, e.dsStatus.dwFlags,
            e.dsStatus.dwStatus, e.dsStatus.drExtent.x1,
            e.dsStatus.drExtent.x2, e.dsStatus.drExtent.y1,
            e.dsStatus.drExtent.y2);
    show("   device's", 0);
    IDirect3DExecuteBuffer_Release(eb);
}

static void execute(void)
{
    static const char *kinds[3] = {"TRANSFORMLIGHT", "TRANSFORM", "COPY"};
    static const DWORD from[] = {0, ALL_INTER, ALL_INTER | ZNOT};
    struct code c;
    char t[100];
    int s, i, k;
    DWORD f;
    if (ver != 2) return;
    for (k = 0; k < 3; k++)
        for (s = 0; s < NSHAPES; s++)
            for (i = 0; i < 3; i++) {
                /* All starts for the lit vertices, one for the others. */
                if (k && i != 1) continue;
                c.n = 0;
                op_pv(&c, k, 0, 3);
                sprintf(t, "ex %s %s from %07lx", kinds[k], shapes[s].name,
                        from[i]);
                run(t, &c, k, s, s, 3, from[i], D3DEXECUTE_CLIPPED);
            }
    for (f = 0; f <= 3; f++) {
        c.n = 0;
        op_pv(&c, D3DPROCESSVERTICES_UPDATEEXTENTS, 0, 3);
        sprintf(t, "ex xleft UPDATEEXTENTS, data flags %lu", f);
        run(t, &c, 0, XLEFT, XLEFT, f, ALL_INTER, D3DEXECUTE_CLIPPED);
        c.n = 0;
        op_status(&c, f, 0xFFF040);
        sprintf(t, "ex SETSTATUS flags %lu alone", f);
        run(t, &c, 0, IN_, IN_, 3, 0x333, D3DEXECUTE_CLIPPED);
        c.n = 0;
        op_status(&c, f, ALL_INTER | ZNOT);
        op_pv(&c, D3DPROCESSVERTICES_UPDATEEXTENTS, 0, 3);
        sprintf(t, "ex SETSTATUS flags %lu, xleft", f);
        run(t, &c, 0, XLEFT, XLEFT, 3, 0, D3DEXECUTE_CLIPPED);
    }
    for (k = 0; k < 3; k++) {
        c.n = 0;
        op_pv(&c, k | D3DPROCESSVERTICES_UPDATEEXTENTS, 0, 3);
        op_pv(&c, k | D3DPROCESSVERTICES_UPDATEEXTENTS, 3, 3);
        sprintf(t, "ex %s left, then right", kinds[k]);
        run(t, &c, k, LEFT, RIGHT, 3, ALL_INTER, D3DEXECUTE_CLIPPED);
        c.n = 0;
        op_pv(&c, k | D3DPROCESSVERTICES_UPDATEEXTENTS, 0, 6);
        sprintf(t, "ex %s left+lefttop", kinds[k]);
        run(t, &c, k, LEFT, LEFTTOP, 3, ALL_INTER, D3DEXECUTE_CLIPPED);
    }
    c.n = 0;
    op_pv(&c, 0, 0, 3);
    run("ex left, UNCLIPPED", &c, 0, LEFT, LEFT, 3, ALL_INTER,
        D3DEXECUTE_UNCLIPPED);
    c.n = 0;
    op_pv(&c, 0, 0, 3);
    run("ex in, UNCLIPPED", &c, 0, IN_, IN_, 3, ALL_INTER,
        D3DEXECUTE_UNCLIPPED);
    c.n = 0;
    op_pv(&c, 0, 0, 3);
    op_tri(&c, 0);
    run("ex in, drawn", &c, 0, IN_, IN_, 3, ALL_INTER | ZNOT,
        D3DEXECUTE_CLIPPED);
    c.n = 0;
    op_pv(&c, 0, 0, 3);
    op_tri(&c, 0);
    run("ex xleft, drawn", &c, 0, XLEFT, XLEFT, 3, ALL_INTER | ZNOT,
        D3DEXECUTE_CLIPPED);
    c.n = 0;
    op_pv(&c, 0, 0, 3);
    op_tri(&c, 0);
    run("ex xfront, drawn", &c, 0, XFRONT, XFRONT, 3, ALL_INTER | ZNOT,
        D3DEXECUTE_CLIPPED);
    c.n = 0;
    op_pv(&c, D3DPROCESSVERTICES_COPY, 0, 3);
    op_tri(&c, 0);
    run("ex COPY xleft, drawn", &c, D3DPROCESSVERTICES_COPY, XLEFT, XLEFT, 3,
        ALL_INTER | ZNOT, D3DEXECUTE_CLIPPED);
    c.n = 0;
    op_pv(&c, D3DPROCESSVERTICES_COPY, 0, 3);
    run("ex COPY left, UNCLIPPED", &c, D3DPROCESSVERTICES_COPY, LEFT, LEFT, 3,
        ALL_INTER | ZNOT, D3DEXECUTE_UNCLIPPED);
    /* Programs of the time skip what isn't visible: the branch leaves
     * out the second PROCESSVERTICES, whose right bit then stays off. */
    for (i = 0; i < 2; i++) {
        c.n = 0;
        op_status(&c, 3, ALL_INTER | ZNOT);
        op_pv(&c, 0, 0, 3);
        op_branch(&c, ALL_INTER, 0,
                  sizeof(D3DINSTRUCTION) + sizeof(D3DPROCESSVERTICES));
        op_pv(&c, 0, 3, 3);
        sprintf(t, "ex %s, skip right if no intersection",
                i ? "left" : "in");
        run(t, &c, 0, i ? LEFT : IN_, RIGHT, 3, 0, D3DEXECUTE_CLIPPED);
    }
}

/* Devices. */
static void format(DDPIXELFORMAT *f, int z)
{
    memset(f, 0, sizeof *f);
    f->dwSize = sizeof *f;
    if (z) {
        f->dwFlags = DDPF_ZBUFFER;
        f->dwZBufferBitDepth = 16;
        f->dwZBitMask = 0xFFFF;
    } else {
        f->dwFlags = DDPF_RGB;
        f->dwRGBBitCount = 16;
        f->dwRBitMask = 0xF800;
        f->dwGBitMask = 0x07E0;
        f->dwBBitMask = 0x001F;
    }
}

static HRESULT surface(int hal, int z)
{
    DWORD mem = hal ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY;
    DWORD caps = mem | (z ? DDSCAPS_ZBUFFER
                          : DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE);
    if (ver == 2) {
        DDSURFACEDESC sd;
        memset(&sd, 0, sizeof sd);
        sd.dwSize = sizeof sd;
        sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        sd.ddsCaps.dwCaps = caps;
        sd.dwWidth = sd.dwHeight = SIDE;
        if (z) {
            sd.dwFlags |= DDSD_ZBUFFERBITDEPTH;
            sd.dwZBufferBitDepth = 16;
        } else {
            sd.dwFlags |= DDSD_PIXELFORMAT;
            format(&sd.ddpfPixelFormat, 0);
        }
        return IDirectDraw_CreateSurface(dd1, &sd, z ? &depth1 : &target1,
                                         NULL);
    } else {
        DDSURFACEDESC2 sd;
        memset(&sd, 0, sizeof sd);
        sd.dwSize = sizeof sd;
        sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
        sd.ddsCaps.dwCaps = caps;
        sd.dwWidth = sd.dwHeight = SIDE;
        format(&sd.ddpfPixelFormat, z);
        if (ver == 3)
            return IDirectDraw4_CreateSurface(dd4, &sd,
                                              z ? &depth4 : &target4, NULL);
        return IDirectDraw7_CreateSurface(dd7, &sd, z ? &depth7 : &target7,
                                          NULL);
    }
}

static HRESULT device(int hal)
{
    const GUID *id = hal ? &IID_IDirect3DHALDevice : &IID_IDirect3DRGBDevice;
    HRESULT hr;
    if (ver == 7) {
        D3DVIEWPORT7 v;
        hr = IDirect3D7_CreateDevice(d37, id, target7, &dev7);
        if (hr) return hr;
        memset(&v, 0, sizeof v);
        v.dwWidth = v.dwHeight = SIDE;
        v.dvMaxZ = 1;
        return IDirect3DDevice7_SetViewport(dev7, &v);
    } else {
        D3DVIEWPORT2 v;
        memset(&v, 0, sizeof v);
        v.dwSize = sizeof v;
        v.dwWidth = v.dwHeight = SIDE;
        v.dvClipX = -1;
        v.dvClipY = 1;
        v.dvClipWidth = v.dvClipHeight = 2;
        v.dvMaxZ = 1;
        if (ver == 3) {
            hr = IDirect3D3_CreateDevice(d33, id, target4, &dev3, NULL);
            if (hr) return hr;
            hr = IDirect3D3_CreateViewport(d33, &vp3, NULL);
            if (hr) return hr;
            IDirect3DDevice3_AddViewport(dev3, vp3);
            hr = IDirect3DViewport3_SetViewport2(vp3, &v);
            if (hr) return hr;
            return IDirect3DDevice3_SetCurrentViewport(dev3, vp3);
        }
        hr = IDirect3D2_CreateDevice(d32, id, target1, &dev2);
        if (hr) return hr;
        hr = IDirect3DDevice2_QueryInterface(dev2, &IID_IDirect3DDevice,
                                             (void **)&dev1);
        if (hr) return hr;
        hr = IDirect3D2_CreateViewport(d32, &vp2, NULL);
        if (hr) return hr;
        IDirect3DDevice2_AddViewport(dev2, vp2);
        hr = IDirect3DViewport2_SetViewport2(vp2, &v);
        if (hr) return hr;
        return IDirect3DDevice2_SetCurrentViewport(dev2, vp2);
    }
}

static void matrices(void)
{
    static const D3DTRANSFORMSTATETYPE which[3] = {
        D3DTRANSFORMSTATE_WORLD, D3DTRANSFORMSTATE_VIEW,
        D3DTRANSFORMSTATE_PROJECTION};
    D3DMATRIX m;
    int i;
    memset(&m, 0, sizeof m);
    m._11 = m._22 = m._33 = m._44 = 1;
    for (i = 0; i < 3; i++) {
        if (ver == 2) IDirect3DDevice2_SetTransform(dev2, which[i], &m);
        else if (ver == 3) IDirect3DDevice3_SetTransform(dev3, which[i], &m);
        else IDirect3DDevice7_SetTransform(dev7, which[i], &m);
    }
}

#define DROP(p, iface) if (p) { iface##_Release(p); p = NULL; }

static void on(int v, int hal, int z)
{
    HRESULT hr;
    ver = v;
    fprintf(out, "\n== IDirect3DDevice%d, %s, %s\n", v, hal ? "HAL" : "RGB",
            z ? "16-bit depth buffer" : "no depth buffer");
    hr = surface(hal, 0);
    if (!hr && z) {
        hr = surface(hal, 1);
        if (!hr) {
            if (v == 2) hr = IDirectDrawSurface_AddAttachedSurface(target1, depth1);
            else if (v == 3) hr = IDirectDrawSurface4_AddAttachedSurface(target4, depth4);
            else hr = IDirectDrawSurface7_AddAttachedSurface(target7, depth7);
        }
    }
    fprintf(out, "surfaces %08lx\n", hr);
    if (!hr) {
        hr = device(hal);
        fprintf(out, "device %08lx\n", hr);
    }
    if (!hr) {
        /* Before anything else touches the clip status. */
        matrices();
        if (v == 7) rs(RS_LIGHTING, FALSE);
        rs(D3DRENDERSTATE_ZENABLE, FALSE);
        rs(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
        set_get();
        /* The rest is the same with a depth buffer, but for its test. */
        if (!z) {
            draws();
            planes();
            process();
            execute();
        }
        depths(hal, z);
        if (!z) {
            points();
            viewport();
            unclipped();
        }
    }
    flush();
    DROP(vp2, IDirect3DViewport2)
    DROP(vp3, IDirect3DViewport3)
    DROP(dev1, IDirect3DDevice)
    DROP(dev2, IDirect3DDevice2)
    DROP(dev3, IDirect3DDevice3)
    DROP(dev7, IDirect3DDevice7)
    DROP(depth1, IDirectDrawSurface)
    DROP(depth4, IDirectDrawSurface4)
    DROP(depth7, IDirectDrawSurface7)
    DROP(target1, IDirectDrawSurface)
    DROP(target4, IDirectDrawSurface4)
    DROP(target7, IDirectDrawSurface7)
}

typedef HRESULT (WINAPI *create_ex)(GUID *, void **, REFIID, IUnknown *);

static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    fprintf(out, "fault %08lx after \"%s\"\n",
            e->ExceptionRecord->ExceptionCode, current);
    flush();
    TerminateProcess(GetCurrentProcess(), 3);
    return EXCEPTION_EXECUTE_HANDLER;
}

static void child(int v, int hal, int z)
{
    HWND w = CreateWindowA("STATIC", "clipstat", WS_POPUP | WS_VISIBLE, 0, 0,
                           640, 480, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HRESULT hr;
    SetUnhandledExceptionFilter(fault);
    if (v == 7) {
        create_ex ex = (create_ex)GetProcAddress(
            GetModuleHandleA("DDRAW.DLL"), "DirectDrawCreateEx");
        hr = ex ? ex(NULL, (void **)&dd7, &IID_IDirectDraw7, NULL) : E_FAIL;
        if (!hr) {
            IDirectDraw7_SetCooperativeLevel(
                dd7, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
            hr = IDirectDraw7_SetDisplayMode(dd7, 640, 480, 16, 0, 0);
        }
        if (!hr)
            hr = IDirectDraw7_QueryInterface(dd7, &IID_IDirect3D7,
                                             (void **)&d37);
    } else {
        hr = DirectDrawCreate(NULL, &dd1, NULL);
        if (!hr) {
            IDirectDraw_SetCooperativeLevel(
                dd1, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
            hr = IDirectDraw_SetDisplayMode(dd1, 640, 480, 16);
        }
        if (!hr && v == 2)
            hr = IDirectDraw_QueryInterface(dd1, &IID_IDirect3D2,
                                            (void **)&d32);
        if (!hr && v == 3) {
            hr = IDirectDraw_QueryInterface(dd1, &IID_IDirectDraw4,
                                            (void **)&dd4);
            if (!hr)
                hr = IDirectDraw4_QueryInterface(dd4, &IID_IDirect3D3,
                                                 (void **)&d33);
        }
    }
    fprintf(out, "\nIDirect3D%d %08lx\n", v, hr);
    if (!hr)
        on(v, hal, z);
    DROP(d37, IDirect3D7)
    DROP(d33, IDirect3D3)
    DROP(d32, IDirect3D2)
    DROP(dd4, IDirectDraw4)
    if (dd7) {
        IDirectDraw7_RestoreDisplayMode(dd7);
        DROP(dd7, IDirectDraw7)
    }
    if (dd1) {
        IDirectDraw_RestoreDisplayMode(dd1);
        DROP(dd1, IDirectDraw)
    }
}

/* Without arguments, this starts itself once for each device, so that a
 * fault in one leaves the others. "clipstat 3 1 0" is one of them. */
int main(int argc, char **argv)
{
    static const int vers[3] = {3, 7, 2};
    char self[MAX_PATH], line[MAX_PATH + 20];
    int i, hal, z;

    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (argc == 4) {
        out = fopen("C:\\PRB\\CLIPSTAT.TXT", "a");
        if (!out)
            return 1;
        child(atoi(argv[1]), atoi(argv[2]), atoi(argv[3]));
        fclose(out);
        return 0;
    }
    out = fopen("C:\\PRB\\CLIPSTAT.TXT", "w");
    if (!out)
        return 1;
    fprintf(out, "clipstat\n");
    fclose(out);
    GetModuleFileNameA(NULL, self, sizeof self);
    for (z = 0; z < (SIDE == 64 ? 2 : 1); z++)
        for (hal = 0; hal < (SIDE == 64 ? 2 : 1); hal++)
            for (i = 0; i < 3; i++) {
                STARTUPINFOA si;
                PROCESS_INFORMATION pi;
                memset(&si, 0, sizeof si);
                si.cb = sizeof si;
                sprintf(line, "%s %d %d %d", self, vers[i], hal, z);
                if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL,
                                    NULL, &si, &pi))
                    continue;
                if (WaitForSingleObject(pi.hProcess, 180000) == WAIT_TIMEOUT)
                    TerminateProcess(pi.hProcess, 4);
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
            }
    out = fopen("C:\\PRB\\CLIPSTAT.TXT", "a");
    if (!out)
        return 1;
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

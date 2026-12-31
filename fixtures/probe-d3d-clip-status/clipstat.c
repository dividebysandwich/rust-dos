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

/* Three vertices to take in place of the shapes'. */
static struct vtx *own;

static void fill(struct vtx *v, int s)
{
    int i;
    if (own) {
        memcpy(v, own, 3 * sizeof *v);
        return;
    }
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

static HRESULT set_viewport(DWORD at, DWORD side)
{
    if (ver == 7) {
        D3DVIEWPORT7 v;
        memset(&v, 0, sizeof v);
        v.dwX = v.dwY = at;
        v.dwWidth = v.dwHeight = side;
        v.dvMaxZ = 1;
        return IDirect3DDevice7_SetViewport(dev7, &v);
    } else {
        D3DVIEWPORT2 v;
        memset(&v, 0, sizeof v);
        v.dwSize = sizeof v;
        v.dwX = v.dwY = at;
        v.dwWidth = v.dwHeight = side;
        v.dvClipX = -1;
        v.dvClipY = 1;
        v.dvClipWidth = v.dvClipHeight = 2;
        v.dvMaxZ = 1;
        return ver == 2 ? IDirect3DViewport2_SetViewport2(vp2, &v)
                        : IDirect3DViewport3_SetViewport2(vp3, &v);
    }
}

/* A viewport that isn't the whole target: 40x40 at (8, 8). */
static void small_viewport(void) { set_viewport(8, 40); }
static void full_viewport(void) { set_viewport(0, SIDE); }

static void viewport(void)
{
    static const int which[] = {IN_, LEFT, XLEFT, XBOTH, XTOP};
    char t[80];
    HRESULT hr = set_viewport(8, 40);
    int k, s;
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

/* A device that ends with buffers left keeps the exclusive mode. */
static void free_vb(void)
{
    if (src3) {
        IDirect3DVertexBuffer_Release(src3);
        IDirect3DVertexBuffer_Release(dst3);
        IDirect3DVertexBuffer_Release(raw3);
    }
    if (src7) {
        IDirect3DVertexBuffer7_Release(src7);
        IDirect3DVertexBuffer7_Release(dst7);
        IDirect3DVertexBuffer7_Release(raw7);
    }
    src3 = dst3 = raw3 = NULL;
    src7 = dst7 = raw7 = NULL;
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
    free_vb();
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

/* Whether `run` leaves the device's clip status as it is (`fresh`). */
static int no_base;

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
    if (!no_base) base(ALL_INTER | ZNOT | 0x40);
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

/* More cases, each list in a process of its own (`more`). */

/* What a device has after one call, before the program sets or reads the
 * clip status. */
/* The lists of `fresh`; the two after them are `more` and `last`. */
#define FRESH 6

static void fresh(int which)
{
    struct code c;
    HRESULT hr = 0;
    if (which == 1) {
        show("fresh, tri left", tri(LEFT, 0));
    } else if (which == 2) {
        show("fresh, tri in", tri(IN_, 0));
    } else if (which == 3) {
        tri(IN_, 0);
        set(2, 0, BIG, -BIG);
        show("fresh, tri in, set flags 2", 0);
    } else if (which == 4 && ver != 2) {
        hr = make_vb();
        load_vb(LEFT, LEFT);
        if (!hr)
            hr = pv(0, D3DVOP_TRANSFORM | D3DVOP_CLIP | D3DVOP_EXTENTS, 3, 0);
        show("fresh, pv left", hr);
    } else if (which == 4) {
        no_base = 1;
        c.n = 0;
        op_pv(&c, 0, 0, 3);
        run("fresh, ex left", &c, 0, LEFT, LEFT, 3, 0, D3DEXECUTE_CLIPPED);
    } else if (which == 5 && ver == 2) {
        no_base = 1;
        tri(IN_, 0);
        c.n = 0;
        op_pv(&c, 0, 0, 3);
        run("fresh, tri in, ex left", &c, 0, LEFT, LEFT, 3, 0,
            D3DEXECUTE_CLIPPED);
    } else if (which == 6 && ver == 2) {
        no_base = 1;
        c.n = 0;
        op_pv(&c, 0, 0, 3);
        op_tri(&c, 0);
        run("fresh, ex xleft, drawn", &c, 0, XLEFT, XLEFT, 3, 0,
            D3DEXECUTE_CLIPPED);
    }
}

static void projection(int perspective)
{
    D3DMATRIX m;
    memset(&m, 0, sizeof m);
    m._11 = m._22 = 1;
    if (perspective) {
        /* 0.5 to 10 before the eye, so w is z. */
        m._33 = 10 / 9.5f;
        m._43 = -5 / 9.5f;
        m._34 = 1;
    } else {
        m._33 = m._44 = 1;
    }
    if (ver == 2)
        IDirect3DDevice2_SetTransform(dev2, D3DTRANSFORMSTATE_PROJECTION, &m);
    else if (ver == 3)
        IDirect3DDevice3_SetTransform(dev3, D3DTRANSFORMSTATE_PROJECTION, &m);
    else
        IDirect3DDevice7_SetTransform(dev7, D3DTRANSFORMSTATE_PROJECTION, &m);
}

static HRESULT strided(int a, int b, WORD *idx, DWORD ni)
{
    struct vtx v[6];
    D3DDRAWPRIMITIVESTRIDEDDATA d;
    HRESULT hr;
    fill(v, a);
    fill(v + 3, b);
    memset(&d, 0, sizeof d);
    d.position.lpvData = &v[0].x;
    d.position.dwStride = sizeof v[0];
    d.diffuse.lpvData = &v[0].color;
    d.diffuse.dwStride = sizeof v[0];
    begin();
    if (ver == 3)
        hr = idx ? IDirect3DDevice3_DrawIndexedPrimitiveStrided(dev3,
                       D3DPT_TRIANGLELIST, FVF_L, &d, 6, idx, ni, 0)
                 : IDirect3DDevice3_DrawPrimitiveStrided(dev3,
                       D3DPT_TRIANGLELIST, FVF_L, &d, 6, 0);
    else
        hr = idx ? IDirect3DDevice7_DrawIndexedPrimitiveStrided(dev7,
                       D3DPT_TRIANGLELIST, FVF_L, &d, 6, idx, ni, 0)
                 : IDirect3DDevice7_DrawPrimitiveStrided(dev7,
                       D3DPT_TRIANGLELIST, FVF_L, &d, 6, 0);
    end();
    return hr;
}

/* The vertices one by one, between Begin and End. */
static HRESULT one_by_one(int a, int b, int indexed)
{
    D3DLVERTEX l[6];
    struct vtx v[6];
    HRESULT hr;
    int i;
    fill(v, a);
    fill(v + 3, b);
    memset(l, 0, sizeof l);
    for (i = 0; i < 6; i++) {
        l[i].x = v[i].x; l[i].y = v[i].y; l[i].z = v[i].z;
        l[i].color = v[i].color;
    }
    begin();
    if (ver == 2) {
        hr = indexed ? IDirect3DDevice2_BeginIndexed(dev2, D3DPT_TRIANGLELIST,
                           D3DVT_LVERTEX, l, 6, 0)
                     : IDirect3DDevice2_Begin(dev2, D3DPT_TRIANGLELIST,
                           D3DVT_LVERTEX, 0);
        for (i = 0; !hr && i < (indexed ? 3 : 6); i++)
            hr = indexed ? IDirect3DDevice2_Index(dev2, (WORD)i)
                         : IDirect3DDevice2_Vertex(dev2, &l[i]);
        if (!hr) hr = IDirect3DDevice2_End(dev2, 0);
    } else {
        hr = indexed ? IDirect3DDevice3_BeginIndexed(dev3, D3DPT_TRIANGLELIST,
                           FVF_L, v, 6, 0)
                     : IDirect3DDevice3_Begin(dev3, D3DPT_TRIANGLELIST,
                           FVF_L, 0);
        for (i = 0; !hr && i < (indexed ? 3 : 6); i++)
            hr = indexed ? IDirect3DDevice3_Index(dev3, (WORD)i)
                         : IDirect3DDevice3_Vertex(dev3, &v[i]);
        if (!hr) hr = IDirect3DDevice3_End(dev3, 0);
    }
    end();
    return hr;
}

/* The source buffer's first or second triangle, of the `n` vertices from
 * the first on. */
static HRESULT draw_src_indexed(WORD first, DWORD n)
{
    WORD idx[3];
    HRESULT hr;
    int i;
    for (i = 0; i < 3; i++) idx[i] = (WORD)(first + i);
    begin();
    if (ver == 3)
        hr = IDirect3DDevice3_DrawIndexedPrimitiveVB(dev3, D3DPT_TRIANGLELIST,
                                                     src3, idx, 3, 0);
    else
        hr = IDirect3DDevice7_DrawIndexedPrimitiveVB(dev7, D3DPT_TRIANGLELIST,
                                                     src7, 0, n, idx, 3, 0);
    end();
    return hr;
}

#define OP_TCE (D3DVOP_TRANSFORM | D3DVOP_CLIP | D3DVOP_EXTENTS)

static void more_buffers(void)
{
    static const int cut[] = {XLEFT, XBOTH, XTOP, XFRONT, XBACK, EDGE, LEFT,
                              IN_};
    static const int in_view[] = {IN_, LEFT, XLEFT, XBOTH, XTOP};
    char t[80];
    HRESULT hr = src3 || src7 ? 0 : make_vb();
    int s, k;
    fprintf(out, "CreateVertexBuffer %08lx\n", hr);
    if (hr) return;
    if (ver == 7) rs(RS_EXTENTS, TRUE);
    for (k = 0; k < 2; k++)
        for (s = 0; s < 8; s++) {
            /* Without D3DVOP_CLIP the driver gets what is in no view. */
            if (k && cut[s] != XLEFT && cut[s] != XTOP && cut[s] != IN_)
                continue;
            load_vb(cut[s], IN_);
            pv(0, k ? D3DVOP_TRANSFORM : D3DVOP_TRANSFORM | D3DVOP_CLIP, 6,
               0);
            base(ALL_INTER);
            hr = draw_vb(0, 3);
            sprintf(t, "vb indexed %s%s", shapes[cut[s]].name,
                    k ? ", no CLIP" : "");
            show(t, hr);
            load_vb(cut[s], cut[s]);
            pv(0, k ? D3DVOP_TRANSFORM : D3DVOP_TRANSFORM | D3DVOP_CLIP, 6,
               0);
            base(ALL_INTER);
            hr = draw_vb(0, 6);
            sprintf(t, "vb %s twice%s", shapes[cut[s]].name,
                    k ? ", no CLIP" : "");
            show(t, hr);
        }
    load_vb(LEFT, IN_);
    base(ALL_INTER);
    show("src vb left+in, uses left", draw_src_indexed(0, 6));
    base(ALL_INTER);
    show("src vb left+in, uses in", draw_src_indexed(3, 6));
    if (ver == 7) {
        base(ALL_INTER);
        show("src vb left+in, range of 3", draw_src_indexed(0, 3));
        rs(RS_EXTENTS, FALSE);
    }
    /* A viewport that isn't the whole target. */
    small_viewport();
    for (s = 0; s < 5; s++) {
        load_vb(in_view[s], in_view[s]);
        base(ALL_INTER);
        hr = pv(0, OP_TCE, 3, 0);
        sprintf(t, "small viewport, pv %s", shapes[in_view[s]].name);
        show(t, hr);
    }
    if (ver == 7) {
        D3DDRAWPRIMITIVESTRIDEDDATA d;
        struct vtx v[3];
        static D3DVALUE p[4] = {1, 0, 0, 0}; /* x >= 0 */
        full_viewport();
        memset(&d, 0, sizeof d);
        d.position.lpvData = &v[0].x;
        d.position.dwStride = sizeof v[0];
        d.diffuse.lpvData = &v[0].color;
        d.diffuse.dwStride = sizeof v[0];
        for (s = 0; s < 3; s++) {
            fill(v, in_view[s]);
            base(ALL_INTER);
            hr = IDirect3DVertexBuffer7_ProcessVerticesStrided(
                dst7, OP_TCE, 0, 3, &d, FVF_L, dev7, 0);
            sprintf(t, "pv strided %s", shapes[in_view[s]].name);
            show(t, hr);
        }
        IDirect3DDevice7_SetClipPlane(dev7, 0, p);
        rs(RS_CLIPPLANEENABLE, 1);
        for (s = 0; s < 3; s++) {
            load_vb(in_view[s], in_view[s]);
            base(ALL_INTER);
            hr = pv(0, OP_TCE, 3, 0);
            sprintf(t, "plane x>=0, pv %s", shapes[in_view[s]].name);
            show(t, hr);
        }
        rs(RS_EXTENTS, TRUE);
        for (s = 0; s < 3; s++) {
            base(ALL_INTER);
            hr = tri(in_view[s], 0);
            sprintf(t, "plane x>=0, EXTENTS on, tri %s",
                    shapes[in_view[s]].name);
            show(t, hr);
        }
        rs(RS_EXTENTS, FALSE);
        rs(RS_CLIPPLANEENABLE, 0);
    }
}

/* Vertices with a w of their own: before, across and behind the eye. */
static void perspective(void)
{
    static const struct { const char *name; float v[3][3]; } sh[] = {
        {"before", {{-1, -1, 2}, {1, -1, 2}, {0, 1, 2}}},
        {"behind", {{-1, -1, -2}, {1, -1, -2}, {0, 1, -2}}},
        {"across", {{-1, -1, -2}, {1, -1, 2}, {0, 1, 2}}},
        {"near", {{-.1f, -.1f, .25f}, {1, -1, 2}, {0, 1, 2}}},
        {"on the eye", {{-1, -1, 0}, {1, -1, 2}, {0, 1, 2}}},
        {"behind left", {{-9, -1, -2}, {-8, -1, -2}, {-8, 1, -2}}},
    };
    static const DWORD ops[] = {
        D3DVOP_TRANSFORM | D3DVOP_CLIP, D3DVOP_TRANSFORM | D3DVOP_EXTENTS,
        OP_TCE};
    static const char *names[] = {"T|CLIP", "T|EXTENTS", "T|CLIP|EXTENTS"};
    char t[80];
    HRESULT hr;
    int s, k, i;
    if (ver != 2 && !src3 && !src7 && make_vb()) return;
    projection(1);
    for (s = 0; s < 6; s++) {
        struct vtx v[3];
        for (i = 0; i < 3; i++) {
            memcpy(&v[i], sh[s].v[i], 12);
            v[i].color = 0xFFFFFFFF;
        }
        if (ver == 7) rs(RS_EXTENTS, TRUE);
        base(ALL_INTER);
        hr = prim(D3DPT_TRIANGLELIST, FVF_L, v, 3, NULL, 0, 0);
        sprintf(t, "w, tri %s", sh[s].name);
        show(t, hr);
        if (ver == 7) rs(RS_EXTENTS, FALSE);
        if (ver == 2) {
            struct code c;
            c.n = 0;
            op_pv(&c, 0, 0, 3);
            own = v;
            sprintf(t, "w, ex %s", sh[s].name);
            run(t, &c, 0, IN_, IN_, 3, 0, D3DEXECUTE_CLIPPED);
            own = NULL;
            continue;
        }
        load_vb(IN_, IN_);
        own = v;
        load_vb(IN_, IN_);
        own = NULL;
        for (k = 0; k < 3; k++) {
            base(ALL_INTER);
            hr = pv(0, ops[k], 3, 0);
            sprintf(t, "w, pv %s %s", sh[s].name, names[k]);
            show(t, hr);
        }
    }
    projection(0);
}

/* The band past the sides within which a device doesn't cut: the first
 * vertex goes farther and farther out at 0.9 of the height, and the
 * corners of a cut are lower. */
static void band(void)
{
    static const float far_out[] = {2, 8, 24, 40, 56, 72, 120, 250, 500, 1000,
                                    2000, 8000, 32000};
    static const char *sides[] = {"left", "right"};
    char t[80];
    HRESULT hr;
    int i, k;
    if (ver == 7) rs(RS_EXTENTS, TRUE);
    for (k = 0; k < 2; k++)
        for (i = 0; i < 13; i++) {
            struct vtx v[3];
            fill(v, IN_);
            v[0].x = k ? far_out[i] : -far_out[i];
            v[0].y = .9f;
            v[1].x = 0;
            v[2].x = k ? -.5f : .5f;
            v[2].y = -.5f;
            base(ALL_INTER);
            hr = prim(D3DPT_TRIANGLELIST, FVF_L, v, 3, NULL, 0, 0);
            sprintf(t, "band, %.0f to the %s", far_out[i], sides[k]);
            show(t, hr);
        }
    if (ver == 7) rs(RS_EXTENTS, FALSE);
}

static void guard_caps(void)
{
    static D3DDEVICEDESC7 d7;
    static D3DDEVICEDESC h, e;
    memset(&h, 0, sizeof h);
    memset(&e, 0, sizeof e);
    h.dwSize = e.dwSize = sizeof h;
    if (ver == 7) {
        IDirect3DDevice7_GetCaps(dev7, &d7);
        h.dvGuardBandLeft = d7.dvGuardBandLeft;
        h.dvGuardBandTop = d7.dvGuardBandTop;
        h.dvGuardBandRight = d7.dvGuardBandRight;
        h.dvGuardBandBottom = d7.dvGuardBandBottom;
    } else if (ver == 3) {
        IDirect3DDevice3_GetCaps(dev3, &h, &e);
    } else {
        IDirect3DDevice2_GetCaps(dev2, &h, &e);
    }
    fprintf(out, "guard band: card %.0f %.0f %.0f %.0f, emulation %.0f %.0f"
            " %.0f %.0f\n", h.dvGuardBandLeft, h.dvGuardBandTop,
            h.dvGuardBandRight, h.dvGuardBandBottom, e.dvGuardBandLeft,
            e.dvGuardBandTop, e.dvGuardBandRight, e.dvGuardBandBottom);
}

/* How many pixels of the target a triangle draws, after a fill. */
static void pixels_of(const char *what, int s, DWORD flags, int rhw)
{
    DDBLTFX fx;
    DDSURFACEDESC d1;
    DDSURFACEDESC2 d2;
    HRESULT hr, l;
    BYTE *at;
    LONG pitch;
    int x, y, n = 0;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    memset(&d1, 0, sizeof d1);
    d1.dwSize = sizeof d1;
    memset(&d2, 0, sizeof d2);
    d2.dwSize = sizeof d2;
    if (ver == 2)
        IDirectDrawSurface_Blt(target1, NULL, NULL, NULL,
                               DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    else if (ver == 3)
        IDirectDrawSurface4_Blt(target4, NULL, NULL, NULL,
                                DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    else
        IDirectDrawSurface7_Blt(target7, NULL, NULL, NULL,
                                DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    hr = rhw ? tri_t(s, flags) : tri(s, flags);
    if (ver == 2)
        l = IDirectDrawSurface_Lock(target1, NULL, &d1, DDLOCK_WAIT, NULL);
    else if (ver == 3)
        l = IDirectDrawSurface4_Lock(target4, NULL, &d2, DDLOCK_WAIT, NULL);
    else
        l = IDirectDrawSurface7_Lock(target7, NULL, &d2, DDLOCK_WAIT, NULL);
    if (!l) {
        at = ver == 2 ? d1.lpSurface : d2.lpSurface;
        pitch = ver == 2 ? d1.lPitch : d2.lPitch;
        for (y = 0; y < SIDE; y++)
            for (x = 0; x < SIDE; x++)
                n += ((WORD *)(at + y * pitch))[x] != 0;
        if (ver == 2) IDirectDrawSurface_Unlock(target1, NULL);
        else if (ver == 3) IDirectDrawSurface4_Unlock(target4, NULL);
        else IDirectDrawSurface7_Unlock(target7, NULL);
    }
    fprintf(out, "pixels, %s, %s %s: draw %08lx lock %08lx, %d\n", what,
            rhw ? "rhw" : "tri", shapes[s].name, hr, l, n);
    flush();
}

static void pixels(const char *what, int s, DWORD flags)
{
    pixels_of(what, s, flags, 0);
}

static void more(void)
{
    static const int which[] = {IN_, LEFT, XLEFT, FRONT, LEFTTOP};
    static const DWORD high[] = {8, 9, 0x10, 0x80000001};
    static WORD first[3] = {0, 1, 2};
    char t[80];
    HRESULT hr;
    int s, k;
    struct code c;

    guard_caps();
    for (k = 0; k < 4; k++) {
        set(3, 0x111111, 1, 2);
        hr = set(high[k], 0xABC, 7, 8);
        sprintf(t, "set flags %lx over 3/111111/1,2", high[k]);
        show(t, hr);
    }
    if (ver == 7) rs(RS_EXTENTS, TRUE);
    if (ver != 2) {
        base(ALL_INTER);
        show("strided left+left", strided(LEFT, LEFT, NULL, 0));
        base(ALL_INTER);
        show("strided left+in", strided(LEFT, IN_, NULL, 0));
        base(ALL_INTER);
        show("strided xleft+xleft", strided(XLEFT, XLEFT, NULL, 0));
        base(ALL_INTER);
        show("strided indexed left, unused in",
             strided(LEFT, IN_, first, 3));
    }
    if (ver != 7) {
        base(ALL_INTER);
        show("Begin left+left", one_by_one(LEFT, LEFT, 0));
        base(ALL_INTER);
        show("Begin xleft+in", one_by_one(XLEFT, IN_, 0));
        base(ALL_INTER);
        show("BeginIndexed left, unused in", one_by_one(LEFT, IN_, 1));
    }
    if (ver == 7) rs(RS_EXTENTS, FALSE);
    band();
    perspective();
    if (ver != 2) {
        more_buffers();
    } else {
        D3DPOINT p;
        D3DLINE l;
        p.wCount = 3;
        p.wFirst = 0;
        l.v1 = 0;
        l.v2 = 1;
        c.n = 0;
        op_pv(&c, 0, 0, 3);
        op(&c, D3DOP_LINE, sizeof l, 1);
        put(&c, &l, sizeof l);
        run("ex xleft, line drawn", &c, 0, XLEFT, XLEFT, 3, 0,
            D3DEXECUTE_CLIPPED);
        c.n = 0;
        op_pv(&c, 0, 0, 3);
        op(&c, D3DOP_POINT, sizeof p, 1);
        put(&c, &p, sizeof p);
        run("ex xleft, points drawn", &c, 0, XLEFT, XLEFT, 3, 0,
            D3DEXECUTE_CLIPPED);
        small_viewport();
        for (k = 0; k < 3; k++)
            for (s = 0; s < 3; s++) {
                c.n = 0;
                op_pv(&c, k, 0, 3);
                sprintf(t, "small viewport, ex %d %s", k,
                        shapes[which[s]].name);
                run(t, &c, k, which[s], which[s], 3, 0, D3DEXECUTE_CLIPPED);
            }
    }
    full_viewport();
    /* The state off, last, as the driver gets what is out of view. */
    pixels("clipped", IN_, 0);
    pixels("clipped", BACK, 0);
    pixels("clipped", XBACK, 0);
    rs(RS_CLIPPING, FALSE);
    pixels("CLIPPING off", IN_, 0);
    pixels("CLIPPING off", BACK, 0);
    pixels("CLIPPING off", XBACK, 0);
    for (k = 0; k < 2; k++)
        for (s = 0; s < 5; s++) {
            base(ALL_INTER);
            hr = k ? tri_t(which[s], 0) : tri(which[s], 0);
            sprintf(t, "CLIPPING off, %s %s", k ? "rhw" : "tri",
                    shapes[which[s]].name);
            show(t, hr);
        }
    if (ver == 2)
        for (s = 0; s < 3; s++) {
            c.n = 0;
            op_pv(&c, 0, 0, 3);
            sprintf(t, "CLIPPING off, ex %s", shapes[which[s]].name);
            run(t, &c, 0, which[s], which[s], 3, 0, D3DEXECUTE_CLIPPED);
        }
    rs(RS_CLIPPING, TRUE);
    pixels("flag DONOTCLIP", BACK, D3DDP_DONOTCLIP);
}

/* Indexed draws whose vertices are all outside, draws with one corner past
 * another side, a user's plane that cuts, one that isn't the first, and
 * whether transformed vertices are drawn at a depth out of range. */
static void last(void)
{
    static const int which[] = {LEFT, RIGHT, TOP, LEFTTOP, FRONT, BACK, IN_};
    static struct vtx left_front[3] = {
        {-3, -.5f, -1, ~0u}, {-2, -.5f, .5f, ~0u}, {-2.5f, .5f, .5f, ~0u}};
    static struct vtx top_plane[3] = {
        {-.5f, 2, .5f, ~0u}, {.5f, 2, .5f, ~0u}, {.4f, 3, .5f, ~0u}};
    static struct vtx across[3] = {
        {-.5f, -.5f, .5f, ~0u}, {.5f, .25f, .5f, ~0u}, {.5f, .5f, .5f, ~0u}};
    static WORD idx[6] = {0, 1, 2, 3, 4, 5};
    char t[80];
    struct vtx v[6];
    HRESULT hr;
    int s, k;
    for (k = 0; k < (ver == 7 ? 2 : 1); k++) {
        if (k) rs(RS_EXTENTS, TRUE);
        for (s = 0; s < 7; s++) {
            fill(v, which[s]);
            base(ALL_INTER);
            hr = prim(D3DPT_TRIANGLELIST, FVF_L, v, 3, idx, 3, 0);
            sprintf(t, "indexed %s%s", shapes[which[s]].name,
                    k ? ", EXTENTS on" : "");
            show(t, hr);
        }
        base(ALL_INTER);
        hr = prim(D3DPT_TRIANGLELIST, FVF_L, left_front, 3, NULL, 0, 0);
        show(k ? "left, one in front, EXTENTS on" : "left, one in front", hr);
        base(ALL_INTER);
        hr = prim(D3DPT_TRIANGLELIST, FVF_L, left_front, 3, idx, 3, 0);
        show(k ? "indexed left, one in front, EXTENTS on"
               : "indexed left, one in front", hr);
    }
    if (ver == 7) rs(RS_EXTENTS, FALSE);
    if (ver != 2) {
        base(ALL_INTER);
        show("strided indexed left+left", strided(LEFT, LEFT, idx, 6));
        if (!make_vb()) {
            load_vb(LEFT, LEFT);
            base(ALL_INTER);
            show("src vb left+left, uses one", draw_src_indexed(0, 6));
        }
    }
    if (ver == 7) {
        static D3DVALUE p[4] = {1, 0, 0, 0}; /* x >= 0 */
        IDirect3DDevice7_SetClipPlane(dev7, 0, p);
        IDirect3DDevice7_SetClipPlane(dev7, 2, p);
        for (k = 1; k <= 4; k += 3) {
            rs(RS_CLIPPLANEENABLE, k);
            rs(RS_EXTENTS, TRUE);
            base(ALL_INTER);
            hr = prim(D3DPT_TRIANGLELIST, FVF_L, across, 3, NULL, 0, 0);
            sprintf(t, "planes %d, one corner past it", k);
            show(t, hr);
            rs(RS_EXTENTS, FALSE);
            base(ALL_INTER);
            hr = prim(D3DPT_TRIANGLELIST, FVF_L, top_plane, 3, NULL, 0, 0);
            sprintf(t, "planes %d, top, one corner past it", k);
            show(t, hr);
            load_vb(LEFT, LEFT);
            base(ALL_INTER);
            hr = pv(0, D3DVOP_TRANSFORM | D3DVOP_CLIP, 3, 0);
            sprintf(t, "planes %d, pv left", k);
            show(t, hr);
        }
        rs(RS_CLIPPLANEENABLE, 0);
    }
    pixels_of("clipped", IN_, 0, 1);
    pixels_of("clipped", BACK, 0, 1);
    rs(RS_CLIPPING, FALSE);
    pixels_of("CLIPPING off", BACK, 0, 1);
    rs(RS_CLIPPING, TRUE);
    pixels_of("flag DONOTCLIP", BACK, D3DDP_DONOTCLIP, 1);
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

static void on(int v, int hal, int z, int list)
{
    HRESULT hr;
    ver = v;
    fprintf(out, "\n== IDirect3DDevice%d, %s, %s", v, hal ? "HAL" : "RGB",
            z ? "16-bit depth buffer" : "no depth buffer");
    if (list) fprintf(out, ", list %d", list);
    fprintf(out, "\n");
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
        if (list) {
            if (list <= FRESH) fresh(list);
            else if (list == FRESH + 1) more();
            else last();
        } else {
            set_get();
        }
        /* The rest is the same with a depth buffer, but for its test. */
        if (!z && !list) {
            draws();
            planes();
            process();
            execute();
        }
        free_vb();
        depths(hal, z);
        if (!z && !list) {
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

static void child(int v, int hal, int z, int list)
{
    HWND w = CreateWindowA("STATIC", "clipstat", WS_POPUP | WS_VISIBLE, 0, 0,
                           640, 480, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HRESULT hr;
    SetUnhandledExceptionFilter(fault);
    SetForegroundWindow(w);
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
        on(v, hal, z, list);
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

/* Run `line` and wait for its end. */
static void start(char *line)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si,
                        &pi))
        return;
    if (WaitForSingleObject(pi.hProcess, 180000) == WAIT_TIMEOUT)
        TerminateProcess(pi.hProcess, 4);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

/* Without arguments, this starts itself once for each device and list of
 * cases, so that a fault in one leaves the others. "clipstat 3 1 0 0" is
 * one of them: the interface, whether the HAL, whether a depth buffer and
 * the list. */
int main(int argc, char **argv)
{
    static const int vers[3] = {3, 7, 2};
    char self[MAX_PATH], line[MAX_PATH + 20];
    int i, hal, z, list;

    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (argc == 5) {
        out = fopen("C:\\PRB\\CLIPSTAT.TXT", "a");
        if (!out)
            return 1;
        child(atoi(argv[1]), atoi(argv[2]), atoi(argv[3]), atoi(argv[4]));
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
                sprintf(line, "%s %d %d %d 0", self, vers[i], hal, z);
                start(line);
            }
    for (list = 1; SIDE == 64 && list <= FRESH + 2; list++)
        for (hal = 0; hal < 2; hal++)
            for (i = 0; i < 3; i++) {
                /* The last two of `fresh` are execute buffers. */
                if (list > 4 && list <= FRESH && vers[i] != 2)
                    continue;
                sprintf(line, "%s %d %d 0 %d", self, vers[i], hal, list);
                start(line);
            }
    out = fopen("C:\\PRB\\CLIPSTAT.TXT", "a");
    if (!out)
        return 1;
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

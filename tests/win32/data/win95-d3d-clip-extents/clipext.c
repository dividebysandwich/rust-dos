/* clipext: what IDirect3DDevice3's GetClipStatus reports as the 2D
 * extents of a triangle drawn on the RGB device, against the pixels the
 * triangle filled (#2889). Each case clears a 64x64 16-bit target in
 * system memory, resets the extents to an empty rectangle, draws one
 * white triangle whose vertices sit off the pixel grid, reads the
 * extents and scans the target for the filled pixels' bounds. The
 * triangles go through the transform (D3DFVF_XYZ | D3DFVF_NORMAL |
 * D3DFVF_TEX1, as The Sims draws) or come transformed (D3DFVF_XYZRHW).
 * Writes C:\CLIPEXT.TXT. */
#define INITGUID
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <ddraw.h>
#include <d3d.h>

#define SIZE 64

static FILE *out;

struct xyz {
    float x, y, z, nx, ny, nz, u, v;
};

struct rhw {
    float x, y, z, rhw;
    DWORD color;
};

static LPDIRECTDRAW4 dd4;
static LPDIRECTDRAWSURFACE4 target;
static LPDIRECT3DDEVICE3 dev;

static void clear(void)
{
    DDBLTFX fx;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0;
    IDirectDrawSurface4_Blt(target, NULL, NULL, NULL,
                            DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

/* The filled pixels' bounds: first and last column and row. */
static void filled(int *x0, int *x1, int *y0, int *y1, int *n)
{
    DDSURFACEDESC2 sd;
    int x, y;
    HRESULT hr;
    *x0 = *y0 = 1000;
    *x1 = *y1 = -1000;
    *n = 0;
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    hr = IDirectDrawSurface4_Lock(target, NULL, &sd, DDLOCK_WAIT, NULL);
    if (hr) {
        fprintf(out, "  Lock %08lx\n", hr);
        return;
    }
    for (y = 0; y < SIZE; y++) {
        WORD *row = (WORD *)((BYTE *)sd.lpSurface + y * sd.lPitch);
        for (x = 0; x < SIZE; x++) {
            if (row[x]) {
                (*n)++;
                if (x < *x0) *x0 = x;
                if (x > *x1) *x1 = x;
                if (y < *y0) *y0 = y;
                if (y > *y1) *y1 = y;
            }
        }
    }
    IDirectDrawSurface4_Unlock(target, NULL);
}

static void reset(void)
{
    D3DCLIPSTATUS cs;
    memset(&cs, 0, sizeof cs);
    cs.dwFlags = D3DCLIPSTATUS_EXTENTS2;
    cs.minx = cs.miny = 1e30f;
    cs.maxx = cs.maxy = -1e30f;
    IDirect3DDevice3_SetClipStatus(dev, &cs);
}

static void report(const char *what, const float *sx, const float *sy,
                   HRESULT hr)
{
    D3DCLIPSTATUS cs;
    HRESULT g;
    int x0, x1, y0, y1, n;
    memset(&cs, 0, sizeof cs);
    cs.dwFlags = D3DCLIPSTATUS_EXTENTS2;
    g = IDirect3DDevice3_GetClipStatus(dev, &cs);
    filled(&x0, &x1, &y0, &y1, &n);
    fprintf(out, "%s v=(%.3f,%.3f)(%.3f,%.3f)(%.3f,%.3f) draw=%08lx get=%08lx"
            " flags=%lx status=%lx ext x=[%.4f,%.4f] y=[%.4f,%.4f]"
            " filled %d x=[%d,%d] y=[%d,%d]\n",
            what, sx[0], sy[0], sx[1], sy[1], sx[2], sy[2], hr, g,
            cs.dwFlags, cs.dwStatus, cs.minx, cs.maxx, cs.miny, cs.maxy,
            n, x0, x1, y0, y1);
}

/* Screen position to the clip space of the viewport below. */
static float cx(float sx) { return sx / (SIZE / 2.0f) - 1.0f; }
static float cy(float sy) { return 1.0f - sy / (SIZE / 2.0f); }

static void draw_xyz(const char *what, const float *sx, const float *sy)
{
    struct xyz v[3];
    HRESULT hr;
    int i;
    memset(v, 0, sizeof v);
    for (i = 0; i < 3; i++) {
        v[i].x = cx(sx[i]);
        v[i].y = cy(sy[i]);
        v[i].z = 0.5f;
        v[i].nz = -1.0f;
    }
    clear();
    reset();
    IDirect3DDevice3_BeginScene(dev);
    hr = IDirect3DDevice3_DrawPrimitive(dev, D3DPT_TRIANGLELIST,
            D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_TEX1, v, 3, 0);
    IDirect3DDevice3_EndScene(dev);
    report(what, sx, sy, hr);
}

static void draw_indexed_xyz(const char *what, const float *sx,
                             const float *sy)
{
    struct xyz v[3];
    WORD idx[3] = {0, 1, 2};
    HRESULT hr;
    int i;
    memset(v, 0, sizeof v);
    for (i = 0; i < 3; i++) {
        v[i].x = cx(sx[i]);
        v[i].y = cy(sy[i]);
        v[i].z = 0.5f;
        v[i].nz = -1.0f;
    }
    clear();
    reset();
    IDirect3DDevice3_BeginScene(dev);
    hr = IDirect3DDevice3_DrawIndexedPrimitive(dev, D3DPT_TRIANGLELIST,
            D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_TEX1, v, 3, idx, 3, 0);
    IDirect3DDevice3_EndScene(dev);
    report(what, sx, sy, hr);
}

static void draw_rhw(const char *what, const float *sx, const float *sy)
{
    struct rhw v[3];
    HRESULT hr;
    int i;
    for (i = 0; i < 3; i++) {
        v[i].x = sx[i];
        v[i].y = sy[i];
        v[i].z = 0.5f;
        v[i].rhw = 1.0f;
        v[i].color = 0xFFFFFFFF;
    }
    clear();
    reset();
    IDirect3DDevice3_BeginScene(dev);
    hr = IDirect3DDevice3_DrawPrimitive(dev, D3DPT_TRIANGLELIST,
            D3DFVF_XYZRHW | D3DFVF_DIFFUSE, v, 3, 0);
    IDirect3DDevice3_EndScene(dev);
    report(what, sx, sy, hr);
}

int main(void)
{
    LPDIRECTDRAW dd = NULL;
    LPDIRECT3D3 d3 = NULL;
    LPDIRECT3DVIEWPORT3 vp = NULL;
    DDSURFACEDESC2 sd;
    D3DVIEWPORT2 view;
    D3DMATRIX m;
    HRESULT hr;
    static const float frac[] = {0.0f, 0.25f, 0.4f, 0.5f, 0.6f, 0.75f};
    int i;

    out = fopen("C:\\CLIPEXT.TXT", "w");
    if (!out)
        return 1;
    hr = DirectDrawCreate(NULL, &dd, NULL);
    fprintf(out, "DirectDrawCreate %08lx\n", hr);
    if (hr)
        goto end;
    IDirectDraw_SetCooperativeLevel(dd, NULL, DDSCL_NORMAL);
    hr = IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    fprintf(out, "IDirectDraw4 %08lx\n", hr);
    if (hr)
        goto end;
    hr = IDirectDraw4_QueryInterface(dd4, &IID_IDirect3D3, (void **)&d3);
    fprintf(out, "IDirect3D3 %08lx\n", hr);
    if (hr)
        goto end;

    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE |
                        DDSCAPS_SYSTEMMEMORY;
    sd.dwWidth = SIZE;
    sd.dwHeight = SIZE;
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0xF800;
    sd.ddpfPixelFormat.dwGBitMask = 0x07E0;
    sd.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = IDirectDraw4_CreateSurface(dd4, &sd, &target, NULL);
    fprintf(out, "CreateSurface %08lx\n", hr);
    if (hr)
        goto end;
    hr = IDirect3D3_CreateDevice(d3, &IID_IDirect3DRGBDevice, target, &dev,
                                 NULL);
    fprintf(out, "CreateDevice(RGB) %08lx\n", hr);
    if (hr)
        goto end;
    hr = IDirect3D3_CreateViewport(d3, &vp, NULL);
    fprintf(out, "CreateViewport %08lx\n", hr);
    if (hr)
        goto end;
    IDirect3DDevice3_AddViewport(dev, vp);
    memset(&view, 0, sizeof view);
    view.dwSize = sizeof view;
    view.dwWidth = SIZE;
    view.dwHeight = SIZE;
    view.dvClipX = -1.0f;
    view.dvClipY = 1.0f;
    view.dvClipWidth = 2.0f;
    view.dvClipHeight = 2.0f;
    view.dvMinZ = 0.0f;
    view.dvMaxZ = 1.0f;
    hr = IDirect3DViewport3_SetViewport2(vp, &view);
    fprintf(out, "SetViewport2 %08lx\n", hr);
    IDirect3DDevice3_SetCurrentViewport(dev, vp);
    memset(&m, 0, sizeof m);
    m._11 = m._22 = m._33 = m._44 = 1.0f;
    IDirect3DDevice3_SetTransform(dev, D3DTRANSFORMSTATE_WORLD, &m);
    IDirect3DDevice3_SetTransform(dev, D3DTRANSFORMSTATE_VIEW, &m);
    IDirect3DDevice3_SetTransform(dev, D3DTRANSFORMSTATE_PROJECTION, &m);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_LIGHTING, FALSE);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_ZENABLE, FALSE);
    IDirect3DDevice3_SetRenderState(dev, D3DRENDERSTATE_CULLMODE,
                                    D3DCULL_NONE);

    for (i = 0; i < (int)(sizeof frac / sizeof frac[0]); i++) {
        float f = frac[i];
        float sx[3] = {10.0f + f, 40.0f + f, 20.0f + f};
        float sy[3] = {10.0f + f, 14.0f + f, 41.0f + f};
        char what[32];
        sprintf(what, "xyz f=%.2f", f);
        draw_xyz(what, sx, sy);
        sprintf(what, "xyz-idx f=%.2f", f);
        draw_indexed_xyz(what, sx, sy);
        sprintf(what, "rhw f=%.2f", f);
        draw_rhw(what, sx, sy);
    }
    /* A thin sliver, as the edge of a Sim's limb. */
    {
        float sx[3] = {30.3f, 31.6f, 30.9f};
        float sy[3] = {5.2f, 5.7f, 50.8f};
        draw_xyz("xyz sliver", sx, sy);
        draw_rhw("rhw sliver", sx, sy);
    }
end:
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}

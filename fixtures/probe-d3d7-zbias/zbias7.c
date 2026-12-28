/* How far ZBIAS moves a fragment on a Direct3D 7 HAL device, in each of
 * its depth formats: the most a flat triangle can be farther than the
 * depth buffer's value and still pass LESSEQUAL, found by halving. It
 * draws into an offscreen surface behind a window that is never shown,
 * and changes no display mode. Results go to the console.
 *
 * zbias7 [SLOPEX SLOPEY [KIND [WHAT]]]: slopes in steps of 24 bits a pixel;
 * KIND 0 a triangle, 1 a line, 2 a point, 3 a triangle's edges, 4 its
 * corners. WHAT 1 also writes Direct3D 9's two depth biases to their numbers,
 * 2 looks at the depth that is written instead of at the test, 3 draws with
 * the bias but without depth writes, 4 draws a filled triangle a second
 * time with the bias, without depth writes and at EQUAL, and looks at that
 * one, 5 draws near the near end of the range and says what is seen (for
 * slopes of 0). All else that has the bias writes depth, and all other
 * tests are LESSEQUAL.
 *
 * i686-w64-mingw32-gcc zbias7.c -o zbias7.exe -lddraw -ldxguid -luser32
 */
#define INITGUID
#define COBJMACROS
#define CINTERFACE
#define DIRECTDRAW_VERSION 0x0700
#define DIRECT3D_VERSION 0x0700
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>
#include <math.h>
#include <stdio.h>

typedef struct { float x, y, z, rhw; DWORD colour; } V;
static double slope, slopey; /* of both triangles, in depth a pixel */
static int kind, what; /* what is drawn with the bias, and how, as the usage has it */
static IDirectDraw7 *dd;
static IDirect3D7 *d3d;
static DDPIXELFORMAT formats[32];
static int count;

static HRESULT CALLBACK format(DDPIXELFORMAT *f, void *p)
{
    (void)p;
    if (count < 32) formats[count++] = *f;
    return D3DENUMRET_OK;
}

static int passes(IDirect3DDevice7 *dev, IDirectDrawSurface7 *target, double base, double z, DWORD bias)
{
    double nearer = z - base;
    if (what == 2) z = base;
    V v[3] = {{0, 0, (float)(z - 8 * slope - 8 * slopey), 1, 0xFF00FF00}, {64, 0, (float)(z + 56 * slope - 8 * slopey), 1, 0xFF00FF00}, {0, 64, (float)(z - 8 * slope + 56 * slopey), 1, 0xFF00FF00}};
    V g[3] = {{0, 0, (float)(base - 8 * slope - 8 * slopey), 1, 0xFFFF0000}, {64, 0, (float)(base + 56 * slope - 8 * slopey), 1, 0xFFFF0000}, {0, 64, (float)(base - 8 * slope + 56 * slopey), 1, 0xFFFF0000}};
    DDSURFACEDESC2 d;
    DWORD px;
    int n;
    IDirect3DDevice7_Clear(dev, 0, NULL, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0, 1.0f, 0);
    IDirect3DDevice7_BeginScene(dev);
    IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZBIAS, 0);
    if (what == 1) {
        /* What the last pass wrote may still count: the first triangle
         * is drawn without it. */
        IDirect3DDevice7_SetRenderState(dev, (D3DRENDERSTATETYPE)175, 0);
        IDirect3DDevice7_SetRenderState(dev, (D3DRENDERSTATETYPE)195, 0);
    }
    IDirect3DDevice7_DrawPrimitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZRHW | D3DFVF_DIFFUSE, g, 3, 0);
    IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZBIAS, bias);
    if (what == 3) IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZWRITEENABLE, FALSE);
    if (what == 1) {
        /* D3DRS_SLOPESCALEDEPTHBIAS -1 and D3DRS_DEPTHBIAS -1/16. */
        IDirect3DDevice7_SetRenderState(dev, (D3DRENDERSTATETYPE)175, 0xBF800000);
        IDirect3DDevice7_SetRenderState(dev, (D3DRENDERSTATETYPE)195, 0xBD800000);
    }
    if (kind == 0)
        IDirect3DDevice7_DrawPrimitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZRHW | D3DFVF_DIFFUSE, v, 3, 0);
    else {
        /* A line, or a triangle's edge or corner, through pixel (8, 8), in the plane of the triangle. */
        V l[3] = {v[0], v[0], v[0]};
        l[0].x = kind == 2 || kind == 4 ? 8.0f : 0.0f; l[0].y = 8; l[0].z = (float)(z + (l[0].x - 8) * slope);
        l[1].x = 63; l[1].y = 8; l[1].z = (float)(z + 55 * slope);
        l[2].x = 20; l[2].y = 60; l[2].z = (float)(z + 12 * slope + 52 * slopey);
        if (kind >= 3) IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_FILLMODE, kind == 3 ? D3DFILL_WIREFRAME : D3DFILL_POINT);
        IDirect3DDevice7_DrawPrimitive(dev, kind == 1 ? D3DPT_LINELIST : kind == 2 ? D3DPT_POINTLIST : D3DPT_TRIANGLELIST, D3DFVF_XYZRHW | D3DFVF_DIFFUSE, l, kind == 1 ? 2 : kind == 2 ? 1 : 3, 0);
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_FILLMODE, D3DFILL_SOLID);
    }
    if (what == 4) {
        /* The triangle again, over its own depths. */
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZWRITEENABLE, FALSE);
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZFUNC, D3DCMP_EQUAL);
        for (n = 0; n < 3; n++) v[n].colour = 0xFF0000FF;
        IDirect3DDevice7_DrawPrimitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZRHW | D3DFVF_DIFFUSE, v, 3, 0);
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZFUNC, D3DCMP_LESSEQUAL);
    }
    IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZWRITEENABLE, TRUE);
    if (what == 2) {
        /* Over what was drawn with the bias, whose pixel passed: the
         * plane of the first triangle again, without one. */
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZBIAS, 0);
        for (n = 0; n < 3; n++) { g[n].z = (float)(g[n].z - nearer); g[n].colour = 0xFF0000FF; }
        IDirect3DDevice7_DrawPrimitive(dev, D3DPT_TRIANGLELIST, D3DFVF_XYZRHW | D3DFVF_DIFFUSE, g, 3, 0);
    }
    IDirect3DDevice7_EndScene(dev);
    ZeroMemory(&d, sizeof d);
    d.dwSize = sizeof d;
    if (FAILED(IDirectDrawSurface7_Lock(target, NULL, &d, DDLOCK_WAIT | DDLOCK_READONLY, NULL))) return -1;
    px = *(DWORD *)((BYTE *)d.lpSurface + 8 * d.lPitch + 32) & 0xFFFFFF;
    IDirectDrawSurface7_Unlock(target, NULL);
    if (what == 4) return px == 0x0000FF ? 1 : px == 0xFF0000 ? 0 : -3;
    if (what == 2) return px == 0x00FF00 ? 1 : px == 0x0000FF ? 0 : -2;
    return px == 0x00FF00 ? 1 : px == 0xFF0000 ? 0 : -2;
}

int main(int argc, char **argv)
{
    int only = argc > 1;
    WNDCLASSA c = {0};
    HWND w;
    HRESULT hr;
    DDDEVICEIDENTIFIER2 id;
    int i, b;
    DWORD last = 0;
    static const DWORD biases[] = {0, 1, 2, 3, 4, 8, 15, 16, 17, 32, 0xFFFFFFFF};
    static const double bases[] = {0.25, 0.5, 0.75};
    if (only) slope = atof(argv[1]) / 16777216.0;
    if (argc > 4) what = atoi(argv[4]);
    if (argc > 3) kind = atoi(argv[3]);
    if (argc > 2) slopey = atof(argv[2]) / 16777216.0;
    c.lpfnWndProc = DefWindowProcA;
    c.lpszClassName = "zbias7";
    RegisterClassA(&c);
    w = CreateWindowA("zbias7", "zbias7", WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, NULL, NULL, NULL, NULL);
    hr = DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
    if (FAILED(hr)) return printf("DirectDrawCreateEx %08lX\n", hr), 1;
    IDirectDraw7_SetCooperativeLevel(dd, w, DDSCL_NORMAL);
    IDirectDraw7_GetDeviceIdentifier(dd, &id, 0);
    printf("%s, %s %u.%u.%u.%u\n", id.szDescription, id.szDriver, HIWORD(id.liDriverVersion.HighPart), LOWORD(id.liDriverVersion.HighPart), HIWORD(id.liDriverVersion.LowPart), LOWORD(id.liDriverVersion.LowPart));
    hr = IDirectDraw7_QueryInterface(dd, &IID_IDirect3D7, (void **)&d3d);
    if (FAILED(hr)) return printf("IDirect3D7 %08lX\n", hr), 1;
    hr = IDirect3D7_EnumZBufferFormats(d3d, &IID_IDirect3DHALDevice, format, NULL);
    printf("EnumZBufferFormats %08lX, %d formats\n", hr, count);
    for (i = 0; i < count; i++) {
        IDirectDrawSurface7 *target = NULL, *depth = NULL;
        IDirect3DDevice7 *dev = NULL;
        DDSURFACEDESC2 d;
        D3DVIEWPORT7 vp = {0, 0, 64, 64, 0, 1};
        DWORD bits = formats[i].dwZBufferBitDepth;
        if (only && (bits == last || (bits != 16 && !(formats[i].dwFlags & DDPF_STENCILBUFFER)))) continue;
        last = bits;
        printf("depth %lu bits, z mask %08lX, stencil %lu\n", bits, formats[i].dwZBitMask, (formats[i].dwFlags & DDPF_STENCILBUFFER) ? formats[i].dwStencilBitDepth : 0);
        ZeroMemory(&d, sizeof d);
        d.dwSize = sizeof d;
        d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
        d.dwWidth = d.dwHeight = 64;
        d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_VIDEOMEMORY;
        d.ddpfPixelFormat.dwSize = sizeof(DDPIXELFORMAT);
        d.ddpfPixelFormat.dwFlags = DDPF_RGB;
        d.ddpfPixelFormat.dwRGBBitCount = 32;
        d.ddpfPixelFormat.dwRBitMask = 0xFF0000;
        d.ddpfPixelFormat.dwGBitMask = 0xFF00;
        d.ddpfPixelFormat.dwBBitMask = 0xFF;
        hr = IDirectDraw7_CreateSurface(dd, &d, &target, NULL);
        if (SUCCEEDED(hr)) {
            d.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY;
            d.ddpfPixelFormat = formats[i];
            hr = IDirectDraw7_CreateSurface(dd, &d, &depth, NULL);
        }
        if (SUCCEEDED(hr)) hr = IDirectDrawSurface7_AddAttachedSurface(target, depth);
        if (SUCCEEDED(hr)) hr = IDirect3D7_CreateDevice(d3d, &IID_IDirect3DHALDevice, target, &dev);
        if (FAILED(hr)) { printf("  no device: %08lX\n", hr); continue; }
        IDirect3DDevice7_SetViewport(dev, &vp);
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_LIGHTING, FALSE);
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZENABLE, D3DZB_TRUE);
        IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZFUNC, D3DCMP_LESSEQUAL);
        IDirect3DDevice7_SetTextureStageState(dev, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
        IDirect3DDevice7_SetTextureStageState(dev, 0, D3DTSS_COLORARG1, D3DTA_DIFFUSE);
        if (what == 1) {
            hr = IDirect3DDevice7_SetRenderState(dev, (D3DRENDERSTATETYPE)175, 0);
            printf("  state 175 written: %08lX", hr);
            hr = IDirect3DDevice7_SetRenderState(dev, (D3DRENDERSTATETYPE)195, 0);
            printf(", 195: %08lX\n", hr);
        }
        for (b = 0; b < (int)(sizeof biases / sizeof *biases); b++) {
            int k;
            printf("  ZBIAS %2ld:", biases[b]);
            if (what == 5) {
                /* In front of a surface in the middle of the range. */
                static const int steps[] = {0, 1, 2, 7, 8, 9, 256, 512, 2047, 2048, 2049, 1 << 20};
                for (k = 0; k < (int)(sizeof steps / sizeof *steps); k++)
                    printf(" %d:%s", steps[k], passes(dev, target, 0.5, steps[k] / 16777216.0, biases[b]) == 1 ? "seen" : "no");
                printf("\n");
                continue;
            }
            for (k = 0; k < (int)(sizeof bases / sizeof *bases); k++) {
                double low = -(1 << 20), high = what == 2 ? 1 << 21 : 1 << 22; /* steps of 24 bits */
                int near_ = passes(dev, target, bases[k], bases[k] + low / 16777216.0, biases[b]);
                int far_ = passes(dev, target, bases[k], bases[k] + high / 16777216.0, biases[b]);
                if (near_ != 1 || far_ != 0) { printf("  z %.4g near %d far %d", bases[k], near_, far_); continue; }
                while (high - low > 1) {
                    double mid = floor((low + high) / 2);
                    if (passes(dev, target, bases[k], bases[k] + mid / 16777216.0, biases[b]) == 1) low = mid; else high = mid;
                }
                printf(what == 2 ? "  z %.4g is over what is %.0f/2^24 (%.3f/2^16) nearer" : "  z %.4g passes to %.0f/2^24 (%.3f/2^16)", bases[k], low, low / 256);
            }
            printf("\n");
        }
        IDirect3DDevice7_Release(dev);
    }
    printf("end\n");
    return 0;
}

/* What 3dfx's Direct3D driver writes as the vertices' W with a W buffer,
 * for a log of the emulated card's registers (PLAN-P.md). It's for
 * Windows 98 in the emulator ONLY: it changes the display mode, so it
 * ends at once on any Windows that isn't a 95, 98 or Me, before it makes
 * a window or loads DirectDraw. It's v3w.c with other cases.
 *
 * Full screen at 640x480 and 16 bits, with a 16-bit depth buffer. Each
 * triangle has a colour of its own, the marker: red is its number, green
 * is 128 and blue is 0x5A. The cases, matrices and vertices are in
 * v3p_table.h, which cases_p.py made, as the bits of floats. Only the
 * first W probe's own vertices ("near" and "far") are worked out here,
 * with its code.
 *
 * V3Z.TXT lists every triangle, return code and depth read back, and ends
 * with "end". It asks for no DDSCL_FPUPRESERVE, as most games don't.
 */
#define WIN32_LEAN_AND_MEAN
#define DIRECTDRAW_VERSION 0x0700
#define DIRECT3D_VERSION 0x0700
#define CINTERFACE
#define COBJMACROS
#define INITGUID
#pragma warning(disable : 4201) /* unnamed structs in the headers */
#include <windows.h>
#include <string.h>
#include <ddraw.h>
#include <d3d.h>

typedef struct msvcrt_file FILE;
FILE *__cdecl fopen(const char *, const char *);
int __cdecl fprintf(FILE *, const char *, ...);
int __cdecl fflush(FILE *);
int __cdecl fclose(FILE *);
#pragma function(memset, memcpy)
int _fltused = 1;

#include "v3p_table.h"

#define COUNT(a) (sizeof(a) / sizeof((a)[0]))
#define MOST 80

typedef HRESULT(WINAPI *CREATE)(GUID *, void **, REFIID, IUnknown *);

typedef struct {
    float x, y, z, rhw;
    DWORD colour;
} SCREEN;

static FILE *out;
static IDirectDraw7 *dd;
static IDirect3D7 *d3d;
static IDirectDrawSurface7 *primary, *back, *depth;
static IDirect3DDevice7 *dev;
static DDPIXELFORMAT z16;
static int have_z16, number;

static int ok(const char *what, HRESULT hr)
{
    fprintf(out, "%s: %08lX\n", what, (unsigned long)hr);
    fflush(out);
    return SUCCEEDED(hr);
}

static void guid(const char *what, const GUID *g)
{
    fprintf(out, "%s: %08lX-%04X-%04X-%02X%02X%02X%02X%02X%02X%02X%02X\n", what,
            (unsigned long)g->Data1, g->Data2, g->Data3, g->Data4[0], g->Data4[1], g->Data4[2],
            g->Data4[3], g->Data4[4], g->Data4[5], g->Data4[6], g->Data4[7]);
}

static void words(const char *what, const void *data, int bytes)
{
    const DWORD *p = (const DWORD *)data;
    int i;
    fprintf(out, "%s: %d bytes:", what, bytes);
    for (i = 0; i < bytes / 4; i++)
        fprintf(out, " %08lX", (unsigned long)p[i]);
    fprintf(out, "\n");
}

static HRESULT CALLBACK depth_format(DDPIXELFORMAT *f, void *context)
{
    (void)context;
    fprintf(out, "depth format: flags=%08lX bits=%lu mask=%08lX stencil=%lu\n",
            (unsigned long)f->dwFlags, (unsigned long)f->dwZBufferBitDepth,
            (unsigned long)f->dwZBitMask,
            (unsigned long)((f->dwFlags & DDPF_STENCILBUFFER) ? f->dwStencilBitDepth : 0));
    words("its DDPIXELFORMAT", f, sizeof *f);
    if (f->dwFlags == DDPF_ZBUFFER && f->dwZBufferBitDepth == 16 && !have_z16) {
        z16 = *f;
        have_z16 = 1;
    }
    return D3DENUMRET_OK;
}

static HRESULT CALLBACK texture_format(DDPIXELFORMAT *f, void *context)
{
    (void)context;
    words("texture format", f, sizeof *f);
    return D3DENUMRET_OK;
}

static HRESULT CALLBACK device(char *description, char *name, D3DDEVICEDESC7 *d, void *context)
{
    (void)context;
    fprintf(out, "device: %s (%s) line raster=%08lX triangle raster=%08lX caps=%08lX\n", name,
            description, (unsigned long)d->dpcLineCaps.dwRasterCaps,
            (unsigned long)d->dpcTriCaps.dwRasterCaps, (unsigned long)d->dwDevCaps);
    guid("its GUID", &d->deviceGUID);
    return D3DENUMRET_OK;
}

static int set(const char *what, D3DRENDERSTATETYPE state, DWORD value)
{
    HRESULT hr = IDirect3DDevice7_SetRenderState(dev, state, value);
    if (FAILED(hr))
        fprintf(out, "FAILED %s=%lu: %08lX\n", what, (unsigned long)value, (unsigned long)hr);
    return SUCCEEDED(hr);
}

/* Sets projection number i (-1: none), and reads it back. */
static int projection(int i)
{
    D3DMATRIX m, back_m;
    DWORD *to = (DWORD *)&m, *from = (DWORD *)&back_m;
    HRESULT set_hr, get_hr;
    int k, same = 1;
    if (i < 0)
        return 1;
    memset(&m, 0, sizeof m);
    memset(&back_m, 0, sizeof back_m);
    /* Row 1 to 4 and column 1 to 4: element 4 * (row - 1) + column - 1. */
    to[0] = to[5] = to[11] = 0x3F800000u;
    to[10] = projections[i][0];
    to[14] = projections[i][1];
    set_hr = IDirect3DDevice7_SetTransform(dev, D3DTRANSFORMSTATE_PROJECTION, &m);
    get_hr = IDirect3DDevice7_GetTransform(dev, D3DTRANSFORMSTATE_PROJECTION, &back_m);
    for (k = 0; k < 16; k++)
        same &= to[k] == from[k];
    fprintf(out, "projection %s set_hr=%08lX get_hr=%08lX same=%d bits=", projection_names[i],
            (unsigned long)set_hr, (unsigned long)get_hr, same);
    for (k = 0; k < 16; k++)
        fprintf(out, "%s%08lX", k ? "," : "", (unsigned long)from[k]);
    fprintf(out, "\n");
    return SUCCEEDED(set_hr) && SUCCEEDED(get_hr) && same;
}

/* The first W probe's own lines, v3w.c's projection() and one(): w is 2,
 * 2.5 and 3, or ten times that. */
static const double far_plane = 100.0;

static void first_probe(SCREEN *v, int far_away)
{
    double q = far_plane / (far_plane - 1.0);
    int i;
    for (i = 0; i < 3; i++) {
        {
            /* 2, 2.5 and 3, or ten times that. */
            double w = (4 + i) * (far_away ? 5.0 : 0.5);
            v[i].z = (float)(q * (1.0 - 1.0 / w));
            v[i].rhw = (float)(1.0 / w);
        }
    }
}

static int fog_state(int fog)
{
    int good = set("FOGENABLE", D3DRENDERSTATE_FOGENABLE, fog != 0);
    good &= set("FOGTABLEMODE", D3DRENDERSTATE_FOGTABLEMODE,
                fog == 2 ? D3DFOG_LINEAR : D3DFOG_NONE);
    return good;
}

/* Case c's triangle with this ZBIAS. Returns 0 if a call failed. */
static int one(int c, DWORD bias)
{
    static const float offset[3][2] = {{0.0f, 0.0f}, {20.0f, 0.0f}, {0.0f, 20.0f}};
    /* The most that a vertex takes: x, y, z, rhw, diffuse, specular. */
    DWORD data[3][6], back_bias = 0xDEAD, colour, fvf;
    SCREEN old[3];
    HRESULT state, read, drawn;
    int n = number++, kind = cases[c].vertices, i, size, where;
    int left = 16 + (n % 18) * 32, top = 16 + (n / 18) * 32;
    DWORD *to = &data[0][0];
    colour = 0x80000000 | ((DWORD)(n & 255) << 16) | ((DWORD)(128 + n / 256) << 8) | 0x5A;
    memset(old, 0, sizeof old);
    if (kind == NEAR_W || kind == FAR_W)
        first_probe(old, kind == FAR_W);
    fvf = kind == XYZ ? D3DFVF_XYZ : D3DFVF_XYZRHW;
    fvf |= D3DFVF_DIFFUSE | (cases[c].block == 7 ? D3DFVF_SPECULAR : 0);
    size = kind == XYZ ? 4 : cases[c].block == 7 ? 6 : 5;
    fprintf(out, "case %d block=%d name=%s fvf=%08lX v=", n, cases[c].block, cases[c].name,
            (unsigned long)fvf);
    for (i = 0; i < 3; i++) {
        union {
            float f[4];
            DWORD d[4];
        } p;
        p.f[0] = (float)left + offset[i][0];
        p.f[1] = (float)top + offset[i][1];
        if (kind == XYZ) {
            /* w is 4, 5 and 6, which is the view's z. */
            float w = 4.0f + (float)i;
            p.f[0] = (p.f[0] / 320.0f - 1.0f) * w;
            p.f[1] = (1.0f - p.f[1] / 240.0f) * w;
            p.f[2] = w;
            p.d[3] = 0;
        } else if (kind < 0) {
            p.f[2] = old[i].z;
            p.f[3] = old[i].rhw;
        } else {
            p.d[2] = vertices[kind][i][0];
            p.d[3] = vertices[kind][i][1];
        }
        where = i * size;
        to[where] = p.d[0];
        to[where + 1] = p.d[1];
        to[where + 2] = p.d[2];
        if (kind != XYZ)
            to[where + 3] = p.d[3];
        to[where + (kind == XYZ ? 3 : 4)] = colour;
        if (size == 6)
            to[where + 5] = 0x80000000; /* specular: black, with a fog of 128 */
        fprintf(out, "%s%08lX:%08lX:%08lX:%08lX", i ? "," : "", (unsigned long)p.d[0],
                (unsigned long)p.d[1], (unsigned long)p.d[2], (unsigned long)p.d[3]);
    }
    state = IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZBIAS, bias);
    read = IDirect3DDevice7_GetRenderState(dev, D3DRENDERSTATE_ZBIAS, &back_bias);
    drawn = IDirect3DDevice7_DrawPrimitive(dev, D3DPT_TRIANGLELIST, fvf, data, 3, 0);
    fprintf(out,
            " bias=%08lX marker=%06lX set_hr=%08lX get_hr=%08lX read=%08lX draw_hr=%08lX\n",
            (unsigned long)bias, (unsigned long)(colour & 0xFFFFFF), (unsigned long)state,
            (unsigned long)read, (unsigned long)back_bias, (unsigned long)drawn);
    return SUCCEEDED(state) && SUCCEEDED(read) && SUCCEEDED(drawn);
}

/* The stored depth of one pixel in each of the scene's triangles. Nothing
 * is written to the file while the buffer is locked. A failed call here
 * isn't a failed control, so it returns nothing. */
static void depths(int first)
{
    DDSURFACEDESC2 d;
    WORD got[MOST];
    HRESULT locked, unlocked = DD_OK;
    int n;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    locked = IDirectDrawSurface7_Lock(depth, NULL, &d, DDLOCK_READONLY | DDLOCK_WAIT, NULL);
    if (SUCCEEDED(locked)) {
        for (n = first; n < number; n++) {
            int x = 16 + (n % 18) * 32 + 4, y = 16 + (n / 18) * 32 + 4;
            got[n] = ((const WORD *)((const BYTE *)d.lpSurface + y * d.lPitch))[x];
        }
        unlocked = IDirectDrawSurface7_Unlock(depth, NULL);
    }
    fprintf(out, "depth lock: lock_hr=%08lX unlock_hr=%08lX pitch=%ld\n", (unsigned long)locked,
            (unsigned long)unlocked, (long)(SUCCEEDED(locked) ? d.lPitch : 0));
    if (SUCCEEDED(locked))
        for (n = first; n < number; n++)
            fprintf(out, "depth %d value=%04X\n", n, got[n]);
    fflush(out);
}

static int all_cases(void)
{
    int c = 0, good = 1;
    while (c < (int)COUNT(cases)) {
        int block = cases[c].block, first = number;
        fprintf(out, "== block %d\n", block);
        good &= set("ZENABLE", D3DRENDERSTATE_ZENABLE, D3DZB_USEW);
        good &= fog_state(0);
        if (!projection(begin[block]) ||
            !ok("Clear", IDirect3DDevice7_Clear(dev, 0, NULL,
                                                D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xFF000000,
                                                1.0f, 0)) ||
            !ok("BeginScene", IDirect3DDevice7_BeginScene(dev)))
            return 0;
        good &= set("ZWRITEENABLE", D3DRENDERSTATE_ZWRITEENABLE, TRUE);
        good &= set("ALPHABLENDENABLE", D3DRENDERSTATE_ALPHABLENDENABLE, FALSE);
        for (; c < (int)COUNT(cases) && cases[c].block == block; c++) {
            good &= projection(cases[c].set[0]);
            good &= projection(cases[c].set[1]);
            if (block == 7) {
                good &= set("ZENABLE", D3DRENDERSTATE_ZENABLE,
                            cases[c].by_w ? D3DZB_USEW : D3DZB_TRUE);
                good &= fog_state(cases[c].fog);
            }
            good &= one(c, 0);
            good &= one(c, 2);
        }
        good &= ok("EndScene", IDirect3DDevice7_EndScene(dev));
        depths(first);
        good &= ok("Flip", IDirectDrawSurface7_Flip(primary, NULL, DDFLIP_WAIT));
    }
    return good;
}

static int work(HWND window)
{
    HMODULE lib = LoadLibraryA("ddraw.dll");
    CREATE create = lib ? (CREATE)(void *)GetProcAddress(lib, "DirectDrawCreateEx") : NULL;
    DDDEVICEIDENTIFIER2 who;
    DDSURFACEDESC2 d;
    DDSCAPS2 caps;
    DDCAPS hal;
    D3DDEVICEDESC7 desc;
    D3DVIEWPORT7 view;
    int good;
    if (!create) {
        fprintf(out, "FAILED no DirectDrawCreateEx\n");
        return 0;
    }
    if (!ok("DirectDrawCreateEx", create(NULL, (void **)&dd, &IID_IDirectDraw7, NULL)) ||
        !ok("SetCooperativeLevel",
            IDirectDraw7_SetCooperativeLevel(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)) ||
        !ok("SetDisplayMode", IDirectDraw7_SetDisplayMode(dd, 640, 480, 16, 0, 0)))
        return 0;
    memset(&who, 0, sizeof who);
    if (ok("GetDeviceIdentifier", IDirectDraw7_GetDeviceIdentifier(dd, &who, 0))) {
        fprintf(out, "driver=%s description=%s version=%ld.%ld.%ld.%ld vendor=%04lX device=%04lX\n",
                who.szDriver, who.szDescription, (long)HIWORD(who.liDriverVersion.HighPart),
                (long)LOWORD(who.liDriverVersion.HighPart),
                (long)HIWORD(who.liDriverVersion.LowPart),
                (long)LOWORD(who.liDriverVersion.LowPart), (unsigned long)who.dwVendorId,
                (unsigned long)who.dwDeviceId);
        guid("the driver's GUID", &who.guidDeviceIdentifier);
    }
    if (!ok("IDirect3D7", IDirectDraw7_QueryInterface(dd, &IID_IDirect3D7, (void **)&d3d)))
        return 0;
    good = ok("EnumDevices", IDirect3D7_EnumDevices(d3d, device, NULL));
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_3DDEVICE;
    d.dwBackBufferCount = 1;
    if (!ok("the primary surface", IDirectDraw7_CreateSurface(dd, &d, &primary, NULL)))
        return 0;
    memset(&caps, 0, sizeof caps);
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    if (!ok("the back buffer", IDirectDrawSurface7_GetAttachedSurface(primary, &caps, &back)) ||
        !ok("EnumZBufferFormats", IDirect3D7_EnumZBufferFormats(d3d, &IID_IDirect3DHALDevice,
                                                               depth_format, NULL)))
        return 0;
    if (!have_z16) {
        fprintf(out, "FAILED no 16-bit depth format\n");
        return 0;
    }
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = 640;
    d.dwHeight = 480;
    d.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY;
    d.ddpfPixelFormat = z16;
    if (!ok("the depth buffer", IDirectDraw7_CreateSurface(dd, &d, &depth, NULL)) ||
        !ok("AddAttachedSurface", IDirectDrawSurface7_AddAttachedSurface(back, depth)) ||
        !ok("CreateDevice, HAL",
            IDirect3D7_CreateDevice(d3d, &IID_IDirect3DHALDevice, back, &dev)))
        return 0;
    memset(&desc, 0, sizeof desc);
    if (!ok("GetCaps", IDirect3DDevice7_GetCaps(dev, &desc)))
        return 0;
    guid("the device's GUID", &desc.deviceGUID);
    fprintf(out, "line raster=%08lX triangle raster=%08lX ZBIAS=%d WBUFFER=%d caps=%08lX\n",
            (unsigned long)desc.dpcLineCaps.dwRasterCaps,
            (unsigned long)desc.dpcTriCaps.dwRasterCaps,
            (desc.dpcTriCaps.dwRasterCaps & D3DPRASTERCAPS_ZBIAS) != 0,
            (desc.dpcTriCaps.dwRasterCaps & D3DPRASTERCAPS_WBUFFER) != 0,
            (unsigned long)desc.dwDevCaps);
    words("D3DDEVICEDESC7", &desc, sizeof desc);
    memset(&hal, 0, sizeof hal);
    hal.dwSize = sizeof hal;
    good &= ok("DirectDraw's GetCaps, HAL", IDirectDraw7_GetCaps(dd, &hal, NULL));
    words("DDCAPS", &hal, sizeof hal);
    good &= ok("EnumTextureFormats", IDirect3DDevice7_EnumTextureFormats(dev, texture_format, NULL));
    if (!(desc.dpcTriCaps.dwRasterCaps & D3DPRASTERCAPS_WBUFFER)) {
        fprintf(out, "FAILED no WBUFFER\n");
        return 0;
    }
    memset(&view, 0, sizeof view);
    view.dwWidth = 640;
    view.dwHeight = 480;
    view.dvMaxZ = 1.0f;
    if (!ok("SetViewport", IDirect3DDevice7_SetViewport(dev, &view)))
        return 0;
    good &= set("LIGHTING", D3DRENDERSTATE_LIGHTING, FALSE);
    good &= set("CULLMODE", D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    good &= set("DITHERENABLE", D3DRENDERSTATE_DITHERENABLE, FALSE);
    good &= set("SHADEMODE", D3DRENDERSTATE_SHADEMODE, D3DSHADE_GOURAUD);
    good &= set("SPECULARENABLE", D3DRENDERSTATE_SPECULARENABLE, FALSE);
    good &= set("FOGENABLE", D3DRENDERSTATE_FOGENABLE, FALSE);
    good &= set("ZFUNC", D3DRENDERSTATE_ZFUNC, D3DCMP_LESSEQUAL);
    good &= set("SRCBLEND", D3DRENDERSTATE_SRCBLEND, D3DBLEND_SRCALPHA);
    good &= set("DESTBLEND", D3DRENDERSTATE_DESTBLEND, D3DBLEND_INVSRCALPHA);
    good &= set("FOGCOLOR", D3DRENDERSTATE_FOGCOLOR, 0x00808080);
    good &= set("FOGSTART", D3DRENDERSTATE_FOGSTART, 0x3F800000); /* 1.0f */
    good &= set("FOGEND", D3DRENDERSTATE_FOGEND, 0x42C80000);     /* 100.0f */
    good &= all_cases();
    return good;
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static UINT probe(void)
{
    OSVERSIONINFOA os;
    WNDCLASSA wc;
    HWND window;
    int good;
    memset(&os, 0, sizeof os);
    os.dwOSVersionInfoSize = sizeof os;
#pragma warning(suppress : 4996 28159)
    if (!GetVersionExA(&os) || os.dwPlatformId != VER_PLATFORM_WIN32_WINDOWS)
        return 9; /* not the emulated Windows 98: nothing is done */
    out = fopen("C:\\V3Z.TXT", "w");
    if (!out)
        return 2;
    fprintf(out, "Windows %lu.%lu.%lu\n", (unsigned long)os.dwMajorVersion,
            (unsigned long)os.dwMinorVersion, (unsigned long)LOWORD(os.dwBuildNumber));
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "v3z";
    if (!RegisterClassA(&wc) ||
        !(window = CreateWindowExA(WS_EX_TOPMOST, "v3z", "v3z", WS_POPUP | WS_VISIBLE, 0, 0, 640,
                                   480, NULL, NULL, wc.hInstance, NULL))) {
        fprintf(out, "FAILED the window: %lu\n", (unsigned long)GetLastError());
        fclose(out);
        return 3;
    }
    pump();
    good = work(window);
    pump();
    /* So that the card has drawn everything before it's all released. */
    Sleep(2000);
    fprintf(out, "every call worked: %s, cases: %d\n", good ? "yes" : "NO", number);
    if (dev)
        IDirect3DDevice7_Release(dev);
    if (depth)
        IDirectDrawSurface7_Release(depth);
    if (primary)
        IDirectDrawSurface7_Release(primary);
    if (d3d)
        IDirect3D7_Release(d3d);
    if (dd) {
        IDirectDraw7_RestoreDisplayMode(dd);
        IDirectDraw7_SetCooperativeLevel(dd, window, DDSCL_NORMAL);
        IDirectDraw7_Release(dd);
    }
    DestroyWindow(window);
    fprintf(out, "end\n");
    fclose(out);
    return good ? 0 : 1;
}

void __cdecl start(void)
{
    ExitProcess(probe());
}

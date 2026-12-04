/* What a Direct3D 7 HAL device does with ZBIAS, for a log of the emulated
 * card's registers. It's for Windows 98 in the emulator ONLY:
 * it changes the display mode, so it ends at once on any Windows that
 * isn't a 95, 98 or Me, before it makes a window or loads DirectDraw.
 *
 * Full screen at 640x480 and 16 bits, with a 16-bit depth buffer. Each
 * case is one triangle with a colour of its own, the marker: red is the
 * case's number modulo 256, green 128 plus the number divided by 256,
 * blue 0x5A. A perspective projection (near 1, far 100) is set, and the
 * vertices' z and rhw agree with it. A triangle's three vertices have
 * different w. V3Z.TXT lists every case and return code and ends with
 * "end". The rules are in fixtures/probe-voodoo3-zbias/RULES-W.md.
 *
 * It asks for no DDSCL_FPUPRESERVE, as most games don't.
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

static HRESULT CALLBACK depth_format(DDPIXELFORMAT *f, void *context)
{
    (void)context;
    fprintf(out, "depth format: flags=%08lX bits=%lu mask=%08lX stencil=%lu\n",
            (unsigned long)f->dwFlags, (unsigned long)f->dwZBufferBitDepth,
            (unsigned long)f->dwZBitMask,
            (unsigned long)((f->dwFlags & DDPF_STENCILBUFFER) ? f->dwStencilBitDepth : 0));
    if (f->dwFlags == DDPF_ZBUFFER && f->dwZBufferBitDepth == 16 && !have_z16) {
        z16 = *f;
        have_z16 = 1;
    }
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

static const double far_plane = 100.0;

static int projection(void)
{
    D3DMATRIX m, back_m;
    double q = far_plane / (far_plane - 1.0);
    const float *p = (const float *)&back_m;
    int i;
    memset(&m, 0, sizeof m);
    memset(&back_m, 0, sizeof back_m);
    m._11 = m._22 = m._34 = 1.0f;
    m._33 = (float)q;
    m._43 = (float)-q;
    if (!ok("SetTransform, projection",
            IDirect3DDevice7_SetTransform(dev, D3DTRANSFORMSTATE_PROJECTION, &m)) ||
        !ok("GetTransform, projection",
            IDirect3DDevice7_GetTransform(dev, D3DTRANSFORMSTATE_PROJECTION, &back_m)))
        return 0;
    fprintf(out, "projection read back:");
    for (i = 0; i < 16; i++)
        fprintf(out, " %.9g", (double)p[i]);
    for (i = 0; i < 16; i++)
        if (p[i] != ((const float *)&m)[i]) {
            fprintf(out, " DIFFERENT\n");
            return 0;
        }
    fprintf(out, " same\n");
    return 1;
}

/* One triangle. Returns 0 if a call failed. */
static int one(const char *mode, const char *order, int blend, int far_away, DWORD bias)
{
    SCREEN v[3];
    DWORD back_bias = 0xDEAD, colour;
    HRESULT state, read, drawn;
    double q = far_plane / (far_plane - 1.0);
    float x = (float)(16 + (number % 18) * 32), y = (float)(16 + (number / 18) * 32);
    int i, n = number++;
    colour = 0x80000000 | ((DWORD)(n & 255) << 16) | ((DWORD)(128 + n / 256) << 8) | 0x5A;
    for (i = 0; i < 3; i++) {
        v[i].x = x + (i == 1 ? 20.0f : 0.0f);
        v[i].y = y + (i == 2 ? 20.0f : 0.0f);
        {
            /* 2, 2.5 and 3, or ten times that. */
            double w = (4 + i) * (far_away ? 5.0 : 0.5);
            v[i].z = (float)(q * (1.0 - 1.0 / w));
            v[i].rhw = (float)(1.0 / w);
        }
        v[i].colour = colour;
    }
    state = IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZBIAS, bias);
    read = IDirect3DDevice7_GetRenderState(dev, D3DRENDERSTATE_ZBIAS, &back_bias);
    drawn = IDirect3DDevice7_DrawPrimitive(dev, D3DPT_TRIANGLELIST,
                                           D3DFVF_XYZRHW | D3DFVF_DIFFUSE, v, 3, 0);
    fprintf(out,
            "case %d mode=%s order=%s set=%s depth=%s bias=%08lX marker=%06lX "
            "set_hr=%08lX get_hr=%08lX read=%08lX draw_hr=%08lX\n",
            n, mode, order, blend ? "blend" : "opaque", far_away ? "far" : "near",
            (unsigned long)bias, (unsigned long)(colour & 0xFFFFFF), (unsigned long)state,
            (unsigned long)read, (unsigned long)back_bias, (unsigned long)drawn);
    return SUCCEEDED(state) && SUCCEEDED(read) && SUCCEEDED(drawn);
}

static int cases(const char *mode, DWORD zenable, int sets, int depths)
{
    static const DWORD a[] = {0, 1, 2, 16, 17};
    static const DWORD b[] = {17, 0, 16, 2, 1};
    int blend, far_away, i, good = 1;
    fprintf(out, "== mode %s\n", mode);
    if (!set("ZENABLE", D3DRENDERSTATE_ZENABLE, zenable) ||
        !ok("Clear", IDirect3DDevice7_Clear(dev, 0, NULL, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER,
                                            0xFF000000, 1.0f, 0)) ||
        !ok("BeginScene", IDirect3DDevice7_BeginScene(dev)))
        return 0;
    for (blend = 0; blend < sets; blend++) {
        good &= set("ZWRITEENABLE", D3DRENDERSTATE_ZWRITEENABLE, !blend);
        good &= set("ALPHABLENDENABLE", D3DRENDERSTATE_ALPHABLENDENABLE, blend);
        for (far_away = 0; far_away < depths; far_away++) {
            for (i = 0; i < 5; i++)
                good &= one(mode, "A", blend, far_away, a[i]);
            for (i = 0; i < 5; i++)
                good &= one(mode, "B", blend, far_away, b[i]);
        }
    }
    good &= ok("EndScene", IDirect3DDevice7_EndScene(dev));
    good &= ok("Flip", IDirectDrawSurface7_Flip(primary, NULL, DDFLIP_WAIT));
    return good;
}

static int work(HWND window)
{
    HMODULE lib = LoadLibraryA("ddraw.dll");
    CREATE create = lib ? (CREATE)(void *)GetProcAddress(lib, "DirectDrawCreateEx") : NULL;
    DDDEVICEIDENTIFIER2 who;
    DDSURFACEDESC2 d;
    DDSCAPS2 caps;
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
    ok("EnumDevices", IDirect3D7_EnumDevices(d3d, device, NULL));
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
    memset(&view, 0, sizeof view);
    view.dwWidth = 640;
    view.dwHeight = 480;
    view.dvMaxZ = 1.0f;
    good = ok("SetViewport", IDirect3DDevice7_SetViewport(dev, &view));
    /* Without it there's no result. */
    if (!good || !projection())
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
    good &= cases("Z", D3DZB_TRUE, 1, 1);
    if (desc.dpcTriCaps.dwRasterCaps & D3DPRASTERCAPS_WBUFFER)
        good &= cases("W", D3DZB_USEW, 2, 2);
    else
        fprintf(out, "== mode W: NOT AVAILABLE, no WBUFFER\n");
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

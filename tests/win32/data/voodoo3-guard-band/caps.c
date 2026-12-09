#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#define DIRECTDRAW_VERSION 0x0700
#define DIRECT3D_VERSION 0x0700
#include <windows.h>
#include <initguid.h>
#include <ddraw.h>
#include <d3d.h>
#include <stddef.h>
#include <string.h>

typedef struct msvcrt_file FILE;
FILE *__cdecl fopen(const char *, const char *);
int __cdecl fprintf(FILE *, const char *, ...);
int __cdecl fflush(FILE *);
int __cdecl fclose(FILE *);
int _fltused = 1;

typedef HRESULT (WINAPI *CreateDraw)(GUID *, LPDIRECTDRAW *, IUnknown *);
typedef HRESULT (WINAPI *CreateDrawEx)(GUID *, void **, REFIID, IUnknown *);
static FILE *log_file;
static HWND window;

#ifdef BUILTIN_WINDOWS
static const BOOL require_reference = FALSE;
#else
static const BOOL require_reference = TRUE;
#endif

#define LOG(...) do { fprintf(log_file, __VA_ARGS__); fflush(log_file); } while (0)
#define RESULT(label, hr) LOG("%s: %08lx\n", label, (unsigned long)(hr))

static void band(const char *label, float left, float top, float right,
    float bottom, float adjust)
{
    LOG("%s LTRB=%.9g %.9g %.9g %.9g extents_adjust=%.9g\n",
        label, left, top, right, bottom, adjust);
}

#define BAND(c, label) band(label, (c).dvGuardBandLeft, (c).dvGuardBandTop, \
    (c).dvGuardBandRight, (c).dvGuardBandBottom, (c).dvExtentsAdjust)

static const char *device_name(REFGUID id)
{
    if (IsEqualGUID(id, &IID_IDirect3DHALDevice))
        return "HAL";
    if (IsEqualGUID(id, &IID_IDirect3DTnLHalDevice))
        return "TnL HAL";
    if (IsEqualGUID(id, &IID_IDirect3DRGBDevice))
        return "RGB";
    if (IsEqualGUID(id, &IID_IDirect3DRefDevice))
        return "REF";
    return "other";
}

static void desc6(const char *source, const char *kind, const D3DDEVICEDESC *caps)
{
    LOG("%s %s descriptor size=%lu flags=%08lx devcaps=%08lx\n", source,
        kind, caps->dwSize, caps->dwFlags, caps->dwDevCaps);
    if (caps->dwSize >= offsetof(D3DDEVICEDESC, dvExtentsAdjust) + sizeof(float))
        BAND(*caps, kind);
}

static HRESULT WINAPI enum6(GUID *id, char *description, char *name,
    D3DDEVICEDESC *hardware, D3DDEVICEDESC *software, void *ctx)
{
    (void)description;
    (void)name;
    (void)ctx;
    LOG("D3D6 EnumDevices %s\n", device_name(id));
    if (hardware)
        desc6("enum", "hardware", hardware);
    if (software)
        desc6("enum", "software", software);
    return D3DENUMRET_OK;
}

static HRESULT WINAPI enum7(char *description, char *name, D3DDEVICEDESC7 *caps,
    void *ctx)
{
    (void)description;
    (void)name;
    (void)ctx;
    LOG("D3D7 EnumDevices %s devcaps=%08lx\n",
        device_name(&caps->deviceGUID), caps->dwDevCaps);
    BAND(*caps, "enum");
    return D3DENUMRET_OK;
}

static const GUID *const device_ids[] = {
    &IID_IDirect3DHALDevice, &IID_IDirect3DRGBDevice, &IID_IDirect3DRefDevice
};

static void probe6(HMODULE dll)
{
    CreateDraw create = (CreateDraw)GetProcAddress(dll, "DirectDrawCreate");
    IDirectDraw *dd = NULL;
    IDirectDraw4 *dd4 = NULL;
    IDirect3D3 *d3d = NULL;
    DDSURFACEDESC2 desc = {0};
    HRESULT hr = create ? create(NULL, &dd, NULL) : E_NOINTERFACE;
    unsigned i;
    RESULT("D3D6 DirectDrawCreate", hr);
    if (FAILED(hr))
        return;
    hr = IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    RESULT("D3D6 IDirectDraw4", hr);
    if (FAILED(hr))
        goto done;
    hr = IDirectDraw4_SetCooperativeLevel(dd4, window, DDSCL_NORMAL);
    RESULT("D3D6 SetCooperativeLevel", hr);
    if (FAILED(hr))
        goto done;
    hr = IDirectDraw4_QueryInterface(dd4, &IID_IDirect3D3, (void **)&d3d);
    RESULT("D3D6 IDirect3D3", hr);
    if (FAILED(hr))
        goto done;
    RESULT("D3D6 EnumDevices", IDirect3D3_EnumDevices(d3d, enum6, NULL));
    desc.dwSize = sizeof(desc);
    desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc.dwWidth = desc.dwHeight = 64;
    for (i = 0; i < ARRAYSIZE(device_ids); ++i) {
        IDirectDrawSurface4 *surface = NULL;
        IDirect3DDevice3 *device = NULL;
        D3DDEVICEDESC hardware = {0}, software = {0};
        LOG("D3D6 device %s\n", device_name(device_ids[i]));
        desc.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE |
            (i == 0 ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
        hr = IDirectDraw4_CreateSurface(dd4, &desc, &surface, NULL);
        RESULT("CreateSurface", hr);
        if (FAILED(hr))
            continue;
        hr = IDirect3D3_CreateDevice(d3d, device_ids[i], surface, &device, NULL);
        RESULT("CreateDevice", hr);
        if (SUCCEEDED(hr)) {
            hardware.dwSize = sizeof(hardware);
            software.dwSize = sizeof(software);
            hr = IDirect3DDevice3_GetCaps(device, &hardware, &software);
            RESULT("GetCaps", hr);
            if (SUCCEEDED(hr)) {
                desc6("device", "hardware", &hardware);
                desc6("device", "software", &software);
            }
            IDirect3DDevice3_Release(device);
        }
        IDirectDrawSurface4_Release(surface);
    }
done:
    if (d3d)
        IDirect3D3_Release(d3d);
    if (dd4)
        IDirectDraw4_Release(dd4);
    IDirectDraw_Release(dd);
}

static BOOL probe7(HMODULE dll)
{
    CreateDrawEx create = (CreateDrawEx)GetProcAddress(dll, "DirectDrawCreateEx");
    IDirectDraw7 *dd = NULL;
    IDirect3D7 *d3d = NULL;
    DDDEVICEIDENTIFIER2 id = {0};
    DDSURFACEDESC2 desc = {0};
    HRESULT hr = create ? create(NULL, (void **)&dd, &IID_IDirectDraw7, NULL)
        : E_NOINTERFACE;
    BOOL matches = FALSE;
    unsigned i;
    RESULT("D3D7 DirectDrawCreateEx", hr);
    if (FAILED(hr))
        return FALSE;
    hr = IDirectDraw7_GetDeviceIdentifier(dd, &id, 0);
    RESULT("GetDeviceIdentifier", hr);
    if (FAILED(hr))
        goto done;
    LOG("driver=%s description=%s version=%u.%u.%u.%u PCI=%04lx:%04lx "
        "subsys=%08lx rev=%02lx\n", id.szDriver, id.szDescription,
        HIWORD(id.liDriverVersion.HighPart), LOWORD(id.liDriverVersion.HighPart),
        HIWORD(id.liDriverVersion.LowPart), LOWORD(id.liDriverVersion.LowPart),
        id.dwVendorId, id.dwDeviceId, id.dwSubSysId, id.dwRevision);
    matches = id.dwVendorId == 0x121a && id.dwDeviceId == 5 &&
        id.liDriverVersion.HighPart == MAKELONG(12, 4) &&
        id.liDriverVersion.LowPart == MAKELONG(666, 1);
    if (require_reference && !matches)
        goto done;
    hr = IDirectDraw7_SetCooperativeLevel(dd, window, DDSCL_NORMAL);
    RESULT("D3D7 SetCooperativeLevel", hr);
    if (FAILED(hr))
        goto done;
    hr = IDirectDraw7_QueryInterface(dd, &IID_IDirect3D7, (void **)&d3d);
    RESULT("D3D7 IDirect3D7", hr);
    if (FAILED(hr))
        goto done;
    RESULT("D3D7 EnumDevices", IDirect3D7_EnumDevices(d3d, enum7, NULL));
    desc.dwSize = sizeof(desc);
    desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc.dwWidth = desc.dwHeight = 64;
    for (i = 0; i < ARRAYSIZE(device_ids); ++i) {
        IDirectDrawSurface7 *surface = NULL;
        IDirect3DDevice7 *device = NULL;
        D3DDEVICEDESC7 caps = {0};
        LOG("D3D7 device %s\n", device_name(device_ids[i]));
        desc.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE |
            (i == 0 ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
        hr = IDirectDraw7_CreateSurface(dd, &desc, &surface, NULL);
        RESULT("CreateSurface", hr);
        if (FAILED(hr))
            continue;
        hr = IDirect3D7_CreateDevice(d3d, device_ids[i], surface, &device);
        RESULT("CreateDevice", hr);
        if (SUCCEEDED(hr)) {
            hr = IDirect3DDevice7_GetCaps(device, &caps);
            RESULT("GetCaps", hr);
            if (SUCCEEDED(hr)) {
                LOG("reported device=%s\n", device_name(&caps.deviceGUID));
                BAND(caps, "device");
            }
            IDirect3DDevice7_Release(device);
        }
        IDirectDrawSurface7_Release(surface);
    }
done:
    if (d3d)
        IDirect3D7_Release(d3d);
    IDirectDraw7_Release(dd);
    return !require_reference || matches;
}

/* The installed Windows SDK ships Direct3D 7 headers, but no Direct3D 8
 * headers. Only the Direct3D 8 methods and output fields used here are
 * declared, with the original 32-bit ABI. */
typedef struct { FARPROC *vt; } Object8;
typedef Object8 *(WINAPI *Create8)(UINT);
typedef struct { UINT width, height, refresh, format; } Mode8;
typedef struct {
    UINT width, height, format, buffers, multisample, swap;
    HWND window;
    BOOL windowed, auto_depth;
    UINT depth_format, flags, refresh, interval;
} Presentation8;
typedef struct {
    DWORD type, adapter, caps_before_band[27];
    float left, top, right, bottom, adjust;
    DWORD caps_after_band[32];
} Caps8;

static unsigned long file_version(const char *name)
{
    DWORD ignored, size = GetFileVersionInfoSizeA(name, &ignored);
    VS_FIXEDFILEINFO *info;
    UINT length;
    unsigned long low = 0;
    void *buf = HeapAlloc(GetProcessHeap(), 0, size);
    if (size && buf && GetFileVersionInfoA(name, 0, size, buf) &&
        VerQueryValueA(buf, "\\", (void **)&info, &length) && length >= sizeof(*info)) {
        LOG("%s file version=%u.%u.%u.%u\n", name, HIWORD(info->dwFileVersionMS),
            LOWORD(info->dwFileVersionMS), HIWORD(info->dwFileVersionLS),
            LOWORD(info->dwFileVersionLS));
        if (info->dwFileVersionMS == MAKELONG(8, 4))
            low = info->dwFileVersionLS;
    } else {
        LOG("%s version unavailable\n", name);
    }
    if (buf)
        HeapFree(GetProcessHeap(), 0, buf);
    return low;
}

#define METHOD8(o, n, ret, ...) ((ret (WINAPI *)(Object8 *, __VA_ARGS__))(o)->vt[n])
#define RELEASE8(o) ((ULONG (WINAPI *)(Object8 *))(o)->vt[2])(o)

static void desc8(const char *label, const Caps8 *caps)
{
    LOG("reported adapter=%lu type=%lu\n", caps->adapter, caps->type);
    band(label, caps->left, caps->top, caps->right, caps->bottom, caps->adjust);
}

static void probe8(HMODULE dll)
{
    Create8 create = (Create8)GetProcAddress(dll, "Direct3DCreate8");
    Object8 *d3d = create ? create(120) : NULL;
    Mode8 mode;
    unsigned type;
    HRESULT hr;
    typedef HRESULT (WINAPI *GetCaps8)(Object8 *, UINT, UINT, Caps8 *);
    typedef HRESULT (WINAPI *CreateDevice8)(Object8 *, UINT, UINT, HWND, DWORD,
        Presentation8 *, Object8 **);
    if (!d3d) {
        LOG("Direct3DCreate8(120) unavailable\n");
        return;
    }
    hr = METHOD8(d3d, 8, HRESULT, UINT, Mode8 *)(d3d, 0, &mode);
    RESULT("D3D8 GetAdapterDisplayMode", hr);
    if (SUCCEEDED(hr)) {
        LOG("D3D8 mode=%ux%u refresh=%u format=%u\n", mode.width, mode.height,
            mode.refresh, mode.format);
        for (type = 1; type <= 2; ++type) {
            Caps8 caps = {0};
            Object8 *device = NULL;
            Presentation8 pp = {0};
            LOG("D3D8 %s (type=%u)\n", type == 1 ? "HAL" : "REF", type);
            hr = ((GetCaps8)d3d->vt[13])(d3d, 0, type, &caps);
            RESULT("GetDeviceCaps adapter", hr);
            if (SUCCEEDED(hr))
                desc8("adapter", &caps);
            pp.width = pp.height = 64;
            pp.format = mode.format;
            pp.buffers = 1;
            pp.swap = 1; /* D3DSWAPEFFECT_DISCARD */
            pp.window = window;
            pp.windowed = TRUE;
            hr = ((CreateDevice8)d3d->vt[15])(d3d, 0, type, window, 0x20, &pp,
                &device); /* D3DCREATE_SOFTWARE_VERTEXPROCESSING */
            RESULT("CreateDevice", hr);
            if (SUCCEEDED(hr)) {
                memset(&caps, 0, sizeof(caps));
                hr = METHOD8(device, 7, HRESULT, Caps8 *)(device, &caps);
                RESULT("GetDeviceCaps device", hr);
                if (SUCCEEDED(hr))
                    desc8("device", &caps);
                RELEASE8(device);
            }
        }
    }
    RELEASE8(d3d);
}

void start(void)
{
    HMODULE dd, d3d8;
    DEVMODEA mode = {0};
    OSVERSIONINFOA os = {sizeof(os)};
    DWORD version;
    log_file = fopen("C:\\V3CAPS.TXT", "w");
    if (!log_file)
        ExitProcess(1);
#pragma warning(suppress: 4996)
    if (!GetVersionExA(&os))
        goto done;
    LOG("Windows %lu.%lu build %lu (%s)\n", os.dwMajorVersion,
        os.dwMinorVersion, LOWORD(os.dwBuildNumber), os.szCSDVersion);
    file_version("ddraw.dll");
    file_version("d3dim700.dll");
    version = file_version("d3d8.dll");
    if (os.dwPlatformId != VER_PLATFORM_WIN32_WINDOWS || os.dwMajorVersion != 4 ||
        os.dwMinorVersion != 0 || version != 400) {
        LOG("Required Windows 95 and DirectX 8.0-series files missing\n");
        if (require_reference)
            goto done;
    }
    window = CreateWindowExA(0, "Static", "Caps probe", WS_POPUP,
        0, 0, 64, 64, NULL, NULL, GetModuleHandleA(NULL), NULL);
    if (!window)
        goto done;
    mode.dmSize = sizeof(mode);
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    mode.dmBitsPerPel = 16;
    mode.dmPelsWidth = 640;
    mode.dmPelsHeight = 480;
    LOG("640x480x16 display request: %ld\n", ChangeDisplaySettingsA(&mode, CDS_FULLSCREEN));
    dd = LoadLibraryA("ddraw.dll");
    d3d8 = LoadLibraryA("d3d8.dll");
    if (dd && probe7(dd)) {
        probe6(dd);
        if (d3d8)
            probe8(d3d8);
        else
            LOG("D3D8 DLL failed to load: %lu\n", GetLastError());
    } else {
        LOG("Required Voodoo3 and driver not identified\n");
    }
    if (d3d8)
        FreeLibrary(d3d8);
    if (dd)
        FreeLibrary(dd);
    ChangeDisplaySettingsA(NULL, 0);
    DestroyWindow(window);
done:
    LOG("done\n");
    fclose(log_file);
    ExitProcess(0);
}

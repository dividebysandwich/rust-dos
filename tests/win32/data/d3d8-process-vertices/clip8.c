/* Compare drawing an XYZ triangle crossing the eye with drawing its
 * XYZRHW output from Direct3D 8 ProcessVertices. Use a hidden window
 * and read back pixels from the probe's back buffer. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <string.h>

typedef struct msvcrt_file FILE;
FILE *__cdecl fopen(const char *, const char *);
int __cdecl fprintf(FILE *, const char *, ...);
int __cdecl fclose(FILE *);
int _fltused = 1;
#pragma function(memcpy, memset)

static FILE *log_file;
#define printf(...) fprintf(log_file, __VA_ARGS__)
#define puts(s) fprintf(log_file, "%s\n", s)

typedef struct { FARPROC *vt; } Object;
typedef struct { UINT width, height, refresh, format; } Mode;
typedef struct {
    UINT width, height, format, buffers, multisample, swap;
    HWND window;
    BOOL windowed, auto_depth;
    UINT depth_format, flags, refresh, interval;
} Presentation;
typedef struct { int pitch; void *bits; } LockedRect;
typedef struct { DWORD x, y, width, height; float min_z, max_z; } Viewport;
typedef struct { float x, y, z; DWORD diffuse; } XYZ;
typedef struct { float x, y, z, rhw; DWORD diffuse; } XYZRHW;

#define METHOD(o, n, ret, ...) ((ret (WINAPI *)(Object *, __VA_ARGS__))(o)->vt[n])
#define CALL(o, n, signature, ...) METHOD(o, n, HRESULT, signature)(o, __VA_ARGS__)
#define NO_ARGS(o, n, ret) (((ret (WINAPI *)(Object *))(o)->vt[n])(o))
#define TYPES(...) __VA_ARGS__
#define TRY(expr) do { \
    HRESULT hr_ = (expr); \
    if (FAILED(hr_)) { printf("%s: %08lx\n", #expr, (unsigned long)hr_); return 1; } \
} while (0)

static void release(Object *object)
{
    if (object)
        NO_ARGS(object, 2, ULONG);
}

static int probe(void)
{
    HMODULE dll = LoadLibraryA("d3d8.dll");
    typedef Object *(WINAPI *Create8)(UINT);
    Create8 create = dll ? (Create8)GetProcAddress(dll, "Direct3DCreate8") : NULL;
    Object *d3d;
    HWND window = CreateWindowExA(0, "Static", "Clip probe", WS_POPUP,
        0, 0, 64, 64, NULL, NULL, GetModuleHandleA(NULL), NULL);
    Object *dev = NULL, *in = NULL, *out = NULL, *target = NULL;
    Mode mode = {0};
    Presentation pp = {0};
    const DWORD xyz_fvf = 0x42, screen_fvf = 0x44;
    const XYZ triangle[] = {
        {-0.75f, -0.5f, 1.0f, 0xffff0000},
        { 0.75f, -0.5f, 1.0f, 0xffff0000},
        { 0.0f,  -1.0f, -2.0f, 0xffff0000},
        { 2.0f,   0.5f, 1.0f, 0xff00ff00},
        { 0.125f, -0.0625f, 0.125f, 0xff0000ff},
        {-0.5f,   1.0f, 6.0f, 0xffffffff},
        {4000000.0f, 0.0f, 1.0f, 0xff00ffff},
    };
    /* Near=0.25, far=4, and homogeneous W=Z. The back vertex projects
     * above the other two despite lying behind the eye. */
    const float projection[] = {
        1, 0, 0, 0, 0, 1, 0, 0,
        0, 0, 16.f/15.f, 1, 0, 0, -4.f/15.f, 0,
    };
    const POINT samples[] = {{32, 20}, {32, 32}, {32, 44}, {32, 54}, {32, 62}};
    const Viewport viewports[] = {{0, 0, 64, 64, 0.0f, 1.0f},
                                 {8, 4, 48, 48, 0.25f, 0.75f}};
    const DWORD usages[] = {0, 0x20};
    DWORD caps[64] = {0};
    float guard[4];
    BYTE *data;
    UINT process_clip, draw_clip, processed, i, view, usage;

#ifdef TRY_REFERENCE_DEVICE
    {
        DEVMODEA mode16 = {0};
        LONG result;
        mode16.dmSize = sizeof(mode16);
        mode16.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
        mode16.dmBitsPerPel = 16;
        mode16.dmPelsWidth = 640;
        mode16.dmPelsHeight = 480;
        result = ChangeDisplaySettingsA(&mode16, CDS_FULLSCREEN);
        printf("request RGB16: %ld\n", (long)result);
    }
#endif
    d3d = create ? create(120) : NULL; /* DirectX 8.0 SDK version. */
    if (!d3d && create)
        d3d = create(220);
    if (!d3d || !window) {
        puts("Direct3D8 or window unavailable");
        return 1;
    }
    TRY(CALL(d3d, 8, TYPES(UINT, Mode *), 0, &mode));
    {
        HRESULT hr = CALL(d3d, 13, TYPES(UINT, UINT, DWORD *), 0, 1, caps);
        memcpy(guard, caps + 29, sizeof(guard));
        printf("HAL adapter caps: %08lx; guard band LTRB: %.4f %.4f %.4f %.4f\n",
               (unsigned long)hr, guard[0], guard[1], guard[2], guard[3]);
    }
    pp.width = pp.height = 64;
    pp.format = mode.format;
    pp.buffers = 1;
    pp.swap = 1;
    pp.window = window;
    pp.windowed = TRUE;
    pp.flags = 1; /* Lockable back buffer. */
    printf("format=%u\n", mode.format);
#ifdef TRY_REFERENCE_DEVICE
    {
        UINT type;
        for (type = 1; type <= 2; type++) {
            HRESULT hr = CALL(d3d, 15, TYPES(UINT, UINT, HWND, DWORD, Presentation *, Object **),
                0, type, window, 0x20, &pp, &dev);
            printf("create device type=%u: %08lx\n", type, (unsigned long)hr);
            if (SUCCEEDED(hr))
                break;
        }
        if (!dev) {
            puts("no D3D8 HAL or reference device");
            puts("done");
            return 1;
        }
    }
#else
    TRY(CALL(d3d, 15, TYPES(UINT, UINT, HWND, DWORD, Presentation *, Object **),
        0, 1, window, 0x20, &pp, &dev));
#endif
    TRY(CALL(dev, 7, DWORD *, caps));
    memcpy(guard, caps + 29, sizeof(guard));
    printf("guard band LTRB: %.4f %.4f %.4f %.4f\n",
           guard[0], guard[1], guard[2], guard[3]);

    TRY(CALL(dev, 23, TYPES(UINT, DWORD, DWORD, UINT, Object **),
        (UINT)sizeof(triangle), 0, xyz_fvf, 2, &in));
    TRY(CALL(in, 11, TYPES(UINT, UINT, BYTE **, DWORD), 0, 0, &data, 0));
    memcpy(data, triangle, sizeof(triangle));
    TRY(NO_ARGS(in, 12, HRESULT));
    TRY(CALL(dev, 16, TYPES(UINT, UINT, Object **), 0, 0, &target));
    TRY(CALL(dev, 37, TYPES(UINT, const float *), 3, projection));
    TRY(CALL(dev, 50, TYPES(UINT, DWORD), 137, 0)); /* Lighting. */
    TRY(CALL(dev, 50, TYPES(UINT, DWORD), 22, 1)); /* No culling. */
    TRY(CALL(dev, 50, TYPES(UINT, DWORD), 7, 0)); /* No depth test. */

    for (usage = 0; usage < ARRAYSIZE(usages); usage++) {
        HRESULT hr = CALL(dev, 23, TYPES(UINT, DWORD, DWORD, UINT, Object **),
            ARRAYSIZE(triangle) * (UINT)sizeof(XYZRHW), usages[usage], screen_fvf, 2, &out);
        printf("create buffer usage=%lx: %08lx\n",
               (unsigned long)usages[usage], (unsigned long)hr);
        if (FAILED(hr))
            continue;
        for (view = 0; view < ARRAYSIZE(viewports); view++) {
            printf("usage=%lx viewport=%u\n", (unsigned long)usages[usage], view);
            TRY(CALL(dev, 40, const Viewport *, &viewports[view]));
            for (process_clip = 0; process_clip < 2; process_clip++) {
                XYZRHW values[ARRAYSIZE(triangle)];
                TRY(CALL(dev, 50, TYPES(UINT, DWORD), 136, process_clip));
                TRY(CALL(dev, 76, DWORD, xyz_fvf));
                TRY(CALL(dev, 83, TYPES(UINT, Object *, UINT), 0, in, sizeof(XYZ)));
                TRY(CALL(dev, 74, TYPES(UINT, UINT, UINT, Object *, DWORD),
                    0, 0, ARRAYSIZE(triangle), out, 0));
                TRY(CALL(out, 11, TYPES(UINT, UINT, BYTE **, DWORD), 0, 0, &data, 0x10));
                memcpy(values, data, sizeof(values));
                TRY(NO_ARGS(out, 12, HRESULT));
                for (i = 0; i < ARRAYSIZE(values); i++) {
                    const XYZRHW *vertex = &values[i];
                    printf("process clip=%u vertex=%u: (%.4f, %.4f, %.4f, %.4f) color=%08lx\n",
                        process_clip, i, vertex->x, vertex->y, vertex->z, vertex->rhw,
                        (unsigned long)vertex->diffuse);
                }
                for (draw_clip = 0; draw_clip < 2; draw_clip++) {
                    TRY(CALL(dev, 50, TYPES(UINT, DWORD), 136, draw_clip));
                    for (processed = 0; processed < 2; processed++) {
                        LockedRect locked;
                        TRY(CALL(dev, 76, DWORD, processed ? screen_fvf : xyz_fvf));
                        TRY(CALL(dev, 83, TYPES(UINT, Object *, UINT), 0, processed ? out : in,
                            processed ? sizeof(XYZRHW) : sizeof(XYZ)));
                        TRY(CALL(dev, 36, TYPES(DWORD, const RECT *, DWORD, DWORD, float, DWORD),
                            0, NULL, 1, 0, 1.0f, 0));
                        TRY(NO_ARGS(dev, 34, HRESULT));
                        TRY(CALL(dev, 70, TYPES(UINT, UINT, UINT), 4, 0, 1));
                        TRY(NO_ARGS(dev, 35, HRESULT));
                        TRY(CALL(target, 9, TYPES(LockedRect *, const RECT *, DWORD),
                            &locked, NULL, 0x10));
                        printf("draw clip=%u processed=%u:", draw_clip, processed);
                        for (i = 0; i < ARRAYSIZE(samples); i++) {
                            UINT bpp = mode.format == 23 || mode.format == 24 ? 2 : 4;
                            DWORD pixel = 0;
                            BYTE *p = (BYTE *)locked.bits + locked.pitch * samples[i].y
                                + bpp * samples[i].x;
                            memcpy(&pixel, p, bpp);
                            printf(" %08lx", (unsigned long)pixel);
                        }
                        puts("");
                        TRY(NO_ARGS(target, 10, HRESULT));
                    }
                }
            }
        }
        release(out);
        out = NULL;
    }
    release(target);
    release(out);
    release(in);
    release(dev);
    release(d3d);
    DestroyWindow(window);
    puts("done");
    return 0;
}

void start(void)
{
    int status = 1;
    const char *path = GetVersion() & 0x80000000 ? "C:\\CLIP8.TXT" : "CLIP8.TXT";
    log_file = fopen(path, "w");
    if (log_file) {
        status = probe();
        fclose(log_file);
    }
    ExitProcess(status);
}

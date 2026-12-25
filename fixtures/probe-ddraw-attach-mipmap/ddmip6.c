/* DDMIP6.EXE: rules that the other programs have one case of, through
   each version of the interfaces: how often a surface of a complex one
   is referenced and what is left once it is released too often,
   GetFlipStatus of surfaces that don't flip, SetSurfaceDesc of a
   duplicate and of what it was made from, and which formats CreateSurface
   makes in system memory on a desktop of 8 and of 16 bits a pixel.
   Writes C:\PRB\DDMIP6.TXT. */
#define start ddmip_start
#include "ddmip.c"
#undef start

typedef HRESULT(WINAPI *MAKE)(GUID *, IDirectDraw **, IUnknown *);
typedef HRESULT(WINAPI *MAKEEX)(GUID *, void **, REFIID, IUnknown *);
enum { R555 = A4444 + 1, A1555, X888, A8888, DXT1 };

/* `format`, with the formats that it doesn't have. */
static void any_format(DDPIXELFORMAT *f, int fmt)
{
    if (fmt <= A4444) {
        format(f, fmt);
        return;
    }
    zero(f, sizeof *f);
    f->dwSize = sizeof *f;
    if (fmt == DXT1) {
        f->dwFlags = DDPF_FOURCC;
        f->dwFourCC = MAKEFOURCC('D', 'X', 'T', '1');
        return;
    }
    f->dwFlags = DDPF_RGB | (fmt == A1555 || fmt == A8888 ? DDPF_ALPHAPIXELS : 0);
    if (fmt == R555 || fmt == A1555) {
        f->dwRGBBitCount = 16;
        f->dwRBitMask = 0x7C00;
        f->dwGBitMask = 0x03E0;
        f->dwBBitMask = 0x001F;
        f->dwRGBAlphaBitMask = fmt == A1555 ? 0x8000 : 0;
    } else {
        f->dwRGBBitCount = 32;
        f->dwRBitMask = 0xFF0000;
        f->dwGBitMask = 0x00FF00;
        f->dwBBitMask = 0x0000FF;
        f->dwRGBAlphaBitMask = fmt == A8888 ? 0xFF000000 : 0;
    }
}

/* The methods have the same places in every version's vtable, and a
   DDSCAPS2 starts with a DDSCAPS, so the first version's types do. */
static const int versions[] = {1, 2, 4, 7};
static IDirectDraw *dds[4];

static HRESULT create(int v, int w, int h, int f, DWORD caps, DWORD backs, DWORD mips,
                      IDirectDrawSurface **out)
{
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    *out = 0;
    d.dwSize = versions[v] >= 4 ? sizeof(DDSURFACEDESC2) : sizeof(DDSURFACEDESC);
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = caps;
    if (w) {
        d.dwFlags |= DDSD_WIDTH | DDSD_HEIGHT;
        d.dwWidth = w;
        d.dwHeight = h;
    }
    if (f >= 0) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        any_format(&d.ddpfPixelFormat, f);
    }
    if (backs) {
        d.dwFlags |= DDSD_BACKBUFFERCOUNT;
        d.dwBackBufferCount = backs;
    }
    if (mips) {
        d.dwFlags |= DDSD_MIPMAPCOUNT;
        d.dwMipMapCount = mips;
    }
    return IDirectDraw_CreateSurface(dds[v], (DDSURFACEDESC *)&d, out, 0);
}

static IDirectDrawSurface *under(IDirectDrawSurface *a, DWORD caps)
{
    DDSCAPS2 c;
    IDirectDrawSurface *b = 0;
    HRESULT hr;
    zero(&c, sizeof c);
    c.dwCaps = caps;
    hr = IDirectDrawSurface_GetAttachedSurface(a, (DDSCAPS *)&c, &b);
    put("  GetAttachedSurface %08X", hr);
    return SUCCEEDED(hr) ? b : 0;
}

/* The root `a` of a complex surface and the one under it with `caps`. */
static void counts(int v, const char *what, IDirectDrawSurface *a, DWORD caps)
{
    IDirectDrawSurface *b, *c;
    int i;
    put("%s, version %d\r\n", what, versions[v]);
    if (!a)
        return;
    put("  the root: refs %d\r\n", refs(a));
    b = under(a, caps);
    if (!b) {
        put("\r\n");
        goto end;
    }
    put(", refs %d, the root %d\r\n", refs(b), refs(a));
    c = under(a, caps);
    put(", the same %d, refs %d\r\n", b == c, c ? refs(c) : 0);
    put("  released:");
    for (i = 0; i < 2; i++)
        put(" %d", IDirectDrawSurface_Release(b));
    c = under(a, caps);
    if (c)
        put(", the same %d, refs %d, released %d", b == c, refs(c), IDirectDrawSurface_Release(c));
    put("\r\n");
end:
    put("  the root released %d\r\n", IDirectDrawSurface_Release(a));
}

/* As `counts`, with the part released once more than it was got. */
static void too_often(int v, const char *what, IDirectDrawSurface *a, DWORD caps)
{
    IDirectDrawSurface *b, *c;
    int i;
    put("%s, its part released too often, version %d\r\n", what, versions[v]);
    if (!a)
        return;
    b = under(a, caps);
    if (b) {
        put(", released %d", IDirectDrawSurface_Release(b));
        put(" %d", IDirectDrawSurface_Release(b));
    }
    /* Windows' count after the one that gave 0, as AddRef tells it, then
       more releases of the same pointer. */
    if (b) {
        put(", AddRef %d, released", IDirectDrawSurface_AddRef(b));
        for (i = 0; i < 3; i++)
            put(" %d", IDirectDrawSurface_Release(b));
    }
    c = under(a, caps);
    if (c)
        put(", the same %d, refs %d, released %d", b == c, refs(c), IDirectDrawSurface_Release(c));
    put("\r\n  the root released %d\r\n", IDirectDrawSurface_Release(a));
}

static void flip_status(void)
{
    IDirectDrawSurface *a, *b;
    int i;
    static const DWORD kinds[] = {
        DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN,
        DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE,
        DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE | DDSCAPS_MIPMAP,
    };
    put("-- GetFlipStatus of what doesn't flip\r\n");
    for (i = 0; i < 3; i++) {
        create(0, 64, 64, i ? R565 : -1, kinds[i], 0, 0, &a);
        create(0, 32, 32, i ? R565 : -1, kinds[i], 0, 0, &b);
        if (!a || !b)
            continue;
        put("caps %08X: %08X %08X\r\n", kinds[i], IDirectDrawSurface_GetFlipStatus(a, 1),
            IDirectDrawSurface_GetFlipStatus(a, 2));
        if (i == 2) {
            put("with a level %08X:", IDirectDrawSurface_AddAttachedSurface(a, b));
            put(" the top %08X, the level %08X\r\n", IDirectDrawSurface_GetFlipStatus(a, 1),
                IDirectDrawSurface_GetFlipStatus(b, 1));
        }
        IDirectDrawSurface_Release(a);
        IDirectDrawSurface_Release(b);
    }
    create(0, 64, 64, R565, kinds[2] | DDSCAPS_COMPLEX, 0, 2, &a);
    if (a) {
        b = under(a, DDSCAPS_MIPMAP);
        put(", a complex mipmap: %08X, its level %08X\r\n", IDirectDrawSurface_GetFlipStatus(a, 1),
            b ? IDirectDrawSurface_GetFlipStatus(b, 1) : 0);
        if (b)
            IDirectDrawSurface_Release(b);
        IDirectDrawSurface_Release(a);
    }
}

static DWORD memory[64 * 64];

/* SetSurfaceDesc (from version 3 on) of `a`, at half its size. */
static HRESULT set_desc(IDirectDrawSurface *a)
{
    IDirectDrawSurface4 *f;
    DDSURFACEDESC2 d;
    HRESULT hr = IDirectDrawSurface_QueryInterface(a, &IID_IDirectDrawSurface4, (void **)&f);
    if (FAILED(hr))
        return hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_LPSURFACE | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH;
    d.dwWidth = d.dwHeight = 32;
    d.lPitch = 128;
    d.lpSurface = memory;
    hr = IDirectDrawSurface4_SetSurfaceDesc(f, &d, 0);
    IDirectDrawSurface4_Release(f);
    return hr;
}

static void described(void)
{
    IDirectDrawSurface *a, *b;
    int first;
    put("-- SetSurfaceDesc of a duplicate and of its original\r\n");
    for (first = 0; first < 4; first++) {
        create(2, 64, 64, R565, DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE, 0, 0, &a);
        if (!a)
            return;
        put("DuplicateSurface %08X:", IDirectDraw_DuplicateSurface(dds[2], a, &b));
        if (!b)
            return;
        if (first == 0)
            put(" the copy %08X\r\n", set_desc(b));
        if (first == 1)
            put(" the original %08X\r\n", set_desc(a));
        if (first < 2) {
            IDirectDrawSurface_Release(b);
            IDirectDrawSurface_Release(a);
        }
        if (first == 2) {
            IDirectDrawSurface_Release(b);
            put(" the original, the copy gone %08X\r\n", set_desc(a));
            IDirectDrawSurface_Release(a);
        }
        if (first == 3) {
            IDirectDrawSurface_Release(a);
            put(" the copy, the original gone %08X\r\n", set_desc(b));
            IDirectDrawSurface_Release(b);
        }
    }
}

/* CreateSurface in system memory: each kind in each format. */
static void kinds_made(void)
{
    static const DWORD kinds[] = {
        0, DDSCAPS_BACKBUFFER, DDSCAPS_FRONTBUFFER, DDSCAPS_OFFSCREENPLAIN,
        DDSCAPS_OFFSCREENPLAIN | DDSCAPS_BACKBUFFER, DDSCAPS_TEXTURE, DDSCAPS_3DDEVICE,
        DDSCAPS_OWNDC,
    };
    static const int formats[] = {-1, P8, R565, R555, A1555, A4444, X888, A8888, DXT1};
    static const char *names[] = {"none", "P8", "565", "555", "1555", "4444", "888", "8888", "DXT1"};
    int v, k, f;
    put("-- CreateSurface in system memory, %d bits; formats", GetDeviceCaps(GetDC(0), BITSPIXEL));
    for (f = 0; f < 9; f++)
        put(" %s", names[f]);
    put("\r\n");
    for (k = 0; k < 8; k++)
        for (v = 0; v < 4 && dds[v]; v++) {
            put("%08X, version %d:", kinds[k], versions[v]);
            for (f = 0; f < 9; f++) {
                IDirectDrawSurface *a;
                put(" %08X", create(v, 64, 64, formats[f], kinds[k] | DDSCAPS_SYSTEMMEMORY, 0, 0, &a));
                if (a)
                    IDirectDrawSurface_Release(a);
            }
            put("\r\n");
        }
}

/* CreateSurface with DDSCAPS_FRONTBUFFER or DDSCAPS_BACKBUFFER and other
   caps, in either memory and in none that the program names, with the
   desktop's format. */
static void back_kinds(void)
{
    static const DWORD kinds[] = {0, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_TEXTURE, DDSCAPS_3DDEVICE,
                                  DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, DDSCAPS_COMPLEX,
                                  DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE};
    static const DWORD where[] = {DDSCAPS_SYSTEMMEMORY, DDSCAPS_VIDEOMEMORY, 0};
    static const DWORD ends[] = {DDSCAPS_BACKBUFFER, DDSCAPS_FRONTBUFFER,
                                 DDSCAPS_BACKBUFFER | DDSCAPS_FRONTBUFFER};
    int v, i, j, k;
    put("-- CreateSurface as back or front buffer; versions 1 2 4 7\r\n");
    for (i = 0; i < 7; i++)
        for (j = 0; j < 3; j++)
            for (k = 0; k < 3; k++) {
                put("%08X:", kinds[i] | where[j] | ends[k]);
                for (v = 0; v < 4 && dds[v]; v++) {
                    IDirectDrawSurface *a;
                    put(" %08X", create(v, 64, 64, -1, kinds[i] | where[j] | ends[k], 0, 0, &a));
                    if (a) {
                        DDSCAPS c = {0};
                        IDirectDrawSurface_GetCaps(a, &c);
                        put(" (%08X)", c.dwCaps);
                        IDirectDrawSurface_Release(a);
                    }
                }
                put("\r\n");
            }
}

static void parts(int v, DWORD memory_caps)
{
    IDirectDrawSurface *a;
    DWORD mip = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX | memory_caps;
    create(v, 64, 64, R565, mip, 0, 3, &a);
    counts(v, "a complex mipmap", a, DDSCAPS_MIPMAP);
    create(v, 64, 64, R565, mip, 0, 3, &a);
    too_often(v, "a complex mipmap", a, DDSCAPS_MIPMAP);
}

void start(void)
{
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    MAKE make_dd = (MAKE)GetProcAddress(lib, "DirectDrawCreate");
    MAKEEX make_ex = (MAKEEX)GetProcAddress(lib, "DirectDrawCreateEx");
    DWORD prim = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    IDirectDrawSurface *a;
    HWND hwnd;
    int v, bits;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDMIP6.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    hwnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "DDMIP6", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    put("DirectDrawCreate %08X\r\n", make_dd(NULL, &dds[0], NULL));
    IDirectDraw_QueryInterface(dds[0], &IID_IDirectDraw2, (void **)&dds[1]);
    IDirectDraw_QueryInterface(dds[0], &IID_IDirectDraw4, (void **)&dds[2]);
    put("SetCooperativeLevel %08X\r\n", IDirectDraw_SetCooperativeLevel(dds[0], hwnd, DDSCL_NORMAL));
    if (make_ex) {
        put("DirectDrawCreateEx %08X\r\n", make_ex(NULL, (void **)&dds[3], &IID_IDirectDraw7, NULL));
        IDirectDraw_SetCooperativeLevel(dds[3], hwnd, DDSCL_NORMAL);
    }
    flip_status();
    described();
    for (v = 0; v < 4; v++)
        if (dds[v])
            parts(v, DDSCAPS_SYSTEMMEMORY);
    for (v = 0; v < 4; v++) {
        if (!dds[v])
            continue;
        IDirectDraw_SetCooperativeLevel(dds[v], hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        create(v, 0, 0, -1, prim, 2, 0, &a);
        counts(v, "a primary with 2 back buffers", a, DDSCAPS_BACKBUFFER);
        create(v, 0, 0, -1, prim, 2, 0, &a);
        too_often(v, "a primary with 2 back buffers", a, DDSCAPS_BACKBUFFER);
        IDirectDraw_SetCooperativeLevel(dds[v], hwnd, DDSCL_NORMAL);
    }
    for (bits = 8; bits <= 16; bits += 8) {
        DEVMODEA m;
        zero(&m, sizeof m);
        m.dmSize = sizeof m;
        m.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
        m.dmBitsPerPel = bits;
        m.dmPelsWidth = 640;
        m.dmPelsHeight = 480;
        put("ChangeDisplaySettings to %d bits: %d\r\n", bits, ChangeDisplaySettingsA(&m, 0));
        kinds_made();
        if (bits == 16)
            back_kinds();
    }
    put("done\r\n");
    ExitProcess(0);
}

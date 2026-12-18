/* DDMIP7.EXE: what the other programs leave open, with ddmip5.c's render
   target and helpers: SetSurfaceDesc of mipmaps that nothing is attached
   to and of those in a mixed chain, a complex mipmap's own level attached
   to it again, Load of levels that differ in format and in size, of
   formats of less than a byte a pixel, with color keys, out of video
   memory and of managed textures, each attached level of the destination
   drawn alone, an execute buffer's TEXTURELOAD, and IDirect3DDevice7's
   Load from an attached chain. Writes C:\PRB\DDMIP7.TXT. */
#define LOG2 "C:\\PRB\\DDMIP7.TXT"
#define CASES open_cases
#include "ddmip5.c"

static DWORD memory[128 * 128 / 2];

/* SetSurfaceDesc with the program's memory alone, so at the same size. */
static void take_memory(const char *what, IDirectDrawSurface *a)
{
    IDirectDrawSurface3 *b = 0;
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_LPSURFACE;
    d.lpSurface = memory;
    IDirectDrawSurface_QueryInterface(a, &IID_IDirectDrawSurface3, (void **)&b);
    hr = b ? IDirectDrawSurface3_SetSurfaceDesc(b, &d, 0) : E_NOINTERFACE;
    put("  SetSurfaceDesc of %s: %08X\r\n", what, hr);
    if (b)
        IDirectDrawSurface3_Release(b);
}

static IDirectDrawSurface *level_of(IDirectDrawSurface *a)
{
    HRESULT hr;
    return next(a, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
}

/* A lone mipmap of 565, through IDirectDraw (v 0) or IDirectDraw4. */
static IDirectDrawSurface *lone(int v, int w)
{
    return v ? mip(w, F565, SYS, 0) : make(w, w, R565, MIP, 0);
}

static IDirectDrawSurface *complex(int v, int w, int levels)
{
    return v ? mip(w, F565, SYS, levels) : make(w, w, R565, MIP, levels);
}

static void memory_taken(int v)
{
    int later;
    put("-- SetSurfaceDesc of mipmaps made through IDirectDraw%s\r\n", v ? "4" : "");
    s[0] = lone(v, 64);
    take_memory("one that nothing is attached to", s[0]);
    drop(s, 1);
    for (later = 0; later < 2; later++) {
        s[0] = lone(v, 64);
        s[1] = lone(v, 32);
        attach("64 <- 32", s[0], s[1]);
        detach("32 from 64", s[0], s[1]);
        take_memory(later ? "the level, detached" : "the top, its level detached", s[later]);
        drop(s, 2);
    }
    for (later = 0; later < 2; later++) {
        s[0] = lone(v, 128);
        s[1] = complex(v, 64, 2);
        s[2] = level_of(s[1]);
        attach("lone 128 <- complex 64", s[0], s[1]);
        if (!later) {
            take_memory("the lone one above", s[0]);
            take_memory("the complex one's last level", s[2]);
            take_memory("the complex one", s[1]);
        } else {
            detach("the complex one from it", s[0], s[1]);
            take_memory("the lone one that was above", s[0]);
        }
        drop(s + 2, 1);
        drop(s, 2);
    }
    s[0] = complex(v, 64, 2);
    s[1] = level_of(s[0]);
    s[2] = lone(v, 16);
    attach("complex 64's last level <- lone 16", s[1], s[2]);
    take_memory("the lone one below", s[2]);
    take_memory("the complex one's last level", s[1]);
    take_memory("the complex one", s[0]);
    drop(s + 1, 2);
    drop(s, 1);
}

/* The levels that a complex mipmap has, attached to it again. */
static void own_levels(int v)
{
    put("-- a complex mipmap's own levels, made through IDirectDraw%s\r\n", v ? "4" : "");
    s[0] = complex(v, 64, 3);
    s[1] = level_of(s[0]);
    s[2] = s[1] ? level_of(s[1]) : 0;
    if (s[2]) {
        attach("top <- its level", s[0], s[1]);
        attach("top <- its level's level", s[0], s[2]);
        attach("its level <- top", s[1], s[0]);
        attach("its level <- that one's level", s[1], s[2]);
        detach("its level's level from the top", s[0], s[2]);
        detach("its level from the top", s[0], s[1]);
        attach("top <- its level", s[0], s[1]);
        detach("its level from the top", s[0], s[1]);
        walk(s[0]);
    }
    drop(s + 1, 2);
    drop(s, 1);
}

/* The same calls on the same surfaces through each pair of interfaces:
   does Windows know a link by the surface or by the interface? */
static void by_interface(int v)
{
    static const IID *ids[] = {&IID_IDirectDrawSurface, &IID_IDirectDrawSurface3, &IID_IDirectDrawSurface4};
    static const int names[] = {1, 3, 4};
    IDirectDrawSurface *a[3] = {0}, *b[3] = {0};
    int i, j, k, n;
    for (k = 0; k < 2; k++) {
        put("-- %s, made through IDirectDraw%s\r\n", k ? "lone mipmaps" : "a complex mipmap", v ? "4" : "");
        s[0] = k ? lone(v, 64) : complex(v, 64, 2);
        s[1] = k ? lone(v, 32) : level_of(s[0]);
        for (i = 0; i < 3; i++) {
            IDirectDrawSurface_QueryInterface(s[0], ids[i], (void **)&a[i]);
            IDirectDrawSurface_QueryInterface(s[1], ids[i], (void **)&b[i]);
        }
        for (i = 0; i < 3; i++)
            for (j = 0; j < 3; j++) {
                for (n = 0; n < (k ? 3 : 1); n++) {
                    /* The lone ones are linked through pair n first. */
                    if (k)
                        put("linked as %d, %08X; ", names[n], IDirectDrawSurface_AddAttachedSurface(a[n], b[n]));
                    put("version %d's, the level's %d", names[i], names[j]);
                    put(": attach %08X", IDirectDrawSurface_AddAttachedSurface(a[i], b[j]));
                    put(", detach %08X\r\n", IDirectDrawSurface_DeleteAttachedSurface(a[i], 0, b[j]));
                    if (k)
                        IDirectDrawSurface_DeleteAttachedSurface(a[0], 0, 0);
                }
            }
        drop(a, 3);
        drop(b, 3);
        drop(s + 1, 1);
        drop(s, 1);
    }
}

enum { P4 = FP8 + 1, P1 };
static const char *name_of(int f)
{
    return f == P4 ? "P4" : f == P1 ? "P1" : named[f];
}

/* A mipmap of one level of any format here, with caps2 too. */
static IDirectDrawSurface *one(int f, int w, DWORD caps, DWORD caps2)
{
    static const DWORD m[][5] = {
        {16, 0xF800, 0x7E0, 0x1F, 0},      {16, 0x7C00, 0x3E0, 0x1F, 0},
        {16, 0x7C00, 0x3E0, 0x1F, 0x8000}, {16, 0xF00, 0xF0, 0xF, 0xF000},
        {32, 0xFF0000, 0xFF00, 0xFF, 0},   {32, 0xFF0000, 0xFF00, 0xFF, 0xFF000000},
    };
    IDirectDrawSurface4 *a = 0;
    IDirectDrawSurface *b = 0;
    DDSURFACEDESC2 d;
    DDPIXELFORMAT *p = &d.ddpfPixelFormat;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = d.dwHeight = w;
    d.ddsCaps.dwCaps = caps | DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;
    d.ddsCaps.dwCaps2 = caps2;
    p->dwSize = sizeof *p;
    p->dwFlags = DDPF_RGB;
    if (f >= FP8) {
        p->dwFlags |= f == FP8 ? DDPF_PALETTEINDEXED8 : f == P4 ? DDPF_PALETTEINDEXED4 : DDPF_PALETTEINDEXED1;
        p->dwRGBBitCount = f == FP8 ? 8 : f == P4 ? 4 : 1;
    } else {
        p->dwFlags |= m[f][4] ? DDPF_ALPHAPIXELS : 0;
        p->dwRGBBitCount = m[f][0];
        p->dwRBitMask = m[f][1];
        p->dwGBitMask = m[f][2];
        p->dwBBitMask = m[f][3];
        p->dwRGBAlphaBitMask = m[f][4];
    }
    hr = IDirectDraw4_CreateSurface(dd4, &d, &a, NULL);
    if (FAILED(hr)) {
        put("  CreateSurface %s", name_of(f));
        put(" %dx%d caps %08X", w, w, d.ddsCaps.dwCaps);
        put(" %08X: %08X\r\n", caps2, hr);
        return 0;
    }
    IDirectDrawSurface4_QueryInterface(a, &IID_IDirectDrawSurface, (void **)&b);
    IDirectDrawSurface4_Release(a);
    return b;
}

/* Byte i of row j is i + 5 * j + first, or 0 in all for first < 0. */
static void counting(IDirectDrawSurface *a, int first)
{
    DDSURFACEDESC d;
    DWORD i, j, n;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(a, NULL, &d, DDLOCK_WAIT, NULL);
    if (hr) {
        put("  Lock %08X\r\n", hr);
        return;
    }
    n = d.dwWidth * d.ddpfPixelFormat.dwRGBBitCount / 8;
    for (j = 0; j < d.dwHeight; j++)
        for (i = 0; i < n; i++)
            ((BYTE *)d.lpSurface)[j * d.lPitch + i] = first < 0 ? 0 : (BYTE)(i + 5 * j + first);
    IDirectDrawSurface_Unlock(a, NULL);
}

/* The first bytes of rows 0 and 1, and the middle of the middle row. */
static void read_bytes(const char *what, IDirectDrawSurface *a)
{
    DDSURFACEDESC d;
    DWORD v[4] = {0};
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(a, NULL, &d, DDLOCK_WAIT, NULL);
    if (hr) {
        put("  %s: Lock %08X\r\n", what, hr);
        return;
    }
    v[0] = *(DWORD *)d.lpSurface;
    v[1] = ((DWORD *)d.lpSurface)[1];
    v[2] = *(DWORD *)((BYTE *)d.lpSurface + d.lPitch);
    v[3] = *(DWORD *)((BYTE *)d.lpSurface + d.dwHeight / 2 * d.lPitch + d.lPitch / 2);
    IDirectDrawSurface_Unlock(a, NULL);
    put("  %s: %08X %08X", what, v[0], v[1]);
    put(" %08X %08X\r\n", v[2], v[3]);
}

static HRESULT load2(IDirectDrawSurface *to, IDirectDrawSurface *from)
{
    IDirect3DTexture2 *x = 0, *y = 0;
    HRESULT hr;
    IDirectDrawSurface_QueryInterface(to, &IID_IDirect3DTexture2, (void **)&x);
    IDirectDrawSurface_QueryInterface(from, &IID_IDirect3DTexture2, (void **)&y);
    hr = x && y ? IDirect3DTexture2_Load(x, y) : E_NOINTERFACE;
    if (x)
        IDirect3DTexture2_Release(x);
    if (y)
        IDirect3DTexture2_Release(y);
    return hr;
}

/* Some pixels of the texture `a` drawn one to one at 0, 0. */
static void pixels_drawn(IDirectDrawSurface *a, int w)
{
    static const int at[][2] = {{0, 0}, {1, 0}, {2, 0}, {3, 0}, {4, 0}, {5, 0}, {6, 0}, {7, 0},
                                {0, 1}, {1, 1}, {0, 2}, {0, 3}, {1, 3}, {4, 4}, {7, 7}};
    DDSURFACEDESC d;
    WORD v[15];
    int i;
    for (i = 0; i < 15; i++)
        v[i] = 0xDEAD;
    /* drawn_with's first square is 64 wide: a smaller texture is drawn
       larger, and its pixels read that much further apart. */
    drawn_with(a, 1, D3DFILTER_NEAREST);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    if (!IDirectDrawSurface_Lock(target, NULL, &d, DDLOCK_WAIT, NULL)) {
        for (i = 0; i < 15; i++)
            v[i] = ((WORD *)((BYTE *)d.lpSurface + at[i][1] * (64 / w) * d.lPitch))[at[i][0] * (64 / w)];
        IDirectDrawSurface_Unlock(target, NULL);
    }
    put("  texels");
    for (i = 0; i < 15; i++)
        put(" %04X", v[i]);
    put("\r\n");
}

/* Load of one level of format `f` and size `w` into one of `g` and
   `to_w`, in the memory of `caps`. */
static void one_level(int f, int w, int g, int to_w, DWORD caps, DWORD caps2)
{
    IDirectDrawSurface *a = one(f, w, SYS, 0), *b = one(g, to_w, caps, caps2);
    IDirectDrawPalette *p = greys(1);
    HRESULT hr;
    put("%s %dx%d into ", name_of(f), w, w);
    put("%s %dx%d, caps ", name_of(g), to_w, to_w);
    put("%08X %08X:", caps, caps2);
    if (a && b) {
        counting(a, 0);
        if (caps != VMEM)
            counting(b, -1);
        if (g == FP8)
            IDirectDrawSurface_SetPalette(b, p);
        hr = load2(b, a);
        put(" %08X\r\n", hr);
        if (caps != VMEM)
            read_bytes("the destination", b);
        else if (!hr)
            pixels_drawn(b, to_w);
    } else
        put(" not made\r\n");
    if (a)
        IDirectDrawSurface_Release(a);
    if (b)
        IDirectDrawSurface_Release(b);
    IDirectDrawPalette_Release(p);
}

static void formats_and_sizes(void)
{
    static const int c[][4] = {
        {F565, 64, F565, 32},  {F565, 32, F565, 64},  {F1555, 64, F565, 32}, {F1555, 32, F565, 64},
        {F555, 64, F1555, 32}, {F8888, 64, F565, 32}, {F565, 64, F8888, 32}, {F888, 64, F8888, 32},
        {FP8, 64, F565, 32},   {F565, 64, FP8, 32},   {FP8, 64, FP8, 32},
    };
    int i, j;
    for (j = 0; j < 2; j++) {
        put("-- Load of another size, and of another format too, caps %08X\r\n", j ? VMEM : SYS);
        for (i = 0; i < sizeof c / sizeof c[0]; i++)
            one_level(c[i][0], c[i][1], c[i][2], c[i][3], j ? VMEM : SYS, 0);
    }
}

static void packed_formats(void)
{
    static const int q[][4] = {
        {P4, 64, P4, 64}, {P4, 64, P4, 32}, {P1, 64, P1, 64}, {P1, 64, P4, 64},
        {P4, 64, FP8, 64}, {FP8, 64, P4, 64}, {F565, 64, P4, 64}, {P4, 64, F565, 64},
    };
    int i;
    put("-- Load of formats of less than 8 bits a pixel\r\n");
    for (i = 0; i < sizeof q / sizeof q[0]; i++) {
        put("- %d\r\n", i);
        one_level(q[i][0], q[i][1], q[i][2], q[i][3], SYS, 0);
    }
}

/* Load of two attached levels into two attached ones in video memory, the
   second of another format or size, and each level drawn alone. */
static void lower_levels(void)
{
    static const int c[][6] = {
        /* source's two, destination's two, sizes of the second ones */
        {F565, F565, F565, F565, 32, 32},   {F565, F4444, F565, F565, 32, 32},
        {F565, F1555, F565, F565, 32, 32},  {F565, F8888, F565, F565, 32, 32},
        {F565, F565, F565, F4444, 32, 32},  {F565, F565, F565, F565, 16, 32},
        {F565, F565, F565, F565, 32, 16},   {F565, F565, F565, F565, 64, 32},
        {F565, F4444, F565, F565, 16, 32},
    };
    int i;
    put("-- Load into attached levels in video memory, each drawn alone\r\n");
    for (i = 0; i < sizeof c / sizeof c[0]; i++) {
        s[0] = one(c[i][0], 64, SYS, 0);
        s[1] = one(c[i][1], c[i][4], SYS, 0);
        s[2] = one(c[i][2], 64, VMEM, 0);
        s[3] = one(c[i][3], c[i][5], VMEM, 0);
        put("%s and ", name_of(c[i][0]));
        put("%s %dx%d into ", name_of(c[i][1]), c[i][4], c[i][4]);
        put("%s and ", name_of(c[i][2]));
        put("%s %dx%d\r\n", name_of(c[i][3]), c[i][5], c[i][5]);
        if (s[0] && s[1] && s[2] && s[3]) {
            attach("source", s[0], s[1]);
            attach("destination", s[2], s[3]);
            counting(s[0], 0);
            counting(s[1], 0x40);
            put("  Load %08X\r\n", load2(s[2], s[0]));
            pixels_drawn(s[2], 64);
            pixels_drawn(s[3], c[i][5]);
        }
        drop(s, 4);
    }
}

static void key_of(const char *what, IDirectDrawSurface *a)
{
    DDCOLORKEY k = {0xDEAD, 0xDEAD};
    HRESULT hr = IDirectDrawSurface_GetColorKey(a, DDCKEY_SRCBLT, &k);
    put("  key of %s: %08X", what, hr);
    put(" %08X %08X\r\n", k.dwColorSpaceLowValue, k.dwColorSpaceHighValue);
}

/* Color keys on the levels that `from` and `to` have bits for. */
static void keys(DWORD caps, int g, int from, int to)
{
    int i;
    put("565 into %s, caps %08X", name_of(g), caps);
    put(", keys on levels %d and %d\r\n", from, to);
    s[0] = one(F565, 64, SYS, 0);
    s[1] = one(F565, 32, SYS, 0);
    s[2] = one(g, 64, caps, 0);
    s[3] = one(g, 32, caps, 0);
    if (s[0] && s[1] && s[2] && s[3]) {
        attach("source", s[0], s[1]);
        attach("destination", s[2], s[3]);
        for (i = 0; i < 4; i++)
            if ((from | to << 2) >> i & 1) {
                DDCOLORKEY k;
                k.dwColorSpaceLowValue = k.dwColorSpaceHighValue = 0x100 + i;
                put("  SetColorKey %d %08X\r\n", i, IDirectDrawSurface_SetColorKey(s[i], DDCKEY_SRCBLT, &k));
            }
        put("  Load %08X\r\n", load2(s[2], s[0]));
        key_of("the top", s[2]);
        key_of("the level", s[3]);
    }
    drop(s, 4);
}

static void color_keys(void)
{
    put("-- Load and the source color key\r\n");
    keys(SYS, F565, 1, 0);
    keys(SYS, F565, 2, 0);
    keys(SYS, F565, 3, 0);
    keys(SYS, F565, 0, 3);
    keys(SYS, F1555, 1, 0);
    keys(VMEM, F565, 1, 0);
    keys(VMEM, F565, 2, 0);
    keys(VMEM, F565, 3, 0);
    keys(VMEM, F565, 0, 3);
    keys(VMEM, F1555, 3, 0);
}

static void out_of_video(void)
{
    put("-- Load out of video memory\r\n");
    s[0] = one(F565, 64, SYS, 0);
    s[1] = one(F565, 64, VMEM, 0);
    s[2] = one(F565, 64, VMEM, 0);
    s[3] = one(F565, 64, SYS, 0);
    counting(s[0], 0);
    counting(s[3], -1);
    put("system into video %08X\r\n", load2(s[1], s[0]));
    put("video into video %08X\r\n", load2(s[2], s[1]));
    pixels_drawn(s[2], 64);
    put("video into system %08X\r\n", load2(s[3], s[1]));
    read_bytes("the destination", s[3]);
    drop(s, 4);
}

static void managed(void)
{
    static const int c[][4] = {
        {F565, 64, F565, 64}, {F565, 64, F565, 32}, {F555, 64, F1555, 64}, {F1555, 64, F555, 64},
        {F4444, 64, F565, 64}, {F1555, 64, F565, 64}, {F8888, 64, F565, 64}, {F1555, 64, F565, 32},
        {FP8, 64, F565, 64}, {FP8, 64, FP8, 64},
    };
    DWORD v = DDSCAPS2_TEXTUREMANAGE;
    int i, j;
    put("-- managed textures\r\n");
    for (i = 0; i < sizeof c / sizeof c[0]; i++)
        one_level(c[i][0], c[i][1], c[i][2], c[i][3], 0, v);
    for (i = 0; i < 4; i++) {
        static const char *what[] = {"managed <- managed", "system <- managed", "managed <- system",
                                     "video <- managed"};
        j = i == 1 ? SYS : i == 3 ? VMEM : 0;
        s[0] = one(F565, 64, j, j ? 0 : v);
        s[1] = one(F565, 32, i == 2 ? SYS : 0, i == 2 ? 0 : v);
        if (s[0] && s[1]) {
            attach(what[i], s[0], s[1]);
            say("1", s[0]);
            say("2", s[1]);
            detach(what[i], s[0], s[1]);
        }
        drop(s, 2);
    }
    /* Out of a managed texture. */
    s[0] = one(F565, 64, 0, v);
    s[1] = one(F565, 64, SYS, 0);
    s[2] = one(F565, 64, VMEM, 0);
    if (s[0] && s[1] && s[2]) {
        counting(s[0], 0);
        counting(s[1], -1);
        put("managed into system %08X\r\n", load2(s[1], s[0]));
        read_bytes("the destination", s[1]);
        put("managed into video %08X\r\n", load2(s[2], s[0]));
        pixels_drawn(s[2], 64);
    }
    drop(s, 3);
}

/* D3DOP_TEXTURELOAD from `a` into `b` on the first device interface. */
static void texture_load(const char *what, IDirect3DDevice *d1, IDirect3DDevice2 *d2, IDirect3DViewport *v1,
                         int f, int g, int from, int to, DWORD caps)
{
    struct {
        D3DINSTRUCTION load;
        D3DTEXTURELOAD textures;
        D3DINSTRUCTION end;
    } *code;
    IDirect3DTexture2 *x = 0, *y = 0;
    IDirect3DExecuteBuffer *buffer = 0;
    IDirectDrawPalette *p = greys(1), *p2 = greys(2);
    D3DEXECUTEBUFFERDESC bd;
    D3DEXECUTEDATA data;
    D3DTEXTUREHANDLE hx = 0, hy = 0;
    HRESULT hr, h2;
    put("TEXTURELOAD %s, ", what);
    put("%s into ", name_of(f));
    put("%s, palettes %d %d", name_of(g), from, to);
    put(", caps %08X:", caps);
    s[0] = one(f, 64, SYS, 0);
    s[1] = one(f, 32, SYS, 0);
    s[2] = one(g, 64, caps, 0);
    s[3] = one(g, 32, caps, 0);
    if (!s[0] || !s[1] || !s[2] || !s[3])
        goto end;
    attach("", s[0], s[1]);
    attach("  destination", s[2], s[3]);
    counting(s[0], 0);
    counting(s[1], 0x40);
    if (caps != VMEM) {
        counting(s[2], -1);
        counting(s[3], -1);
    }
    if (from)
        IDirectDrawSurface_SetPalette(s[0], p);
    if (to)
        IDirectDrawSurface_SetPalette(s[2], p2);
    IDirectDrawSurface_QueryInterface(s[0], &IID_IDirect3DTexture2, (void **)&y);
    IDirectDrawSurface_QueryInterface(s[2], &IID_IDirect3DTexture2, (void **)&x);
    hr = IDirect3DTexture2_GetHandle(y, d2, &hy);
    h2 = IDirect3DTexture2_GetHandle(x, d2, &hx);
    put("  GetHandle %08X %08X\r\n", hr, h2);
    zero(&bd, sizeof bd);
    bd.dwSize = sizeof bd;
    bd.dwFlags = D3DDEB_BUFSIZE;
    bd.dwBufferSize = 256;
    hr = IDirect3DDevice_CreateExecuteBuffer(d1, &bd, &buffer, NULL);
    if (!hr) {
        hr = IDirect3DExecuteBuffer_Lock(buffer, &bd);
        code = bd.lpData;
        zero(code, sizeof *code);
        code->load.bOpcode = D3DOP_TEXTURELOAD;
        code->load.bSize = sizeof(D3DTEXTURELOAD);
        code->load.wCount = 1;
        code->textures.hDestTexture = hx;
        code->textures.hSrcTexture = hy;
        code->end.bOpcode = D3DOP_EXIT;
        IDirect3DExecuteBuffer_Unlock(buffer);
        zero(&data, sizeof data);
        data.dwSize = sizeof data;
        data.dwInstructionLength = sizeof *code;
        hr = IDirect3DExecuteBuffer_SetExecuteData(buffer, &data);
        IDirect3DDevice_BeginScene(d1);
        h2 = IDirect3DDevice_Execute(d1, buffer, v1, D3DEXECUTE_UNCLIPPED);
        IDirect3DDevice_EndScene(d1);
        IDirect3DExecuteBuffer_Release(buffer);
        put("  SetExecuteData %08X, Execute %08X\r\n", hr, h2);
        if (caps != VMEM) {
            read_bytes("the top", s[2]);
            read_bytes("the level", s[3]);
        } else if (g != FP8 || to) {
            pixels_drawn(s[2], 64);
            if (g != FP8)
                pixels_drawn(s[3], 32);
        }
        if (g == FP8)
            reds_of("the destination", s[2]);
    } else
        put("  CreateExecuteBuffer %08X\r\n", hr);
end:
    put("\r\n");
    if (x)
        IDirect3DTexture2_Release(x);
    if (y)
        IDirect3DTexture2_Release(y);
    drop(s, 4);
    IDirectDrawPalette_Release(p);
    IDirectDrawPalette_Release(p2);
}

/* Two TEXTURELOADs in one buffer, the first of which fails: does the
   second run? As one instruction of two, then as two instructions. */
static void after_a_failure(IDirect3DDevice *d1, IDirect3DDevice2 *d2, IDirect3DViewport *v1)
{
    int apart, i;
    for (apart = 0; apart < 2; apart++) {
        IDirect3DExecuteBuffer *buffer = 0;
        D3DEXECUTEBUFFERDESC bd;
        D3DEXECUTEDATA data;
        D3DTEXTUREHANDLE h[4] = {0};
        D3DINSTRUCTION *op;
        D3DTEXTURELOAD *l;
        s[0] = one(F555, 64, SYS, 0);
        s[1] = one(F1555, 64, SYS, 0);
        s[2] = one(F565, 64, SYS, 0);
        s[3] = one(F565, 64, SYS, 0);
        put("a TEXTURELOAD that fails and one that doesn't, %s:\r\n", apart ? "two instructions" : "one");
        for (i = 0; i < 4; i++) {
            IDirect3DTexture2 *x = 0;
            counting(s[i], i & 1 ? -1 : 0);
            IDirectDrawSurface_QueryInterface(s[i], &IID_IDirect3DTexture2, (void **)&x);
            IDirect3DTexture2_GetHandle(x, d2, &h[i]);
            IDirect3DTexture2_Release(x);
        }
        zero(&bd, sizeof bd);
        bd.dwSize = sizeof bd;
        bd.dwFlags = D3DDEB_BUFSIZE;
        bd.dwBufferSize = 256;
        if (!IDirect3DDevice_CreateExecuteBuffer(d1, &bd, &buffer, NULL)) {
            IDirect3DExecuteBuffer_Lock(buffer, &bd);
            zero(bd.lpData, 256);
            op = bd.lpData;
            for (i = 0; i < 2; i++) {
                if (!i || apart) {
                    op->bOpcode = D3DOP_TEXTURELOAD;
                    op->bSize = sizeof *l;
                    op->wCount = apart ? 1 : 2;
                    l = (D3DTEXTURELOAD *)(op + 1);
                }
                l->hSrcTexture = h[2 * i];
                l->hDestTexture = h[2 * i + 1];
                op = (D3DINSTRUCTION *)++l;
            }
            op->bOpcode = D3DOP_EXIT;
            IDirect3DExecuteBuffer_Unlock(buffer);
            zero(&data, sizeof data);
            data.dwSize = sizeof data;
            data.dwInstructionLength = 64;
            IDirect3DExecuteBuffer_SetExecuteData(buffer, &data);
            IDirect3DDevice_BeginScene(d1);
            put("  Execute %08X\r\n", IDirect3DDevice_Execute(d1, buffer, v1, D3DEXECUTE_UNCLIPPED));
            IDirect3DDevice_EndScene(d1);
            IDirect3DExecuteBuffer_Release(buffer);
            read_bytes("the first destination", s[1]);
            read_bytes("the second", s[3]);
        }
        drop(s, 4);
    }
}

static void texture_loads(const char *what, IDirect3DDevice2 *d2, IDirect3DViewport2 *v2, DWORD caps)
{
    IDirect3DDevice *d1 = 0;
    IDirect3DViewport *v1 = 0;
    HRESULT hr = IDirect3DDevice2_QueryInterface(d2, &IID_IDirect3DDevice, (void **)&d1);
    put("-- an execute buffer's TEXTURELOAD, %s, IDirect3DDevice %08X\r\n", what, hr);
    IDirect3DViewport2_QueryInterface(v2, &IID_IDirect3DViewport, (void **)&v1);
    if (!d1 || !v1)
        return;
    texture_load(what, d1, d2, v1, F565, F565, 0, 0, caps);
    texture_load(what, d1, d2, v1, F555, F1555, 0, 0, caps);
    texture_load(what, d1, d2, v1, F4444, F565, 0, 0, caps);
    texture_load(what, d1, d2, v1, F8888, F565, 0, 0, caps);
    texture_load(what, d1, d2, v1, FP8, FP8, 1, 1, caps);
    texture_load(what, d1, d2, v1, FP8, FP8, 1, 0, caps);
    texture_load(what, d1, d2, v1, FP8, FP8, 0, 1, caps);
    if (caps != VMEM)
        after_a_failure(d1, d2, v1);
    IDirect3DViewport_Release(v1);
    IDirect3DDevice_Release(d1);
}

/* The same on the software device, whose textures are in system memory. */
static void software(void)
{
    IDirect3D2 *d3d = 0;
    IDirect3DDevice2 *d2 = 0;
    IDirect3DViewport2 *v2 = 0;
    D3DVIEWPORT2 vp;
    DDSURFACEDESC d;
    IDirectDrawSurface *a = 0;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | SYS;
    IDirectDraw_CreateSurface(dd, &d, &a, NULL);
    IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d3d);
    hr = a && d3d ? IDirect3D2_CreateDevice(d3d, &IID_IDirect3DRGBDevice, a, &d2) : E_FAIL;
    put("the software device %08X\r\n", hr);
    if (!d2)
        return;
    IDirect3D2_CreateViewport(d3d, &v2, NULL);
    IDirect3DDevice2_AddViewport(d2, v2);
    zero(&vp, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = vp.dwHeight = 64;
    vp.dvClipX = -1;
    vp.dvClipY = 1;
    vp.dvClipWidth = vp.dvClipHeight = 2;
    vp.dvMaxZ = 1;
    IDirect3DViewport2_SetViewport2(v2, &vp);
    IDirect3DDevice2_SetCurrentViewport(d2, v2);
    texture_loads("the software device", d2, v2, SYS);
}

/* IDirect3DDevice7's Load of an attached chain, which an older interface
   of IDirectDraw7's surfaces makes. */
static void device7_load(IDirect3DDevice7 *dev, int f, int f2, int g, int small_, int n)
{
    IDirectDrawSurface7 *a, *b;
    DDSCAPS2 c;
    IDirectDraw4 *keep = dd4;
    IDirectDrawSurface7 *top7 = 0, *from7 = 0, *under = 0;
    IDirectDrawSurface *low = 0;
    /* `one` and `mip` make theirs through any later interface too, as
       the method has the same place and the description the same shape. */
    dd4 = (IDirectDraw4 *)dd7;
    s[0] = one(f, 64, SYS, 0);
    s[1] = one(f2, small_, SYS, 0);
    s[2] = mip(64, g, SYS, n);
    dd4 = keep;
    put("%s and ", name_of(f));
    put("%s %dx%d into ", name_of(f2), small_, small_);
    put("%s, %d levels:", name_of(g), n);
    if (!s[0] || !s[1] || !s[2])
        goto end;
    attach("", s[0], s[1]);
    counting(s[0], 0);
    counting(s[1], 0x40);
    counting(s[2], -1);
    IDirectDrawSurface_QueryInterface(s[0], &IID_IDirectDrawSurface7, (void **)&from7);
    IDirectDrawSurface_QueryInterface(s[2], &IID_IDirectDrawSurface7, (void **)&top7);
    zero(&c, sizeof c);
    c.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;
    a = top7;
    b = 0;
    if (n > 1) {
        IDirectDrawSurface7_GetAttachedSurface(a, &c, &under);
        IDirectDrawSurface7_QueryInterface(under, &IID_IDirectDrawSurface, (void **)&low);
        counting(low, -1);
    }
    put("  Load %08X\r\n", IDirect3DDevice7_Load(dev, top7, NULL, from7, NULL, 0));
    read_bytes("the top", s[2]);
    if (low) {
        read_bytes("the level", low);
        IDirectDrawSurface_Release(low);
    }
    if (under)
        IDirectDrawSurface7_Release(under);
    IDirectDrawSurface7_Release(from7);
    IDirectDrawSurface7_Release(top7);
end:
    put("\r\n");
    drop(s, 3);
}

static void device7(HWND hwnd)
{
    CREATEEX make_ex = (CREATEEX)GetProcAddress(GetModuleHandleA("DDRAW.DLL"), "DirectDrawCreateEx");
    IDirect3D7 *d3d = 0;
    IDirect3DDevice7 *dev = 0;
    IDirectDrawSurface7 *a = 0;
    DDSURFACEDESC2 d;
    HRESULT hr;
    if (!make_ex)
        return;
    hr = make_ex(NULL, (void **)&dd7, &IID_IDirectDraw7, NULL);
    put("-- IDirect3DDevice7's Load, DirectDrawCreateEx %08X\r\n", hr);
    IDirectDraw7_SetCooperativeLevel(dd7, hwnd, DDSCL_NORMAL);
    IDirectDraw7_QueryInterface(dd7, &IID_IDirect3D7, (void **)&d3d);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | SYS;
    IDirectDraw7_CreateSurface(dd7, &d, &a, NULL);
    hr = d3d && a ? IDirect3D7_CreateDevice(d3d, &IID_IDirect3DRGBDevice, a, &dev) : E_FAIL;
    put("the software device %08X\r\n", hr);
    if (!dev)
        return;
    device7_load(dev, F565, F565, F565, 32, 2);
    device7_load(dev, F565, F565, F565, 16, 2);
    device7_load(dev, F565, F565, F565, 32, 1);
    device7_load(dev, F565, F565, F565, 32, 3);
    device7_load(dev, F565, F4444, F565, 32, 2);
    device7_load(dev, F555, F555, F1555, 32, 2);
    device7_load(dev, FP8, FP8, F565, 32, 2);
    device7_load(dev, FP8, FP8, FP8, 32, 2);
}

static void open_cases(void)
{
    IDirect3DViewport3 *v3 = 0;
    IDirect3DViewport2 *v2 = 0;
    int v;
    for (v = 0; v < 2; v++) {
        memory_taken(v);
        own_levels(v);
        by_interface(v);
    }
    formats_and_sizes();
    lower_levels();
    color_keys();
    out_of_video();
    managed();
    software();
    device7(GetForegroundWindow());
    /* Last, as a driver's failure could end the log here. */
    IDirect3DDevice3_GetCurrentViewport(device3, &v3);
    if (v3)
        IDirect3DViewport3_QueryInterface(v3, &IID_IDirect3DViewport2, (void **)&v2);
    if (v2)
        texture_loads("the card", device, v2, VMEM);
    packed_formats();
}

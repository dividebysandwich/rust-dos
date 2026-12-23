/* DDMIP2.EXE: the cases beside those of ddmip.c, whose helpers it uses:
   detaching and attaching the other way round, the caps that each
   interface gives, formats, copies, Load through both texture
   interfaces, what Flip moves, and a primary surface and lost surfaces
   in exclusive mode. Writes C:\PRB\DDMIP2.TXT. */
#define LOG "C:\\PRB\\DDMIP2.TXT"
#define start start_of_ddmip
#include "ddmip.c"
#undef start

/* Two surfaces, the second attached to the first, then the other way
   round. */
static void other_way(const char *what, DWORD caps, DWORD caps2, int size2)
{
    put("- %s\r\n", what);
    s[0] = make(64, 64, R565, caps, 0);
    s[1] = make(size2, size2, R565, caps2, 0);
    detach("detach 2 from 1, not attached", s[0], s[1]);
    attach("1 <- 2", s[0], s[1]);
    attach("1 <- 2 again", s[0], s[1]);
    attach("2 <- 1", s[1], s[0]);
    detach("detach 1 from 2", s[1], s[0]);
    detach("detach 2 from 1", s[0], s[1]);
    gone(2);
}

static void enumerated(int n)
{
    static const DWORD by[] = {DDSCAPS_BACKBUFFER, DDSCAPS_FLIP, DDSCAPS_FRONTBUFFER,
                               DDSCAPS_OFFSCREENPLAIN, DDSCAPS_TEXTURE, 0};
    int i, j, k;
    for (i = 0; i < n; i++) {
        put("  GetAttachedSurface of %d:", i + 1);
        for (j = 0; j < 6; j++) {
            HRESULT hr;
            IDirectDrawSurface *a = next(s[i], by[j], &hr);
            put(" %X", by[j]);
            if (a) {
                for (k = 0; k < 4 && a != s[k]; k++)
                    ;
                put(" is %d,", k + 1);
                IDirectDrawSurface_Release(a);
            } else
                put(" %08X,", hr);
        }
        put(" GetFlipStatus");
        put(" %08X", IDirectDrawSurface_GetFlipStatus(s[i], DDGFS_CANFLIP));
        put(" %08X\r\n", IDirectDrawSurface_GetFlipStatus(s[i], DDGFS_ISFLIPDONE));
    }
}

static HRESULT WINAPI one_attached(IDirectDrawSurface *a, DDSURFACEDESC *d, void *p)
{
    int k;
    for (k = 0; k < 4 && a != s[k]; k++)
        ;
    put(" %d", k + 1);
    IDirectDrawSurface_Release(a);
    return DDENUMRET_OK;
}

static void listed(int n)
{
    int i;
    for (i = 0; i < n; i++) {
        put("  EnumAttachedSurfaces of %d:", i + 1);
        put(" %08X\r\n", IDirectDrawSurface_EnumAttachedSurfaces(s[i], 0, one_attached));
    }
}

static void walks(DWORD caps)
{
    put("-- what the surfaces of a chain find, caps %08X\r\n", caps);
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    enumerated(2);
    listed(2);
    put("Flip 1 to 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], s[0], DDFLIP_WAIT));
    attach("2 <- 3", s[1], s[2]);
    if (caps & DDSCAPS_OFFSCREENPLAIN) {
        enumerated(3);
        listed(3);
        attach("2 <- 4, between 2 and 3", s[1], s[3]);
        enumerated(4);
        listed(4);
        state_of(4);
        flip("1", 0, 0, 4);
        flip("1 to 4", 0, s[3], 4);
        flip("1 to 3", 0, s[2], 4);
    }
    gone(4);
}

/* A third surface of another kind, or a level, on a pair that flips. */
static void mixed(void)
{
    put("-- other surfaces on a pair that flips\r\n");
    four(TEX, R565, R565);
    attach("textures 1 <- 2", s[0], s[1]);
    t = make(32, 32, R565, MIP, 0);
    u = make(64, 64, R565, PLAIN, 0);
    attach("1 <- a 32x32 mipmap", s[0], t);
    attach("1 <- a 64x64 plain surface", s[0], u);
    attach("2 <- a 64x64 plain surface", s[1], u);
    attach("a 64x64 plain surface <- 2", u, s[1]);
    state_of(2);
    flip("1", 0, 0, 2);
    IDirectDrawSurface_Release(t);
    IDirectDrawSurface_Release(u);
    gone(4);
    four(PLAIN, R565, R565);
    attach("plain 1 <- 2", s[0], s[1]);
    t = make(64, 64, R565, TEX, 0);
    attach("1 <- a 64x64 texture", s[0], t);
    attach("2 <- a 64x64 texture", s[1], t);
    state_of(2);
    flip("1", 0, 0, 2);
    IDirectDrawSurface_Release(t);
    gone(4);

    put("- mipmaps with levels, and a texture\r\n");
    s[0] = make(64, 64, R565, MIP, 0);
    s[1] = make(32, 32, R565, MIP, 0);
    s[2] = make(64, 64, R565, TEX, 0);
    s[3] = make(64, 64, R565, TEX, 0);
    fill(s[0], 0x1111);
    fill(s[1], 0x2222);
    fill(s[2], 0x3333);
    fill(s[3], 0x4444);
    attach("mip 1 <- mip 32x32 2", s[0], s[1]);
    attach("mip 1 <- texture 3", s[0], s[2]);
    state_of(3);
    walk(s[0]);
    flip("1", 0, 0, 3);
    flip("1", 0, 0, 3);
    detach("detach 3 from 1", s[0], s[2]);
    attach("texture 4 <- mip 1", s[3], s[0]);
    state_of(4);
    flip("4", 3, 0, 4);
    walk(s[0]);
    walk(s[3]);
    gone(4);
    s[0] = make(64, 64, R565, MIP, 0);
    s[1] = make(32, 32, R565, MIP, 0);
    s[2] = make(64, 64, R565, TEX, 0);
    fill(s[0], 0x1111);
    fill(s[1], 0x2222);
    fill(s[2], 0x3333);
    attach("mip 1 <- texture 3, first", s[0], s[2]);
    attach("mip 1 <- mip 32x32 2", s[0], s[1]);
    walk(s[0]);
    flip("1", 0, 0, 3);
    gone(3);
}

/* The mipmap counts as levels come and go. */
static void counts(void)
{
    int i;
    put("-- counts\r\n");
    chain4(R565);
    t = make(32, 32, R565, MIP, 0);
    attach("a 32x32 to the 128x128", s[0], t);
    detach("the 16x16 from the 32x32", s[2], s[3]);
    for (i = 0; i < 4; i++)
        say("level", s[i]);
    detach("the 32x32 from the 64x64", s[1], s[2]);
    for (i = 0; i < 4; i++)
        say("level", s[i]);
    attach("a 32x32 to the 64x64", s[1], t);
    say("top", s[0]);
    IDirectDrawSurface_Release(t);
    for (i = 0; i < 4; i++)
        IDirectDrawSurface_Release(s[i]);
}

/* Copies of surfaces: a lone mipmap, a chain's last level and a flipping
   surface, and what attaches to them. */
static void copies(void)
{
    static const char *what[] = {"a lone mipmap", "a chain's last level", "a chain's top",
                                 "a flipping front", "its back buffer"};
    int i;
    for (i = 0; i < 5; i++) {
        IDirectDrawSurface *a = 0, *b = 0, *c = 0, *d = 0, *from;
        int flipping = i > 2;
        DWORD caps = flipping ? PLAIN : MIP;
        put("- DuplicateSurface of %s\r\n", what[i]);
        a = make(64, 64, R565, caps, 0);
        b = make(flipping ? 64 : 32, flipping ? 64 : 32, R565, caps, 0);
        if (i)
            attach("1 <- 2", a, b);
        from = i == 1 || i == 4 ? b : a;
        put("DuplicateSurface: %08X\r\n", IDirectDraw_DuplicateSurface(dd, from, &c));
        if (c) {
            d = make(flipping ? 64 : 128, flipping ? 64 : 128, R565, caps, 0);
            say("copy", c);
            attach("another <- the copy", d, c);
            say("copy", c);
            say("another", d);
            detach("detach it", d, c);
            say("copy", c);
            say("another", d);
            IDirectDrawSurface_Release(d);
            d = make(flipping ? 64 : 16, flipping ? 64 : 16, R565, caps, 0);
            attach("the copy <- another", c, d);
            say("copy", c);
            put("Flip the copy: %08X\r\n", IDirectDrawSurface_Flip(c, NULL, DDFLIP_WAIT));
            detach("detach it", c, d);
            say("copy", c);
            resize("the copy", c, 32, 32);
            IDirectDrawSurface_Release(d);
            IDirectDrawSurface_Release(c);
        }
        IDirectDrawSurface_Release(a);
        IDirectDrawSurface_Release(b);
    }
}

/* SetSurfaceDesc that keeps the size, and that changes the format. */
static void redescribe(const char *what, IDirectDrawSurface *a, int size, int fmt, DWORD flags)
{
    static WORD memory[128 * 128];
    IDirectDrawSurface3 *a3 = 0;
    DDSURFACEDESC d;
    HRESULT hr;
    IDirectDrawSurface_QueryInterface(a, &IID_IDirectDrawSurface3, &a3);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = flags;
    d.dwWidth = d.dwHeight = size;
    d.lPitch = size * 2;
    d.lpSurface = memory;
    format(&d.ddpfPixelFormat, fmt);
    put("SetSurfaceDesc of %s:", what);
    hr = a3 ? IDirectDrawSurface3_SetSurfaceDesc(a3, &d, 0) : E_NOINTERFACE;
    put(" %08X\r\n", hr);
    if (a3)
        IDirectDrawSurface3_Release(a3);
}

static void descriptions(void)
{
    const DWORD all = DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH | DDSD_LPSURFACE | DDSD_PIXELFORMAT;
    static const DWORD caps[] = {PLAIN, TEX, MIP};
    HRESULT hr;
    int i, j;
    put("-- SetSurfaceDesc of attached surfaces\r\n");
    for (i = 0; i < 3; i++) {
        int half = caps[i] == MIP ? 32 : 64;
        put("- caps %08X\r\n", caps[i]);
        s[0] = make(64, 64, R565, caps[i], 0);
        s[1] = make(half, half, R565, caps[i], 0);
        attach("1 <- 2", s[0], s[1]);
        for (j = 0; j < 2; j++) {
            int size = j ? half : 64;
            put("surface %d\r\n", j + 1);
            redescribe("memory alone", s[j], size, R565, DDSD_LPSURFACE);
            redescribe("the same size and format", s[j], size, R565, all);
            redescribe("another format", s[j], size, A4444, DDSD_LPSURFACE | DDSD_PIXELFORMAT);
            redescribe("another size", s[j], size / 2, R565, all);
        }
        state_of(2);
        gone(2);
    }
    put("- a texture with a plain surface attached\r\n");
    s[0] = make(64, 64, R565, TEX, 0);
    s[1] = make(32, 32, R565, PLAIN, 0);
    attach("1 <- 2", s[0], s[1]);
    redescribe("1, another size", s[0], 16, R565, all);
    redescribe("2, another size", s[1], 16, R565, all);
    gone(2);
    put("- a complex mipmap under a larger one\r\n");
    s[0] = make(128, 128, R565, MIP, 0);
    s[1] = make(64, 64, R565, MIP, 2);
    s[2] = next(s[1], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
    redescribe("the complex one, another size", s[1], 32, R565, all);
    attach("1 <- 2", s[0], s[1]);
    redescribe("the complex one, another size", s[1], 32, R565, all);
    redescribe("its level, another size", s[2], 16, R565, all);
    IDirectDrawSurface_Release(s[2]);
    gone(2);
}

/* Load through IDirect3DTexture, and of chains whose levels don't
   halve or have other formats. */
static void load1(const char *what, IDirectDrawSurface *to, IDirectDrawSurface *from)
{
    IDirect3DTexture *a = 0, *b = 0;
    HRESULT hr;
    IDirectDrawSurface_QueryInterface(to, &IID_IDirect3DTexture, &a);
    IDirectDrawSurface_QueryInterface(from, &IID_IDirect3DTexture, &b);
    put("%s, IDirect3DTexture:", what);
    hr = a && b ? IDirect3DTexture_Load(a, b) : E_NOINTERFACE;
    put(" %08X\r\n", hr);
    if (a)
        IDirect3DTexture_Release(a);
    if (b)
        IDirect3DTexture_Release(b);
}

/* Every byte of a surface n * 11h. */
static void colour(IDirectDrawSurface *a, int fmt, int n)
{
    if (fmt == P8)
        fill8(a, (BYTE)(0x11 * n));
    else
        fill(a, (WORD)(0x1111 * n));
}

static void odd_loads(void)
{
    static const struct {
        const char *what;
        int w, fmt, w2, fmt2, to;
    } odd[] = {
        {"128 <- 64", 128, R565, 64, R565, R565}, {"128 <- 32", 128, R565, 32, R565, R565},
        {"64 <- 64", 64, R565, 64, R565, R565},   {"565 <- 4444", 64, R565, 32, A4444, R565},
        {"P8 <- 565", 64, P8, 32, R565, P8},      {"565 <- P8", 64, R565, 32, P8, R565},
        {"4444 <- 4444", 64, A4444, 32, A4444, R565}, {"P8 <- P8", 64, P8, 32, P8, R565},
        {"565 <- 565", 64, R565, 32, R565, P8},
    };
    int i, j;
    put("-- Load of chains of two levels into a complex mipmap of two\r\n");
    for (i = 0; i < sizeof odd / sizeof odd[0]; i++)
        for (j = 0; j < 2; j++) {
            s[0] = make(odd[i].w, odd[i].w, odd[i].fmt, MIP, 0);
            s[1] = make(odd[i].w2, odd[i].w2, odd[i].fmt2, MIP, 0);
            colour(s[0], odd[i].fmt, 1);
            colour(s[1], odd[i].fmt2, 2);
            attach(odd[i].what, s[0], s[1]);
            t = make(odd[i].w, odd[i].w, odd[i].to, MIP, 2);
            put("into %s:\r\n", odd[i].to == P8 ? "P8" : "565");
            if (j)
                load1("Load", t, s[0]);
            else
                load("Load", t, s[0]);
            if (j)
                pixels(t);
            IDirectDrawSurface_Release(t);
            gone(2);
        }
}

/* Palettes through IDirect3DTexture: on the source's top alone, its
   level alone, and the destination's top. */
static void palettes1(void)
{
    int from, to, i;
    put("-- Load of P8 levels through IDirect3DTexture\r\n");
    for (from = 0; from < 4; from++)
        for (to = 0; to < 2; to++) {
            IDirectDrawPalette *p[3];
            for (i = 0; i < 3; i++)
                p[i] = reds((BYTE)(0x10 * (i + 1)));
            s[0] = make(64, 64, P8, MIP, 0);
            s[1] = make(32, 32, P8, MIP, 0);
            t = make(64, 64, P8, MIP, 2);
            IDirectDrawSurface_AddAttachedSurface(s[0], s[1]);
            fill8(s[0], 0x11);
            fill8(s[1], 0x22);
            if (from & 1)
                IDirectDrawSurface_SetPalette(s[0], p[0]);
            if (from & 2)
                IDirectDrawSurface_SetPalette(s[1], p[1]);
            if (to)
                IDirectDrawSurface_SetPalette(t, p[2]);
            put("from %d to", from);
            put(" %d\r\n", to);
            load1("Load", t, s[0]);
            reds_of("to", t);
            IDirectDrawSurface_Release(t);
            IDirectDrawSurface_Release(s[1]);
            IDirectDrawSurface_Release(s[0]);
            for (i = 0; i < 3; i++)
                IDirectDrawPalette_Release(p[i]);
        }
}

/* What Flip moves: the memory, the palettes and the color keys. */
static void moved(const char *when, DWORD caps)
{
    int i;
    put("  %s:", when);
    for (i = 0; i < 2; i++) {
        DDSURFACEDESC d;
        DDCOLORKEY k;
        IDirectDrawPalette *p = 0;
        HRESULT hr;
        static void *first;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        IDirectDrawSurface_Lock(s[i], NULL, &d, DDLOCK_WAIT, NULL);
        IDirectDrawSurface_Unlock(s[i], NULL);
        if (!i && when[0] == 'b')
            first = d.lpSurface;
        put(" %d memory %s,", i + 1, d.lpSurface == first ? "of 1" : "of 2");
        zero(&k, sizeof k);
        hr = IDirectDrawSurface_GetColorKey(s[i], DDCKEY_SRCBLT, &k);
        put(" key %08X %d,", hr, k.dwColorSpaceLowValue);
        hr = IDirectDrawSurface_GetPalette(s[i], &p);
        put(" palette %08X", hr);
        if (p) {
            PALETTEENTRY e;
            IDirectDrawPalette_GetEntries(p, 0, 1, 1, &e);
            put(" red %02X", e.peRed);
            IDirectDrawPalette_Release(p);
        }
        put(i ? "\r\n" : ";");
    }
}

static void moves(DWORD caps)
{
    IDirectDrawPalette *p[2];
    DDCOLORKEY k;
    int i;
    put("-- what Flip moves, caps %08X\r\n", caps);
    s[0] = make(64, 64, P8, caps, 0);
    s[1] = make(64, 64, P8, caps, 0);
    for (i = 0; i < 2; i++) {
        p[i] = reds((BYTE)(0x10 * (i + 1)));
        k.dwColorSpaceLowValue = k.dwColorSpaceHighValue = i + 5;
        IDirectDrawSurface_SetPalette(s[i], p[i]);
        IDirectDrawSurface_SetColorKey(s[i], DDCKEY_SRCBLT, &k);
    }
    attach("1 <- 2", s[0], s[1]);
    moved("before", caps);
    put("Flip: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
    moved("after", caps);
    gone(2);
    for (i = 0; i < 2; i++)
        IDirectDrawPalette_Release(p[i]);
}

/* Formats and kinds through IDirectDrawSurface4 and 7, with all the caps
   words. */
enum { D_P8, D_565, D_8888, D_DXT1 };

static void *make2(int v, int w, int fmt, DWORD caps)
{
    void *a = 0;
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = d.dwHeight = w;
    d.ddsCaps.dwCaps = caps;
    format(&d.ddpfPixelFormat, fmt == D_P8 ? P8 : R565);
    if (fmt == D_8888) {
        d.ddpfPixelFormat.dwFlags |= DDPF_ALPHAPIXELS;
        d.ddpfPixelFormat.dwRGBBitCount = 32;
        d.ddpfPixelFormat.dwRBitMask = 0xFF0000;
        d.ddpfPixelFormat.dwGBitMask = 0xFF00;
        d.ddpfPixelFormat.dwBBitMask = 0xFF;
        d.ddpfPixelFormat.dwRGBAlphaBitMask = 0xFF000000;
    }
    if (fmt == D_DXT1) {
        zero(&d.ddpfPixelFormat, sizeof d.ddpfPixelFormat);
        d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
        d.ddpfPixelFormat.dwFlags = DDPF_FOURCC;
        d.ddpfPixelFormat.dwFourCC = MAKEFOURCC('D', 'X', 'T', '1');
    }
    if (v == 7)
        hr = dd7 ? IDirectDraw7_CreateSurface(dd7, &d, (IDirectDrawSurface7 **)&a, NULL) : E_FAIL;
    else
        hr = dd4 ? IDirectDraw4_CreateSurface(dd4, &d, (IDirectDrawSurface4 **)&a, NULL) : E_FAIL;
    if (FAILED(hr))
        put("CreateSurface %d %08X\r\n", fmt, hr);
    return a;
}

static void caps_of(const char *name, void *a)
{
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    IDirectDrawSurface7_GetSurfaceDesc((IDirectDrawSurface7 *)a, &d);
    put("  %s: caps %08X %08X %08X %08X, count %d\r\n", name, d.ddsCaps.dwCaps,
        d.ddsCaps.dwCaps2, d.ddsCaps.dwCaps3, d.ddsCaps.dwCaps4,
        d.dwFlags & DDSD_MIPMAPCOUNT ? d.dwMipMapCount : -1);
}

static void formats(void)
{
    static const struct {
        const char *what;
        int w, fmt, w2, fmt2;
        DWORD caps;
    } f[] = {
        {"mip 565 <- 565", 64, D_565, 32, D_565, MIP},
        {"mip 565 <- DXT1", 64, D_565, 32, D_DXT1, MIP},
        {"mip DXT1 <- 565", 64, D_DXT1, 32, D_565, MIP},
        {"mip DXT1 <- DXT1", 64, D_DXT1, 32, D_DXT1, MIP},
        {"mip P8 <- 565", 64, D_P8, 32, D_565, MIP},
        {"mip 565 <- P8", 64, D_565, 32, D_P8, MIP},
        {"mip 565 <- 8888", 64, D_565, 32, D_8888, MIP},
        {"mip 8888 <- 565", 64, D_8888, 32, D_565, MIP},
        {"texture 565 <- 565", 64, D_565, 64, D_565, TEX},
        {"texture DXT1 <- DXT1", 64, D_DXT1, 64, D_DXT1, TEX},
        {"texture 565 <- DXT1", 64, D_565, 64, D_DXT1, TEX},
        {"texture 565 <- 565 32x32", 64, D_565, 32, D_565, TEX},
        {"plain 565 <- 565", 64, D_565, 64, D_565, PLAIN},
    };
    int v, i;
    for (v = 4; v <= 7; v += 3)
        for (i = 0; i < sizeof f / sizeof f[0]; i++) {
            void *a = make2(v, f[i].w, f[i].fmt, f[i].caps);
            void *b = make2(v, f[i].w2, f[i].fmt2, f[i].caps);
            HRESULT hr;
            put("IDirectDrawSurface%d,", v);
            put(" %s:", f[i].what);
            hr = a && b ? IDirectDrawSurface7_AddAttachedSurface((IDirectDrawSurface7 *)a, b) : E_FAIL;
            put(" %08X\r\n", hr);
            if (SUCCEEDED(hr)) {
                caps_of("1", a);
                caps_of("2", b);
                put("Flip: %08X\r\n", IDirectDrawSurface7_Flip((IDirectDrawSurface7 *)a, NULL, DDFLIP_WAIT));
                hr = IDirectDrawSurface7_DeleteAttachedSurface((IDirectDrawSurface7 *)a, 0, b);
                put("detach: %08X\r\n", hr);
                caps_of("1", a);
                caps_of("2", b);
            }
            if (a)
                IDirectDrawSurface7_Release((IDirectDrawSurface7 *)a);
            if (b)
                IDirectDrawSurface7_Release((IDirectDrawSurface7 *)b);
        }
}

static IDirectDrawSurface *primary(int buffers)
{
    IDirectDrawSurface *a = 0;
    DDSURFACEDESC d;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    if (buffers) {
        d.dwFlags |= DDSD_BACKBUFFERCOUNT;
        d.dwBackBufferCount = buffers;
        d.ddsCaps.dwCaps |= DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    }
    put("primary surface, %d buffers:", buffers);
    put(" %08X\r\n", IDirectDraw_CreateSurface(dd, &d, &a, NULL));
    return a;
}

static IDirectDrawSurface *screen_sized(DWORD caps)
{
    IDirectDrawSurface *a = 0;
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = 640;
    d.dwHeight = 480;
    d.ddsCaps.dwCaps = caps;
    hr = IDirectDraw_CreateSurface(dd, &d, &a, NULL);
    put("640x480 caps %08X", caps);
    put(" %08X\r\n", hr);
    return a;
}

static void show(int n)
{
    int i;
    for (i = 0; i < n; i++)
        if (s[i])
            say("surface", s[i]);
}

/* A primary surface and others, and what a mode change does to them. */
static void full_screen(HWND hwnd)
{
    static const DWORD kinds[] = {VID, DDSCAPS_VIDEOMEMORY | DDSCAPS_BACKBUFFER, PLAIN,
                                  DDSCAPS_BACKBUFFER, DDSCAPS_BACKBUFFER | SYS};
    HRESULT hr;
    int i;
    put("-- exclusive mode\r\n");
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    put("SetCooperativeLevel %08X\r\n", hr);
    put("SetDisplayMode %08X\r\n", IDirectDraw_SetDisplayMode(dd, 640, 480, 16));
    for (i = 0; i < 5; i++) {
        s[0] = primary(0);
        s[1] = screen_sized(kinds[i]);
        s[2] = screen_sized(kinds[i]);
        s[3] = 0;
        if (s[0] && s[1] && s[2]) {
            attach("primary <- 2", s[0], s[1]);
            show(2);
            put("Flip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
            attach("primary <- 3", s[0], s[2]);
            show(3);
            put("Flip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
            detach("detach 3 from 1", s[0], s[2]);
            detach("detach 2 from 1", s[0], s[1]);
            show(3);
            attach("primary <- 2 again", s[0], s[1]);
            show(2);
            put("Flip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
            detach("detach 2 from 1", s[0], s[1]);
        }
        gone(3);
    }
    s[0] = primary(1);
    s[1] = screen_sized(VID);
    if (s[0] && s[1]) {
        s[2] = next(s[0], DDSCAPS_BACKBUFFER, &hr);
        attach("a complex primary <- 2", s[0], s[1]);
        show(2);
        attach("its back buffer <- 2", s[2], s[1]);
        show(3);
        put("Flip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
        if (s[2])
            IDirectDrawSurface_Release(s[2]);
        s[2] = 0;
    }
    gone(2);

    put("-- lost surfaces\r\n");
    four(VID, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 3", s[1], s[2]);
    put("SetDisplayMode %08X\r\n", IDirectDraw_SetDisplayMode(dd, 640, 480, 8));
    for (i = 0; i < 4; i++)
        put("IsLost %08X\r\n", IDirectDrawSurface_IsLost(s[i]));
    put("SetDisplayMode %08X\r\n", IDirectDraw_SetDisplayMode(dd, 640, 480, 16));
    for (i = 0; i < 4; i++)
        put("IsLost %08X\r\n", IDirectDrawSurface_IsLost(s[i]));
    put("Flip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
    for (i = 0; i < 3; i++) {
        int j;
        put("Restore %d: ", i + 1);
        put("%08X, IsLost", IDirectDrawSurface_Restore(s[i]));
        for (j = 0; j < 4; j++)
            put(" %08X", IDirectDrawSurface_IsLost(s[j]));
        put("\r\nFlip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
        put("Flip 1 to 2: %08X\r\n", IDirectDrawSurface_Flip(s[0], s[1], DDFLIP_WAIT));
        put("IsLost");
        for (j = 0; j < 4; j++)
            put(" %08X", IDirectDrawSurface_IsLost(s[j]));
        put("\r\n");
    }
    gone(4);
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
}

/* A back buffer released once more than the program holds it. */
static void destroyed_buffer(DWORD caps)
{
    int i;
    put("-- a back buffer released twice, caps %08X\r\n", caps);
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    for (i = 0; i < 2; i++)
        put("release 2: %d\r\n", IDirectDrawSurface_Release(s[1]));
    s[1] = 0;
    say("1", s[0]);
    put("Flip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
    attach("1 <- 3", s[0], s[2]);
    say("1", s[0]);
    put("Flip 1: %08X\r\n", IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT));
    gone(4);
}

/* ddmip3.c has a start of its own. */
#ifndef WITHOUT_START
void start(void)
{
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    CREATE create = (CREATE)GetProcAddress(lib, "DirectDrawCreate");
    CREATEEX create_ex = (CREATEEX)GetProcAddress(lib, "DirectDrawCreateEx");
    HWND hwnd;
    HRESULT hr;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA(LOG, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    hwnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "DDMIP2", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create ? create(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X, DirectDrawCreateEx %s\r\n", hr, create_ex ? "there" : "not there");
    if (SUCCEEDED(hr)) {
        IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
        IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
        if (create_ex && SUCCEEDED(create_ex(NULL, (void **)&dd7, &IID_IDirectDraw7, NULL)))
            IDirectDraw7_SetCooperativeLevel(dd7, hwnd, DDSCL_NORMAL);
        put("-- the other way round\r\n");
        other_way("plain surfaces", PLAIN, PLAIN, 64);
        other_way("textures", TEX, TEX, 64);
        other_way("a mipmap and its level", MIP, MIP, 32);
        other_way("a texture and a plain surface", TEX, PLAIN, 64);
        walks(PLAIN);
        walks(TEX);
        mixed();
        counts();
        put("-- copies\r\n");
        copies();
        descriptions();
        odd_loads();
        palettes1();
        moves(PLAIN);
        moves(TEX);
        put("-- formats\r\n");
        formats();
        full_screen(hwnd);
        destroyed_buffer(PLAIN);
        destroyed_buffer(TEX);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
#endif

/* DDMIP.EXE: which surfaces AddAttachedSurface joins into a mipmap on
   Windows 98 SE, what the joined surfaces say of themselves, and what
   IDirect3DTexture2's Load copies from and to them. Panzer Commander
   makes each level of a ground texture as a surface of its own in
   system memory and attaches each to the one above it.

   Every texture is in system memory, so no display driver decides a
   result. Writes C:\PRB\DDMIP.TXT, each line before its call with the
   result after it. Built without the C runtime (build.cmd). */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>

static HANDLE log;
static IDirectDraw *dd;
static IDirectDraw4 *dd4;
static IDirectDraw7 *dd7;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

#define SYS DDSCAPS_SYSTEMMEMORY
#define TEX (SYS | DDSCAPS_TEXTURE)
#define MIP (TEX | DDSCAPS_MIPMAP)
#define PLAIN (SYS | DDSCAPS_OFFSCREENPLAIN)
/* In video memory. The standard machine's S3 ViRGE has no driver with
   texture memory, so only plain surfaces are made there. */
#define VID (DDSCAPS_VIDEOMEMORY | DDSCAPS_OFFSCREENPLAIN)

enum { P8, R565, A4444 };

static void format(DDPIXELFORMAT *f, int fmt)
{
    zero(f, sizeof *f);
    f->dwSize = sizeof *f;
    f->dwFlags = DDPF_RGB;
    f->dwRGBBitCount = fmt == P8 ? 8 : 16;
    if (fmt == P8)
        f->dwFlags |= DDPF_PALETTEINDEXED8;
    if (fmt == R565) {
        f->dwRBitMask = 0xF800;
        f->dwGBitMask = 0x07E0;
        f->dwBBitMask = 0x001F;
    }
    if (fmt == A4444) {
        f->dwFlags |= DDPF_ALPHAPIXELS;
        f->dwRBitMask = 0x0F00;
        f->dwGBitMask = 0x00F0;
        f->dwBBitMask = 0x000F;
        f->dwRGBAlphaBitMask = 0xF000;
    }
}

/* One surface, or a complex mipmap of `levels` levels if that isn't 0. */
static IDirectDrawSurface *make(int w, int h, int fmt, DWORD caps, int levels)
{
    IDirectDrawSurface *s = 0;
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = w;
    d.dwHeight = h;
    d.ddsCaps.dwCaps = caps;
    if (levels) {
        d.dwFlags |= DDSD_MIPMAPCOUNT;
        d.dwMipMapCount = levels;
        d.ddsCaps.dwCaps |= DDSCAPS_COMPLEX;
    }
    format(&d.ddpfPixelFormat, fmt);
    /* A plain surface in video memory has the desktop's format. */
    if (caps & DDSCAPS_VIDEOMEMORY)
        d.dwFlags &= ~DDSD_PIXELFORMAT;
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    if (FAILED(hr))
        put("CreateSurface %dx%d caps %08X %08X\r\n", w, h, caps, hr);
    return s;
}

static int refs(void *p)
{
    IUnknown_AddRef((IUnknown *)p);
    return IUnknown_Release((IUnknown *)p);
}

/* The caps, the mipmap count and the references of a surface. */
static void say(const char *name, IDirectDrawSurface *s)
{
    DDSURFACEDESC d;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    IDirectDrawSurface_GetSurfaceDesc(s, &d);
    put("  %s: %dx%d caps %08X, MIPMAPCOUNT %s %d, refs %d\r\n", name, d.dwWidth, d.dwHeight,
        d.ddsCaps.dwCaps, d.dwFlags & DDSD_MIPMAPCOUNT ? "set" : "not set", d.dwMipMapCount,
        refs(s));
}

static IDirectDrawSurface *next(IDirectDrawSurface *s, DWORD caps, HRESULT *hr)
{
    DDSCAPS c;
    IDirectDrawSurface *n = 0;
    c.dwCaps = caps;
    *hr = IDirectDrawSurface_GetAttachedSurface(s, &c, &n);
    return n;
}

/* The sizes GetAttachedSurface(TEXTURE | MIPMAP) walks from `s`. */
static void walk(IDirectDrawSurface *s)
{
    HRESULT hr;
    int i;
    put("  levels:");
    IDirectDrawSurface_AddRef(s);
    for (i = 0; s && i < 8; i++) {
        IDirectDrawSurface *n;
        DDSURFACEDESC d;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        IDirectDrawSurface_GetSurfaceDesc(s, &d);
        put(" %dx%d", d.dwWidth, d.dwHeight);
        n = next(s, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        IDirectDrawSurface_Release(s);
        s = n;
    }
    if (s)
        IDirectDrawSurface_Release(s);
    put(", end %08X\r\n", hr);
}

typedef struct {
    const char *what;
    int w, h, fmt;
    DWORD caps;
    int w2, h2, fmt2;
    DWORD caps2;
} PAIR;

static const PAIR pairs[] = {
    {"mip 128x128 <- mip 64x64", 128, 128, P8, MIP, 64, 64, P8, MIP},
    {"mip 128x128 <- mip 64x64, 565", 128, 128, R565, MIP, 64, 64, R565, MIP},
    {"mip 128x128 <- mip 32x32", 128, 128, P8, MIP, 32, 32, P8, MIP},
    {"mip 128x128 <- mip 128x128", 128, 128, P8, MIP, 128, 128, P8, MIP},
    {"mip 64x64 <- mip 128x128", 64, 64, P8, MIP, 128, 128, P8, MIP},
    {"mip 128x128 <- mip 64x32", 128, 128, P8, MIP, 64, 32, P8, MIP},
    {"mip 128x64 <- mip 64x32", 128, 64, P8, MIP, 64, 32, P8, MIP},
    {"mip 8x1 <- mip 4x1", 8, 1, R565, MIP, 4, 1, R565, MIP},
    {"mip 64x64 <- mip 32x128", 64, 64, P8, MIP, 32, 128, P8, MIP},
    {"mip 64x64 <- mip 128x32", 64, 64, P8, MIP, 128, 32, P8, MIP},
    {"mip 128x128 P8 <- mip 64x64 565", 128, 128, P8, MIP, 64, 64, R565, MIP},
    {"mip 128x128 565 <- mip 64x64 4444", 128, 128, R565, MIP, 64, 64, A4444, MIP},
    {"mip 128x128 <- texture 64x64", 128, 128, P8, MIP, 64, 64, P8, TEX},
    {"texture 128x128 <- mip 64x64", 128, 128, P8, TEX, 64, 64, P8, MIP},
    {"texture 128x128 <- texture 64x64", 128, 128, P8, TEX, 64, 64, P8, TEX},
    {"texture 64x64 <- texture 64x64", 64, 64, P8, TEX, 64, 64, P8, TEX},
    {"mip 64x64 <- texture 64x64", 64, 64, P8, MIP, 64, 64, P8, TEX},
    {"texture 64x64 <- mip 64x64", 64, 64, P8, TEX, 64, 64, P8, MIP},
    {"mip 128x128 <- plain 64x64", 128, 128, R565, MIP, 64, 64, R565, PLAIN},
    {"mip 64x64 <- plain 64x64", 64, 64, R565, MIP, 64, 64, R565, PLAIN},
    {"plain 128x128 <- mip 64x64", 128, 128, R565, PLAIN, 64, 64, R565, MIP},
    {"mip 64x64 <- plain 128x128", 64, 64, R565, MIP, 128, 128, R565, PLAIN},
    {"plain 64x64 <- mip 128x128", 64, 64, R565, PLAIN, 128, 128, R565, MIP},
    {"texture 128x128 <- plain 64x64", 128, 128, R565, TEX, 64, 64, R565, PLAIN},
    {"texture 64x64 <- plain 64x64", 64, 64, R565, TEX, 64, 64, R565, PLAIN},
    {"plain 128x128 <- texture 64x64", 128, 128, R565, PLAIN, 64, 64, R565, TEX},
    {"plain 64x64 <- texture 64x64", 64, 64, R565, PLAIN, 64, 64, R565, TEX},
    {"plain 64x64 P8 <- plain 64x64 565", 64, 64, P8, PLAIN, 64, 64, R565, PLAIN},
    {"plain 64x64 <- plain 64x64", 64, 64, R565, PLAIN, 64, 64, R565, PLAIN},
    {"video 64x64 <- video 64x64", 64, 64, R565, VID, 64, 64, R565, VID},
    {"video 64x64 <- plain 64x64", 64, 64, R565, VID, 64, 64, R565, PLAIN},
    {"plain 64x64 <- video 64x64", 64, 64, R565, PLAIN, 64, 64, R565, VID},
    {"video 128x128 <- video 64x64", 128, 128, R565, VID, 64, 64, R565, VID},
    {"mip 128x128 <- video 64x64", 128, 128, R565, MIP, 64, 64, R565, VID},
    {"plain 128x128 <- plain 64x64", 128, 128, R565, PLAIN, 64, 64, R565, PLAIN},
};

static void try_pairs(void)
{
    int i;
    for (i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        const PAIR *p = &pairs[i];
        IDirectDrawSurface *a = make(p->w, p->h, p->fmt, p->caps, 0);
        IDirectDrawSurface *b = make(p->w2, p->h2, p->fmt2, p->caps2, 0);
        HRESULT hr;
        if (!a || !b)
            continue;
        put("%s:", p->what);
        hr = IDirectDrawSurface_AddAttachedSurface(a, b);
        put(" %08X\r\n", hr);
        say("parent", a);
        say("child", b);
        if (SUCCEEDED(hr)) {
            walk(a);
            put("  DeleteAttachedSurface:");
            hr = IDirectDrawSurface_DeleteAttachedSurface(a, 0, b);
            put(" %08X\r\n", hr);
            say("parent", a);
            say("child", b);
        }
        IDirectDrawSurface_Release(a);
        IDirectDrawSurface_Release(b);
    }
}

static IDirectDrawSurface *s[4], *t, *u;

static void attach(const char *what, IDirectDrawSurface *a, IDirectDrawSurface *b)
{
    HRESULT hr;
    put("%s:", what);
    hr = IDirectDrawSurface_AddAttachedSurface(a, b);
    put(" %08X\r\n", hr);
}

/* The chain the game makes: 128, 64, 32 and 16, each under the last. */
static void chain4(int fmt)
{
    int i;
    for (i = 0; i < 4; i++) {
        s[i] = make(128 >> i, 128 >> i, fmt, MIP, 0);
        if (i)
            attach("chain", s[i - 1], s[i]);
    }
}

static void chains(void)
{
    HRESULT hr;
    int i;
    put("-- a chain of 4, each attached to the one before\r\n");
    chain4(P8);
    for (i = 0; i < 4; i++)
        say("level", s[i]);
    walk(s[0]);
    t = make(64, 64, P8, MIP, 0);
    attach("a second 64x64 to the 128x128", s[0], t);
    walk(s[0]);
    IDirectDrawSurface_Release(t);
    attach("the same 64x64 to the 128x128 again", s[0], s[1]);
    attach("the 128x128 to its own 64x64", s[1], s[0]);
    attach("the 128x128 to itself", s[0], s[0]);
    t = make(128, 128, P8, MIP, 0);
    attach("the chain's 64x64 to another 128x128", t, s[1]);
    walk(t);
    IDirectDrawSurface_Release(t);
    put("release the 128x128: %d\r\n", IDirectDrawSurface_Release(s[0]));
    say("the 64x64 after it", s[1]);
    walk(s[1]);
    for (i = 1; i < 4; i++)
        put("release level %d: %d\r\n", i, IDirectDrawSurface_Release(s[i]));

    put("-- the smallest pair first\r\n");
    for (i = 0; i < 3; i++)
        s[i] = make(128 >> i, 128 >> i, P8, MIP, 0);
    attach("64x64 <- 32x32", s[1], s[2]);
    attach("128x128 <- 64x64", s[0], s[1]);
    for (i = 0; i < 3; i++)
        say("level", s[i]);
    walk(s[0]);
    for (i = 0; i < 3; i++)
        IDirectDrawSurface_Release(s[i]);

    put("-- with a complex mipmap\r\n");
    s[0] = make(128, 128, P8, MIP, 2);
    s[1] = next(s[0], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
    say("complex top", s[0]);
    s[2] = make(32, 32, P8, MIP, 0);
    attach("a 32x32 to a complex mipmap's last level, 64x64", s[1], s[2]);
    say("complex top", s[0]);
    walk(s[0]);
    t = make(64, 64, P8, MIP, 0);
    attach("a 64x64 to its top, which has one", s[0], t);
    walk(s[0]);
    u = make(256, 256, P8, MIP, 0);
    attach("its top to a 256x256", u, s[0]);
    say("the 256x256", u);
    walk(u);
    put("  DeleteAttachedSurface(top, its own level):");
    hr = IDirectDrawSurface_DeleteAttachedSurface(s[0], 0, s[1]);
    put(" %08X\r\n", hr);
    IDirectDrawSurface_Release(u);
    IDirectDrawSurface_Release(t);
    IDirectDrawSurface_Release(s[2]);
    IDirectDrawSurface_Release(s[1]);
    IDirectDrawSurface_Release(s[0]);
}

/* Fill a 16-bit surface with one value, and read its middle pixel. */
static void fill(IDirectDrawSurface *a, WORD v)
{
    DDSURFACEDESC d;
    DWORD x, y;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    if (FAILED(IDirectDrawSurface_Lock(a, NULL, &d, DDLOCK_WAIT, NULL)))
        return;
    for (y = 0; y < d.dwHeight; y++)
        for (x = 0; x < d.dwWidth; x++)
            ((WORD *)((char *)d.lpSurface + y * d.lPitch))[x] = v;
    IDirectDrawSurface_Unlock(a, NULL);
}

static void pixels(IDirectDrawSurface *a)
{
    HRESULT hr;
    int i;
    put("  pixels:");
    IDirectDrawSurface_AddRef(a);
    for (i = 0; a && i < 8; i++) {
        IDirectDrawSurface *n;
        DDSURFACEDESC d;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        IDirectDrawSurface_Lock(a, NULL, &d, DDLOCK_WAIT, NULL);
        put(" %dx%d %04X", d.dwWidth, d.dwHeight,
            ((WORD *)((char *)d.lpSurface + d.dwHeight / 2 * d.lPitch))[d.dwWidth / 2]);
        IDirectDrawSurface_Unlock(a, NULL);
        n = next(a, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        IDirectDrawSurface_Release(a);
        a = n;
    }
    put("\r\n");
}

/* Surfaces of one size and kind attached: whether they flip. */
static void flips(DWORD caps)
{
    HRESULT hr;
    int i;
    put("-- 64x64 surfaces with caps %08X\r\n", caps);
    for (i = 0; i < 4; i++) {
        s[i] = make(64, 64, R565, caps, 0);
        fill(s[i], 0x1111 * (i + 1));
    }
    attach("1 <- 2", s[0], s[1]);
    for (i = 0; i < 2; i++) {
        put("Flip:");
        hr = IDirectDrawSurface_Flip(s[0], NULL, DDFLIP_WAIT);
        put(" %08X\r\n", hr);
        pixels(s[0]);
        pixels(s[1]);
    }
    attach("2 <- 3", s[1], s[2]);
    attach("1 <- 4", s[0], s[3]);
    for (i = 0; i < 4; i++)
        say("surface", s[i]);
    put("release 1: %d\r\n", IDirectDrawSurface_Release(s[0]));
    for (i = 1; i < 4; i++) {
        say("surface after it", s[i]);
        IDirectDrawSurface_Release(s[i]);
    }
}

static void load(const char *what, IDirectDrawSurface *to, IDirectDrawSurface *from)
{
    IDirect3DTexture2 *a = 0, *b = 0;
    HRESULT hr;
    IDirectDrawSurface_QueryInterface(to, &IID_IDirect3DTexture2, &a);
    IDirectDrawSurface_QueryInterface(from, &IID_IDirect3DTexture2, &b);
    put("%s:", what);
    hr = a && b ? IDirect3DTexture2_Load(a, b) : E_NOINTERFACE;
    put(" %08X\r\n", hr);
    pixels(to);
    if (a)
        IDirect3DTexture2_Release(a);
    if (b)
        IDirect3DTexture2_Release(b);
}

static void loads(void)
{
    int i;
    put("-- Load, 565\r\n");
    chain4(R565);
    for (i = 0; i < 4; i++)
        fill(s[i], 0x1111 * (i + 1));
    t = make(128, 128, R565, MIP, 4);
    load("the attached chain into a complex mipmap of 4", t, s[0]);
    u = make(128, 128, R565, TEX, 0);
    load("the attached chain into one texture", u, s[0]);
    IDirectDrawSurface_Release(u);
    for (i = 0; i < 4; i++)
        fill(s[i], 0xEEEE);
    load("the complex mipmap into the attached chain", s[0], t);
    IDirectDrawSurface_Release(t);
    for (i = 0; i < 4; i++)
        IDirectDrawSurface_Release(s[i]);
}

/* A palette whose entries are all of the red r. */
static IDirectDrawPalette *reds(BYTE r)
{
    static PALETTEENTRY e[256];
    IDirectDrawPalette *p = 0;
    int i;
    for (i = 0; i < 256; i++) {
        e[i].peRed = r;
        e[i].peGreen = e[i].peBlue = (BYTE)i;
        e[i].peFlags = 0;
    }
    IDirectDraw_CreatePalette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, e, &p, NULL);
    return p;
}

/* The middle pixel of each level of a, and the red of its palette. */
static void reds_of(const char *what, IDirectDrawSurface *a)
{
    HRESULT hr;
    int i;
    put("  %s:", what);
    IDirectDrawSurface_AddRef(a);
    for (i = 0; a && i < 8; i++) {
        IDirectDrawSurface *n;
        IDirectDrawPalette *p = 0;
        PALETTEENTRY e[2];
        DDSURFACEDESC d;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        IDirectDrawSurface_Lock(a, NULL, &d, DDLOCK_WAIT, NULL);
        put(" %d %02X", d.dwWidth, ((BYTE *)d.lpSurface + d.dwHeight / 2 * d.lPitch)[d.dwWidth / 2]);
        IDirectDrawSurface_Unlock(a, NULL);
        hr = IDirectDrawSurface_GetPalette(a, &p);
        if (p) {
            IDirectDrawPalette_GetEntries(p, 0, 1, 1, e);
            put(" red %02X,", e[0].peRed);
            IDirectDrawPalette_Release(p);
        } else
            put(" %08X,", hr);
        n = next(a, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        IDirectDrawSurface_Release(a);
        a = n;
    }
    put("\r\n");
}

static void fill8(IDirectDrawSurface *a, BYTE v)
{
    DDSURFACEDESC d;
    DWORD x, y;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    if (FAILED(IDirectDrawSurface_Lock(a, NULL, &d, DDLOCK_WAIT, NULL)))
        return;
    for (y = 0; y < d.dwHeight; y++)
        for (x = 0; x < d.dwWidth; x++)
            ((BYTE *)d.lpSurface + y * d.lPitch)[x] = v;
    IDirectDrawSurface_Unlock(a, NULL);
}

/* Load of palettized mipmaps of two levels, 64x64 and 32x32. The source
   is two attached ones (or a complex one), with a palette on neither, its
   top, its second level or both. The destination is complex, with a
   palette on neither, its top, or both. */
static void palettes(int complex)
{
    static const char *which[] = {"neither", "the top", "the second", "both"};
    int from, to, i;
    put("-- Load of P8 levels from %s\r\n", complex ? "a complex mipmap" : "attached ones");
    for (from = 0; from < 4; from++)
        for (to = 0; to < 4; to++) {
            IDirectDrawSurface *a, *a2, *d, *d2;
            IDirect3DTexture2 *ta = 0, *td = 0;
            IDirectDrawPalette *p[4];
            HRESULT hr;
            a = make(64, 64, P8, MIP, complex ? 2 : 0);
            if (complex)
                a2 = next(a, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
            else {
                a2 = make(32, 32, P8, MIP, 0);
                IDirectDrawSurface_AddAttachedSurface(a, a2);
            }
            d = make(64, 64, P8, MIP, 2);
            d2 = next(d, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
            fill8(a, 0x11);
            fill8(a2, 0x22);
            fill8(d, 0xEE);
            fill8(d2, 0xEE);
            for (i = 0; i < 4; i++)
                p[i] = reds((BYTE)(0x10 * (i + 1)));
            put("palettes on %s to %s:", which[from], which[to]);
            if (from & 1)
                put(" %08X", IDirectDrawSurface_SetPalette(a, p[0]));
            if (from & 2)
                put(" %08X", IDirectDrawSurface_SetPalette(a2, p[1]));
            if (to & 1)
                put(" %08X", IDirectDrawSurface_SetPalette(d, p[2]));
            if (to & 2)
                put(" %08X", IDirectDrawSurface_SetPalette(d2, p[3]));
            IDirectDrawSurface_QueryInterface(a, &IID_IDirect3DTexture2, &ta);
            IDirectDrawSurface_QueryInterface(d, &IID_IDirect3DTexture2, &td);
            put(", Load");
            hr = ta && td ? IDirect3DTexture2_Load(td, ta) : E_NOINTERFACE;
            put(" %08X\r\n", hr);
            reds_of("to", d);
            if (ta)
                IDirect3DTexture2_Release(ta);
            if (td)
                IDirect3DTexture2_Release(td);
            IDirectDrawSurface_Release(a2);
            IDirectDrawSurface_Release(a);
            IDirectDrawSurface_Release(d2);
            IDirectDrawSurface_Release(d);
            for (i = 0; i < 4; i++)
                IDirectDrawPalette_Release(p[i]);
        }
}

/* Each surface's depth, pitch, first pixel (a word) and caps. */
static void state_of(int n)
{
    int i;
    for (i = 0; i < n; i++) {
        DDSURFACEDESC d;
        HRESULT hr;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        hr = IDirectDrawSurface_Lock(s[i], NULL, &d, DDLOCK_WAIT, NULL);
        if (FAILED(hr)) {
            put("  %d: Lock %08X\r\n", i + 1, hr);
            continue;
        }
        put("  %d: %dx%d, %d bits, pitch %d, pixel %04X, caps %08X, back buffers %d\r\n", i + 1,
            d.dwWidth, d.dwHeight, d.ddpfPixelFormat.dwRGBBitCount, d.lPitch,
            *(WORD *)d.lpSurface, d.ddsCaps.dwCaps,
            d.dwFlags & DDSD_BACKBUFFERCOUNT ? d.dwBackBufferCount : -1);
        IDirectDrawSurface_Unlock(s[i], NULL);
    }
}

static void flip(const char *what, int from, IDirectDrawSurface *to, int n)
{
    HRESULT hr;
    put("Flip %s:", what);
    hr = IDirectDrawSurface_Flip(s[from], to, DDFLIP_WAIT);
    put(" %08X\r\n", hr);
    state_of(n);
}

static void four(DWORD caps, int fmt0, int fmt1)
{
    int i;
    for (i = 0; i < 4; i++) {
        s[i] = make(64, 64, i ? fmt1 : fmt0, caps, 0);
        if (s[i])
            fill8(s[i], (BYTE)(0x11 * (i + 1)));
    }
}

static void gone(int n)
{
    int i;
    for (i = 0; i < n; i++)
        if (s[i])
            put("release %d: %d\r\n", i + 1, IDirectDrawSurface_Release(s[i]));
}

static void detach(const char *what, IDirectDrawSurface *a, IDirectDrawSurface *b)
{
    HRESULT hr;
    put("%s:", what);
    hr = IDirectDrawSurface_DeleteAttachedSurface(a, 0, b);
    put(" %08X\r\n", hr);
}

/* Chains of three and four attached surfaces, how Flip turns them, and
   what is left when one is detached. */
static void longer(DWORD caps)
{
    put("-- chains of 64x64 surfaces with caps %08X\r\n", caps);
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 3", s[1], s[2]);
    state_of(3);
    flip("1", 0, 0, 3);
    flip("1", 0, 0, 3);
    flip("1 to 3", 0, s[2], 3);
    flip("2", 1, 0, 3);
    detach("detach 3 from 2", s[1], s[2]);
    state_of(3);
    flip("1", 0, 0, 3);
    gone(4);
    put("- two under one\r\n");
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("1 <- 3", s[0], s[2]);
    state_of(3);
    flip("1", 0, 0, 3);
    flip("1", 0, 0, 3);
    attach("1 <- 4", s[0], s[3]);
    state_of(4);
    flip("1", 0, 0, 4);
    detach("detach 2 from 1", s[0], s[1]);
    detach("detach 2 from 3", s[2], s[1]);
    detach("detach 4 from 1", s[0], s[3]);
    state_of(4);
    flip("1", 0, 0, 4);
    flip("4", 3, 0, 4);
    gone(4);
    put("- the pair 2 <- 3 under 1\r\n");
    four(caps, R565, R565);
    attach("2 <- 3", s[1], s[2]);
    attach("1 <- 2", s[0], s[1]);
    state_of(3);
    flip("1", 0, 0, 3);
    detach("detach 2 from 1", s[0], s[1]);
    state_of(3);
    flip("2", 1, 0, 3);
    gone(4);
}

/* Two surfaces of different depths. */
static void depths(DWORD caps)
{
    put("-- 64x64 surfaces of two depths with caps %08X\r\n", caps);
    four(caps, P8, R565);
    attach("8 bits <- 16 bits", s[0], s[1]);
    state_of(2);
    flip("1", 0, 0, 2);
    flip("1", 0, 0, 2);
    gone(4);
    four(caps, R565, P8);
    attach("16 bits <- 8 bits", s[0], s[1]);
    state_of(2);
    flip("1", 0, 0, 2);
    gone(4);
    /* DirectX 6.1 makes no plain surface of 4444 here. */
    four(caps, R565, A4444);
    if (s[1]) {
        attach("565 <- 4444", s[0], s[1]);
        state_of(2);
        flip("1", 0, 0, 2);
    }
    gone(4);
}

/* A complex mipmap and a texture of its size, and the mipmap's level. */
static void complexes(void)
{
    HRESULT hr;
    put("-- a complex mipmap (1, its level 3) and a texture (2)\r\n");
    s[0] = make(64, 64, R565, MIP, 2);
    s[1] = make(64, 64, R565, TEX, 0);
    s[2] = next(s[0], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
    s[3] = make(32, 32, R565, TEX, 0);
    fill(s[0], 0x1111);
    fill(s[1], 0x2222);
    fill(s[2], 0x3333);
    fill(s[3], 0x4444);
    attach("1 <- 2", s[0], s[1]);
    state_of(3);
    flip("1", 0, 0, 3);
    walk(s[0]);
    attach("3 <- 32x32 texture 4", s[2], s[3]);
    state_of(4);
    flip("3", 2, 0, 4);
    flip("3", 2, 0, 4);
    detach("detach 4 from 3", s[2], s[3]);
    detach("detach 2 from 1", s[0], s[1]);
    state_of(4);
    /* The level goes before the mipmap that it belongs to. */
    IDirectDrawSurface_Release(s[2]);
    s[2] = 0;
    gone(4);
    s[0] = make(64, 64, R565, TEX, 0);
    s[1] = make(64, 64, R565, MIP, 2);
    fill(s[0], 0x1111);
    fill(s[1], 0x2222);
    attach("a texture 1 <- a complex mipmap 2", s[0], s[1]);
    state_of(2);
    flip("1", 0, 0, 2);
    detach("detach 2 from 1", s[0], s[1]);
    state_of(2);
    gone(2);
}

/* DuplicateSurface of surfaces that have others attached. */
static void duplicate(const char *what, IDirectDrawSurface *a)
{
    IDirectDrawSurface *copy = 0;
    HRESULT hr;
    put("DuplicateSurface of %s:", what);
    hr = IDirectDraw_DuplicateSurface(dd, a, &copy);
    put(" %08X\r\n", hr);
    if (copy) {
        say("copy", copy);
        walk(copy);
        IDirectDrawSurface_Release(copy);
    }
}

static void duplicates(void)
{
    int i;
    put("-- DuplicateSurface\r\n");
    chain4(R565);
    duplicate("an attached chain's top", s[0]);
    duplicate("its second level", s[1]);
    for (i = 0; i < 4; i++)
        IDirectDrawSurface_Release(s[i]);
    four(PLAIN, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    duplicate("1", s[0]);
    duplicate("2", s[1]);
    gone(4);
}

/* SetSurfaceDesc of another size on attached surfaces. */
static void resize(const char *what, IDirectDrawSurface *a, int w, int h)
{
    static WORD memory[128 * 128];
    IDirectDrawSurface3 *a3 = 0;
    DDSURFACEDESC d;
    HRESULT hr;
    IDirectDrawSurface_QueryInterface(a, &IID_IDirectDrawSurface3, &a3);
    put("SetSurfaceDesc of %s to %dx%d:", what, w, h);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH | DDSD_LPSURFACE | DDSD_PIXELFORMAT;
    d.dwWidth = w;
    d.dwHeight = h;
    d.lPitch = w * 2;
    d.lpSurface = memory;
    format(&d.ddpfPixelFormat, R565);
    hr = a3 ? IDirectDrawSurface3_SetSurfaceDesc(a3, &d, 0) : E_NOINTERFACE;
    put(" %08X\r\n", hr);
    if (a3)
        IDirectDrawSurface3_Release(a3);
}

static void resizes(void)
{
    put("-- SetSurfaceDesc\r\n");
    four(PLAIN, R565, R565);
    resize("a plain surface", s[3], 32, 32);
    attach("1 <- 2", s[0], s[1]);
    resize("2", s[1], 32, 32);
    state_of(2);
    flip("1", 0, 0, 2);
    gone(4);
    four(MIP, R565, R565);
    attach("mipmaps 1 <- 2", s[0], s[1]);
    resize("2", s[1], 32, 32);
    resize("2", s[1], 128, 128);
    resize("1", s[0], 16, 16);
    state_of(2);
    walk(s[0]);
    gone(4);
}

/* Surfaces made with DDSCAPS_FRONTBUFFER or DDSCAPS_BACKBUFFER. */
static void made_to_flip(DWORD where)
{
    static const DWORD caps[] = {0, DDSCAPS_FRONTBUFFER, DDSCAPS_BACKBUFFER,
                                 DDSCAPS_FRONTBUFFER | DDSCAPS_FLIP,
                                 DDSCAPS_BACKBUFFER | DDSCAPS_FLIP};
    int i, j;
    put("-- made as front and back buffers, caps %08X\r\n", where);
    for (i = 0; i < 5; i++)
        for (j = 0; j < 5; j++) {
            if (!i && !j)
                continue;
            s[0] = make(64, 64, R565, where | caps[i], 0);
            s[1] = make(64, 64, R565, where | caps[j], 0);
            if (s[0] && s[1]) {
                fill(s[0], 0x1111);
                fill(s[1], 0x2222);
                put("%X", caps[i]);
                put(" <- %X", caps[j]);
                attach("", s[0], s[1]);
                state_of(2);
                flip("1", 0, 0, 2);
                detach("detach", s[0], s[1]);
                state_of(2);
            }
            if (s[0])
                IDirectDrawSurface_Release(s[0]);
            if (s[1])
                IDirectDrawSurface_Release(s[1]);
        }
}

/* The same pairs through IDirectDrawSurface4 and IDirectDrawSurface7. */
static void newer(void)
{
    DDSURFACEDESC2 d;
    int v;
    for (v = 4; v <= 7; v += 3) {
        IDirectDrawSurface7 *a = 0, *b = 0;
        IDirectDrawSurface *a1 = 0, *b1 = 0;
        HRESULT hr, hr2;
        int i;
        for (i = 0; i < 2; i++) {
            zero(&d, sizeof d);
            d.dwSize = sizeof d;
            d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
            d.dwWidth = d.dwHeight = 128 >> i;
            d.ddsCaps.dwCaps = MIP;
            format(&d.ddpfPixelFormat, P8);
            /* Both interfaces have their methods in the same places. */
            if (v == 4)
                hr = dd4 ? IDirectDraw4_CreateSurface(dd4, &d, (IDirectDrawSurface4 **)(i ? &b : &a), NULL)
                         : E_NOINTERFACE;
            else
                hr = dd7 ? IDirectDraw7_CreateSurface(dd7, &d, i ? &b : &a, NULL) : E_NOINTERFACE;
        }
        put("IDirectDrawSurface%d, create %08X\r\n", v, hr);
        if (!a || !b)
            continue;
        put("mip 128x128 <- mip 64x64 through IDirectDrawSurface%d:", v);
        hr = IDirectDrawSurface7_AddAttachedSurface(a, b);
        put(" %08X\r\n", hr);
        if (SUCCEEDED(hr))
            IDirectDrawSurface7_DeleteAttachedSurface(a, 0, b);
        hr = IDirectDrawSurface7_QueryInterface(a, &IID_IDirectDrawSurface, &a1);
        hr2 = IDirectDrawSurface7_QueryInterface(b, &IID_IDirectDrawSurface, &b1);
        put("IDirectDrawSurface of them %08X %08X\r\n", hr, hr2);
        if (a1 && b1) {
            attach("the same through IDirectDrawSurface", a1, b1);
            walk(a1);
        }
        if (a1)
            IDirectDrawSurface_Release(a1);
        if (b1)
            IDirectDrawSurface_Release(b1);
        IDirectDrawSurface7_Release(a);
        IDirectDrawSurface7_Release(b);
    }
}

typedef HRESULT(WINAPI *CREATE)(GUID *, IDirectDraw **, IUnknown *);
typedef HRESULT(WINAPI *CREATEEX)(GUID *, void **, REFIID, IUnknown *);

void start(void)
{
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    CREATE create = (CREATE)GetProcAddress(lib, "DirectDrawCreate");
    CREATEEX create_ex = (CREATEEX)GetProcAddress(lib, "DirectDrawCreateEx");
    HWND hwnd;
    HRESULT hr;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDMIP.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    hwnd = CreateWindowExA(0, "STATIC", "DDMIP", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create ? create(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X, DirectDrawCreateEx %s\r\n", hr, create_ex ? "there" : "not there");
    if (SUCCEEDED(hr)) {
        hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
        put("SetCooperativeLevel %08X\r\n", hr);
        try_pairs();
        chains();
        loads();
        palettes(0);
        palettes(1);
        flips(PLAIN);
        flips(TEX);
        IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
        if (create_ex && SUCCEEDED(create_ex(NULL, (void **)&dd7, &IID_IDirectDraw7, NULL)))
            IDirectDraw7_SetCooperativeLevel(dd7, hwnd, DDSCL_NORMAL);
        newer();
        /* Two mipmaps of one size, each under the other, are left out:
           the second AddAttachedSurface never returned there. */
        longer(PLAIN);
        longer(TEX);
        longer(VID);
        depths(PLAIN);
        depths(TEX);
        complexes();
        duplicates();
        resizes();
        made_to_flip(SYS);
        made_to_flip(PLAIN);
        made_to_flip(TEX);
        made_to_flip(VID);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}

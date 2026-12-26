/* What IDirect3DTexture::Load and IDirect3DTexture2::Load do when the
 * two textures' sizes differ, on Windows 98 SE.
 *
 * Each case makes a source and a destination texture in system memory
 * (and, where the display driver gives them, in video memory), fills
 * the source with a pattern and the destination with 0x1234, calls Load
 * and writes its result and some of the destination's pixels to
 * TEXLOAD.TXT beside the program. A pixel of the source is
 * 0x8000 | y << 5 | x (x and y up to 31), so a pixel read back tells
 * where in the source it came from.
 */
#include <windows.h>
#include <stdio.h>
#include <ddraw.h>

static const GUID iid_ddraw2 = {0xb3a6f3e0, 0x2b43, 0x11cf,
    {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

/* IDirect3DTexture and IDirect3DTexture2, up to Load, as d3d.h has
 * them. */
static const GUID iid_texture = {0x2cdcd9e0, 0x25a0, 0x11cf,
    {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID iid_texture2 = {0x93281502, 0x8cf8, 0x11d0,
    {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
typedef struct texture texture;
typedef struct {
    HRESULT (__stdcall *query)(texture *, const GUID *, void **);
    ULONG (__stdcall *add_ref)(texture *);
    ULONG (__stdcall *release)(texture *);
    void *initialize, *get_handle, *palette_changed;
    HRESULT (__stdcall *load)(texture *, texture *);
} texture_methods;
typedef struct {
    HRESULT (__stdcall *query)(texture *, const GUID *, void **);
    ULONG (__stdcall *add_ref)(texture *);
    ULONG (__stdcall *release)(texture *);
    void *get_handle, *palette_changed;
    HRESULT (__stdcall *load)(texture *, texture *);
} texture2_methods;
struct texture {
    const void *v;
};

static FILE *out;
static IDirectDraw2 *dd;

static void line(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    vfprintf(out, fmt, ap);
    va_end(ap);
    fputs("\r\n", out);
    fflush(out);
}

/* A 16-bit A1R5G5B5 texture of w x h with `levels` mipmap levels in
 * `memory` (DDSCAPS_SYSTEMMEMORY or DDSCAPS_VIDEOMEMORY). */
static IDirectDrawSurface *make(DWORD w, DWORD h, DWORD levels, DWORD memory, HRESULT *hr)
{
    DDSURFACEDESC d;
    IDirectDrawSurface *s = NULL;
    memset(&d, 0, sizeof(d));
    d.dwSize = sizeof(d);
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = w;
    d.dwHeight = h;
    d.ddsCaps.dwCaps = DDSCAPS_TEXTURE | memory;
    if (levels) {
        d.dwFlags |= DDSD_MIPMAPCOUNT;
        d.dwMipMapCount = levels;
        d.ddsCaps.dwCaps |= DDSCAPS_MIPMAP | DDSCAPS_COMPLEX;
    }
    d.ddpfPixelFormat.dwSize = sizeof(DDPIXELFORMAT);
    d.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_ALPHAPIXELS;
    d.ddpfPixelFormat.dwRGBBitCount = 16;
    d.ddpfPixelFormat.dwRBitMask = 0x7C00;
    d.ddpfPixelFormat.dwGBitMask = 0x03E0;
    d.ddpfPixelFormat.dwBBitMask = 0x001F;
    d.ddpfPixelFormat.dwRGBAlphaBitMask = 0x8000;
    *hr = IDirectDraw2_CreateSurface(dd, &d, &s, NULL);
    return SUCCEEDED(*hr) ? s : NULL;
}

/* Fill a surface: the pattern when `pattern`, else 0x1234. */
static HRESULT fill(IDirectDrawSurface *s, int pattern)
{
    DDSURFACEDESC d;
    DWORD x, y;
    HRESULT hr;
    memset(&d, 0, sizeof(d));
    d.dwSize = sizeof(d);
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr))
        return hr;
    for (y = 0; y < d.dwHeight; y++) {
        WORD *row = (WORD *)((BYTE *)d.lpSurface + y * d.lPitch);
        for (x = 0; x < d.dwWidth; x++)
            row[x] = pattern ? (WORD)(0x8000 | (y & 31) << 5 | (x & 31)) : 0x1234;
    }
    return IDirectDrawSurface_Unlock(s, NULL);
}

/* The pixels of `s` at a few places, as "x,y=VALUE". */
static void show(const char *name, IDirectDrawSurface *s)
{
    static const DWORD at[][2] = {{0, 0}, {1, 0}, {0, 1}, {2, 2}, {31, 31}, {32, 0},
                                  {0, 32}, {32, 32}, {63, 63}, {15, 15}};
    char text[400];
    DDSURFACEDESC d;
    unsigned i;
    int n;
    HRESULT hr;
    memset(&d, 0, sizeof(d));
    d.dwSize = sizeof(d);
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
    if (FAILED(hr)) {
        line("  %s: Lock %08lX", name, hr);
        return;
    }
    n = sprintf(text, "  %s %lux%lu:", name, d.dwWidth, d.dwHeight);
    for (i = 0; i < sizeof(at) / sizeof(at[0]); i++) {
        if (at[i][0] >= d.dwWidth || at[i][1] >= d.dwHeight)
            continue;
        n += sprintf(text + n, " %lu,%lu=%04X", at[i][0], at[i][1],
                     ((WORD *)((BYTE *)d.lpSurface + at[i][1] * d.lPitch))[at[i][0]]);
    }
    IDirectDrawSurface_Unlock(s, NULL);
    line("%s", text);
}

/* The surface of level `n` (0 the largest) of a mipmap. */
static IDirectDrawSurface *level(IDirectDrawSurface *top, int n)
{
    DDSCAPS caps;
    IDirectDrawSurface *s = top, *next;
    IDirectDrawSurface_AddRef(s);
    while (n-- > 0) {
        caps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;
        if (FAILED(IDirectDrawSurface_GetAttachedSurface(s, &caps, &next))) {
            IDirectDrawSurface_Release(s);
            return NULL;
        }
        IDirectDrawSurface_Release(s);
        s = next;
    }
    return s;
}

/* Load `src` into `dst` through IDirect3DTexture (version 1) or
 * IDirect3DTexture2 (2), and show what `dst` holds then. */
static void load(const char *what, int version, IDirectDrawSurface *dst, IDirectDrawSurface *src,
                 IDirectDrawSurface *show_dst)
{
    HRESULT hr;
    fill(dst, 0);
    if (show_dst != dst)
        fill(show_dst, 0);
    {
        texture *d = NULL, *s = NULL;
        const GUID *iid = version == 1 ? &iid_texture : &iid_texture2;
        const char *name = version == 1 ? "Texture" : "Texture2";
        hr = IDirectDrawSurface_QueryInterface(dst, iid, (void **)&d);
        if (SUCCEEDED(hr))
            hr = IDirectDrawSurface_QueryInterface(src, iid, (void **)&s);
        if (FAILED(hr)) {
            line("%s (%s): QueryInterface %08lX", what, name, hr);
        } else if (version == 1) {
            hr = ((const texture_methods *)d->v)->load(d, s);
            line("%s (%s): Load %08lX", what, name, hr);
        } else {
            hr = ((const texture2_methods *)d->v)->load(d, s);
            line("%s (%s): Load %08lX", what, name, hr);
        }
        if (s)
            ((const texture_methods *)s->v)->release(s);
        if (d)
            ((const texture_methods *)d->v)->release(d);
    }
    show("dest", show_dst);
}

/* One case: a source of sw x sh with `slevels` levels (0: no mipmap),
 * loaded from its level `from`, into a destination of dw x dh with
 * `dlevels` levels in `memory`. */
static void run(const char *what, DWORD sw, DWORD sh, DWORD slevels, int from, DWORD dw, DWORD dh,
                DWORD dlevels, DWORD memory)
{
    IDirectDrawSurface *src, *dst, *s, *lv;
    HRESULT hr;
    int version, i;
    line("");
    line("%s", what);
    src = make(sw, sh, slevels, DDSCAPS_SYSTEMMEMORY, &hr);
    if (!src) {
        line("  source: CreateSurface %08lX", hr);
        return;
    }
    dst = make(dw, dh, dlevels, memory, &hr);
    if (!dst) {
        line("  dest: CreateSurface %08lX", hr);
        IDirectDrawSurface_Release(src);
        return;
    }
    for (i = 0; (lv = level(src, i)) != NULL; i++) {
        fill(lv, 1);
        IDirectDrawSurface_Release(lv);
    }
    s = level(src, from);
    for (version = 1; version <= 2; version++)
        load(what, version, dst, s, dst);
    if (dlevels > 1) {
        lv = level(dst, 1);
        if (lv) {
            line("  the destination's second level after the last Load:");
            show("dest level 1", lv);
            IDirectDrawSurface_Release(lv);
        }
    }
    IDirectDrawSurface_Release(s);
    IDirectDrawSurface_Release(dst);
    IDirectDrawSurface_Release(src);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show_cmd)
{
    IDirectDraw *dd1;
    char path[MAX_PATH], *slash;
    HRESULT hr;
    int m;
    static const DWORD memories[] = {DDSCAPS_SYSTEMMEMORY, DDSCAPS_VIDEOMEMORY};
    static const char *names[] = {"system", "video"};
    char what[200];

    GetModuleFileNameA(NULL, path, sizeof(path));
    slash = strrchr(path, '\\');
    strcpy(slash ? slash + 1 : path, "TEXLOAD.TXT");
    out = fopen(path, "wb");
    if (!out)
        return 1;
    hr = DirectDrawCreate(NULL, &dd1, NULL);
    line("DirectDrawCreate %08lX", hr);
    if (FAILED(hr))
        return 1;
    hr = IDirectDraw_QueryInterface(dd1, &iid_ddraw2, (void **)&dd);
    line("QueryInterface(IDirectDraw2) %08lX", hr);
    if (FAILED(hr))
        return 1;
    hr = IDirectDraw2_SetCooperativeLevel(dd, NULL, DDSCL_NORMAL);
    line("SetCooperativeLevel %08lX", hr);

    for (m = 0; m < 2; m++) {
        DWORD mem = memories[m];
        sprintf(what, "1. 32x32 into 64x64, %s memory", names[m]);
        run(what, 32, 32, 0, 0, 64, 64, 0, mem);
        sprintf(what, "2. 64x64 into 32x32, %s memory", names[m]);
        run(what, 64, 64, 0, 0, 32, 32, 0, mem);
        sprintf(what, "3. 32x32 into 32x32, %s memory", names[m]);
        run(what, 32, 32, 0, 0, 32, 32, 0, mem);
        sprintf(what, "4. level 2 (32x32) of a 64x64 mipmap of 2 into a 64x64 mipmap of 1, %s memory",
                names[m]);
        run(what, 64, 64, 2, 1, 64, 64, 1, mem);
        sprintf(what, "5. a 64x64 mipmap of 2 into a 64x64 mipmap of 1, %s memory", names[m]);
        run(what, 64, 64, 2, 0, 64, 64, 1, mem);
        sprintf(what, "6. a 64x64 mipmap of 2 into a 128x128 mipmap of 2, %s memory", names[m]);
        run(what, 64, 64, 2, 0, 128, 128, 2, mem);
        sprintf(what, "7. 32x32 into 64x32, %s memory", names[m]);
        run(what, 32, 32, 0, 0, 64, 32, 0, mem);
    }
    line("");
    line("done");
    IDirectDraw2_Release(dd);
    IDirectDraw_Release(dd1);
    fclose(out);
    return 0;
}

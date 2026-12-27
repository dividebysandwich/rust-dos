/* DDMIP4.EXE: what the standard machine's card couldn't show, with the
   helpers of the other three, for a card with textures in video memory
   (a Voodoo 3): mipmap levels attached there, and Load into them. Then,
   on any card, the reference counts after each step, links that
   CreateSurface made, a primary surface behind another over several
   flips and what the screen shows of it, surfaces of two depths, and
   SetSurfaceDesc with another pitch. The cases in exclusive mode and two
   mipmaps that go round in a ring have a process of their own, the last
   with a watchdog. Writes C:\PRB\DDMIP4.TXT. */
#ifndef LOG2
#define LOG2 "C:\\PRB\\DDMIP4.TXT"
#define WITHOUT_START3
#endif
#include "ddmip3.c"

/* A mipmap of any format and memory as an IDirectDrawSurface. */
static IDirectDrawSurface *mip(int w, int f, DWORD caps, int levels)
{
    IDirectDrawSurface4 *a = level(w, f, caps, levels);
    IDirectDrawSurface *b = 0;
    if (a) {
        IDirectDrawSurface4_QueryInterface(a, &IID_IDirectDrawSurface, (void **)&b);
        IDirectDrawSurface4_Release(a);
    }
    return b;
}

static void drop(IDirectDrawSurface **a, int n)
{
    int i;
    for (i = 0; i < n; i++)
        if (a[i]) {
            IDirectDrawSurface_Release(a[i]);
            a[i] = 0;
        }
}

static void level_pair(DWORD ca, int wa, int fa, DWORD cb, int wb, int fb)
{
    s[0] = mip(wa, fa, ca, 0);
    s[1] = mip(wb, fb, cb, 0);
    put("%08X %dx%d ", ca, wa, wa);
    put("%s <- ", named[fa]);
    put("%08X %dx%d ", cb, wb, wb);
    put("%s", named[fb]);
    if (s[0] && s[1]) {
        attach("", s[0], s[1]);
        say("1", s[0]);
        say("2", s[1]);
        walk(s[0]);
        flip_to("1", s[0], 0);
        detach("detach 2 from 1", s[0], s[1]);
        say("1", s[0]);
        say("2", s[1]);
    } else
        put(": not made\r\n");
    drop(s, 2);
}

static void video_levels(void)
{
    HRESULT hr;
    int i, f;
    put("-- mipmap levels in video memory\r\n");
    level_pair(VMEM, 128, F565, VMEM, 64, F565);
    level_pair(VMEM, 128, F565, VMEM, 32, F565);
    level_pair(VMEM, 128, F565, VMEM, 128, F565);
    level_pair(VMEM, 64, F565, VMEM, 128, F565);
    level_pair(VMEM, 128, F565, VMEM, 64, F4444);
    level_pair(VMEM, 128, FP8, VMEM, 64, FP8);
    level_pair(VMEM, 128, FP8, VMEM, 64, F565);
    level_pair(VMEM, 128, F565, SYS, 64, F565);
    level_pair(SYS, 128, F565, VMEM, 64, F565);
    for (f = 0; f < 2; f++) {
        int form = f ? FP8 : F565;
        put("- a chain of 4 in video memory, %s\r\n", named[form]);
        for (i = 0; i < 4; i++)
            s[i] = mip(128 >> i, form, VMEM, 0);
        if (!s[0] || !s[1] || !s[2] || !s[3]) {
            drop(s, 4);
            continue;
        }
        for (i = 1; i < 4; i++)
            attach("chain", s[i - 1], s[i]);
        for (i = 0; i < 4; i++)
            say("level", s[i]);
        attach("the last to the first", s[0], s[3]);
        attach("the first to the last", s[3], s[0]);
        detach("3 from 2", s[1], s[2]);
        for (i = 0; i < 4; i++)
            say("level", s[i]);
        attach("3 to 2 again", s[1], s[2]);
        put("release 1: %d\r\n", IDirectDrawSurface_Release(s[0]));
        s[0] = 0;
        for (i = 1; i < 4; i++)
            say("level", s[i]);
        drop(s, 4);
    }
    put("- with a complex mipmap in video memory\r\n");
    s[0] = mip(128, F565, VMEM, 2);
    s[1] = mip(32, F565, VMEM, 0);
    s[3] = mip(256, F565, VMEM, 0);
    if (s[0] && s[1] && s[3]) {
        s[2] = next(s[0], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        attach("a 32x32 to its last level", s[2], s[1]);
        say("top", s[0]);
        say("level", s[2]);
        walk(s[0]);
        attach("a 32x32 to its top", s[0], s[1]);
        attach("its top to a 256x256", s[3], s[0]);
        walk(s[3]);
        detach("its level from its top", s[0], s[2]);
        detach("the 32x32 from its last level", s[2], s[1]);
        say("top", s[0]);
    }
    drop(s, 4);
}

/* What Lock of a surface gives. `bytes` reads DEADBEEF where it fails. */
static HRESULT lock_result(IDirectDrawSurface4 *a)
{
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface4_Lock(a, NULL, &d, DDLOCK_WAIT, NULL);
    if (SUCCEEDED(hr))
        IDirectDrawSurface4_Unlock(a, NULL);
    return hr;
}

/* Every level of a chain of `n` from `w`, each byte set to its own
   value, or the first byte of each written to the log. */
static void chain_bytes(IDirectDrawSurface *a, int set)
{
    HRESULT hr;
    int i;
    if (!set)
        put("  first bytes:");
    IDirectDrawSurface_AddRef(a);
    for (i = 0; a && i < 8; i++) {
        IDirectDrawSurface *n;
        IDirectDrawSurface4 *b = 0;
        IDirectDrawSurface_QueryInterface(a, &IID_IDirectDrawSurface4, (void **)&b);
        if (set)
            bytes(b, set == 1 ? 0x11 * (i + 1) : 0);
        else if (hr = lock_result(b))
            put(" Lock %08X", hr);
        else
            put(" %02X", bytes(b, -1) & 0xFF);
        IDirectDrawSurface4_Release(b);
        n = next(a, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        IDirectDrawSurface_Release(a);
        a = n;
    }
    if (!set)
        put("\r\n");
}

/* The first dword of every level of a chain, read from a
   copy that Blt makes of it in system memory: a driver may keep a
   texture's pixels where Lock doesn't give them. */
static void chain_blitted(IDirectDrawSurface *a)
{
    HRESULT hr;
    int i;
    put("  first dwords of copies:");
    IDirectDrawSurface_AddRef(a);
    for (i = 0; a && i < 8; i++) {
        IDirectDrawSurface *n, *copy = 0;
        IDirectDrawSurface4 *b = 0;
        DDSURFACEDESC d;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        IDirectDrawSurface_GetSurfaceDesc(a, &d);
        d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
        d.ddsCaps.dwCaps = PLAIN;
        IDirectDraw_CreateSurface(dd, &d, &copy, NULL);
        if (copy) {
            IDirectDrawSurface_QueryInterface(copy, &IID_IDirectDrawSurface4, (void **)&b);
            hr = IDirectDrawSurface_Blt(copy, NULL, a, NULL, DDBLT_WAIT, NULL);
            if (hr)
                put(" %08X", hr);
            else
                put(" %08X", bytes(b, -1));
            IDirectDrawSurface4_Release(b);
            IDirectDrawSurface_Release(copy);
        } else
            put(" no copy");
        n = next(a, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        IDirectDrawSurface_Release(a);
        a = n;
    }
    put("\r\n");
}

/* The path that Panzer Commander takes: levels made one by one in system
   memory, each with a palette, attached, and loaded into a complex
   mipmap in video memory with a palette at its top. */
static void game_loads(void)
{
    static const struct { int f, levels, from, to; DWORD where; } c[] = {
        {FP8, 4, 4, 1, VMEM}, {FP8, 4, 1, 1, VMEM}, {FP8, 4, 4, 0, VMEM}, {FP8, 4, 0, 1, VMEM},
        {FP8, 4, 4, 4, VMEM}, {F565, 4, 0, 0, VMEM}, {F4444, 4, 0, 0, VMEM},
        {FP8, 3, 4, 1, VMEM}, {FP8, 2, 4, 1, VMEM}, {F565, 2, 0, 0, VMEM}, {FP8, 4, 4, 1, SYS},
    };
    HRESULT hr;
    int i, j, attached;
    put("-- Load of 4 attached levels into a mipmap of n\r\n");
    for (attached = 0; attached < 2; attached++)
        for (j = 0; j < sizeof c / sizeof c[0]; j++) {
            IDirectDrawSurface *to[4] = {0}, *n;
            IDirectDrawPalette *p[8];
            IDirect3DTexture2 *x = 0, *y = 0;
            for (i = 0; i < 8; i++)
                p[i] = reds((BYTE)(0x10 * (i + 1)));
            for (i = 0; i < 4; i++) {
                s[i] = mip(128 >> i, c[j].f, SYS, 0);
                if (i && s[i] && s[i - 1])
                    IDirectDrawSurface_AddAttachedSurface(s[i - 1], s[i]);
                if (i < c[j].from && s[i])
                    IDirectDrawSurface_SetPalette(s[i], p[i]);
            }
            put("%s, ", named[c[j].f]);
            put("%d levels caps %08X, ", c[j].levels, c[j].where);
            put("%s, palettes on %d to %d:", attached ? "attached" : "complex", c[j].from, c[j].to);
            if (attached)
                for (i = 0; i < c[j].levels; i++) {
                    to[i] = mip(128 >> i, c[j].f, c[j].where, 0);
                    if (i && to[i] && to[i - 1])
                        IDirectDrawSurface_AddAttachedSurface(to[i - 1], to[i]);
                }
            else {
                to[0] = mip(128, c[j].f, c[j].where, c[j].levels);
                for (i = 1; i < c[j].levels && to[i - 1]; i++)
                    to[i] = next(to[i - 1], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
            }
            if (s[0] && to[0]) {
                for (i = 0; i < c[j].to; i++)
                    if (to[i])
                        put(" %08X", IDirectDrawSurface_SetPalette(to[i], p[4 + i]));
                chain_bytes(s[0], 1);
                chain_bytes(to[0], 2);
                put("\r\n  before,");
                chain_bytes(to[0], 0);
                IDirectDrawSurface_QueryInterface(s[0], &IID_IDirect3DTexture2, (void **)&x);
                IDirectDrawSurface_QueryInterface(to[0], &IID_IDirect3DTexture2, (void **)&y);
                hr = x && y ? IDirect3DTexture2_Load(y, x) : E_NOINTERFACE;
                put("  Load %08X\r\n", hr);
                chain_bytes(to[0], 0);
                chain_blitted(to[0]);
                if (c[j].f == FP8)
                    for (i = 0; i < c[j].levels; i++) {
                        IDirectDrawSurface4 *b = 0;
                        n = to[i];
                        if (!n)
                            continue;
                        IDirectDrawSurface_QueryInterface(n, &IID_IDirectDrawSurface4, (void **)&b);
                        palette_of("a level", b);
                        IDirectDrawSurface4_Release(b);
                    }
            } else
                put(" not made\r\n");
            if (x)
                IDirect3DTexture2_Release(x);
            if (y)
                IDirect3DTexture2_Release(y);
            for (i = 3; i >= 0; i--) {
                if (to[i])
                    IDirectDrawSurface_Release(to[i]);
            }
            drop(s, 4);
            for (i = 0; i < 8; i++)
                IDirectDrawPalette_Release(p[i]);
        }
}

/* Load of two attached levels of other formats than the destination's
   into a complex mipmap in video memory. The system memory cases are in
   ddmip3.c. DXT1 isn't here: with 3dfx's driver 4.11.01.1151 Load of it
   fails with DDERR_EXCEPTION, and a later CreateSurface never returns. */
static void video_loads(void)
{
    static const int f[][3] = {
        {F565, F565, F565},    {F565, F4444, F565},   {F4444, F4444, F565}, {F1555, F1555, F565},
        {F565, F565, F1555},   {F555, F555, F1555},   {F4444, F4444, F1555}, {F565, F565, F4444},
        {F1555, F1555, F4444}, {F8888, F8888, F565},  {F8888, F8888, F4444}, {FP8, FP8, F565},
        {FP8, F565, FP8},      {F565, F565, FP8},     {FP8, F565, F565},     {FP8, FP8, FP8},
    };
    int i, j, pal;
    put("-- Load between formats into video memory\r\n");
    for (i = 0; i < sizeof f / sizeof f[0]; i++)
        for (pal = 0; pal < (f[i][0] == FP8 || f[i][2] == FP8 ? 4 : 1); pal++) {
            IDirect3DTexture2 *x = 0, *y = 0;
            IDirectDrawSurface *to;
            IDirectDrawPalette *p[2];
            p[0] = reds(0x10);
            p[1] = reds(0x20);
            put("%s and ", named[f[i][0]]);
            put("%s into ", named[f[i][1]]);
            put("%s, palettes %d %d:", named[f[i][2]], pal & 1, pal >> 1);
            s[0] = mip(64, f[i][0], SYS, 0);
            s[1] = mip(32, f[i][1], SYS, 0);
            to = mip(64, f[i][2], VMEM, 2);
            if (s[0] && s[1] && to) {
                put(" attach %08X", IDirectDrawSurface_AddAttachedSurface(s[0], s[1]));
                for (j = 0; j < 2; j++) {
                    IDirectDrawSurface4 *b = 0;
                    IDirectDrawSurface_QueryInterface(s[j], &IID_IDirectDrawSurface4, (void **)&b);
                    bytes(b, j ? 0x22 : 0x11);
                    IDirectDrawSurface4_Release(b);
                }
                if (pal & 1)
                    put(" %08X", IDirectDrawSurface_SetPalette(s[0], p[0]));
                if (pal & 2)
                    put(" %08X", IDirectDrawSurface_SetPalette(to, p[1]));
                IDirectDrawSurface_QueryInterface(s[0], &IID_IDirect3DTexture2, (void **)&x);
                IDirectDrawSurface_QueryInterface(to, &IID_IDirect3DTexture2, (void **)&y);
                put(" Load %08X\r\n", x && y ? IDirect3DTexture2_Load(y, x) : E_NOINTERFACE);
                chain_blitted(to);
            } else
                put(" not made\r\n");
            if (x)
                IDirect3DTexture2_Release(x);
            if (y)
                IDirect3DTexture2_Release(y);
            if (to)
                IDirectDrawSurface_Release(to);
            drop(s, 2);
            IDirectDrawPalette_Release(p[0]);
            IDirectDrawPalette_Release(p[1]);
        }
}

/* Two textures in video memory. */
static void video_textures(void)
{
    static const int f[] = {F565, F4444, FP8};
    int i, j;
    put("-- two textures in video memory\r\n");
    for (i = 0; i < 3; i++)
        for (j = 0; j < 3; j++) {
            DDSURFACEDESC d;
            IDirectDrawSurface **o;
            zero(&d, sizeof d);
            for (o = s; o < s + 2; o++) {
                int form = o == s ? f[i] : f[j];
                d.dwSize = sizeof d;
                d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
                d.dwWidth = d.dwHeight = 64;
                d.ddsCaps.dwCaps = VMEM | DDSCAPS_TEXTURE;
                format(&d.ddpfPixelFormat, form == FP8 ? P8 : form == F565 ? R565 : A4444);
                *o = 0;
                IDirectDraw_CreateSurface(dd, &d, o, NULL);
            }
            put("%s <- ", named[f[i]]);
            put("%s\r\n", named[f[j]]);
            if (s[0] && s[1]) {
                fill8(s[0], 0x11);
                fill8(s[1], 0x22);
                attach("1 <- 2", s[0], s[1]);
                state_of(2);
                flip("1", 0, 0, 2);
                flip("1", 0, 0, 2);
                flip("1", 0, 0, 2);
                detach("2 from 1", s[0], s[1]);
                state_of(2);
            } else
                put("not made\r\n");
            drop(s, 2);
        }
}

static void counts_of(int n)
{
    int i;
    put("  refs");
    for (i = 0; i < n; i++)
        put(" %d", s[i] ? refs(s[i]) : -1);
    put("\r\n");
}

/* The references after each step, on chains of plain surfaces. */
static void references(DWORD caps)
{
    put("-- references, caps %08X\r\n", caps);
    four(caps, R565, R565);
    if (!s[0] || !s[1] || !s[2] || !s[3]) {
        drop(s, 4);
        return;
    }
    counts_of(4);
    attach("1 <- 2", s[0], s[1]), counts_of(4);
    attach("2 <- 3", s[1], s[2]), counts_of(4);
    attach("3 <- 4", s[2], s[3]), counts_of(4);
    detach("4 from 3", s[2], s[3]), counts_of(4);
    attach("3 <- 4", s[2], s[3]), counts_of(4);
    detach("4 from 3", s[2], s[3]), counts_of(4);
    detach("3 from 2", s[1], s[2]), counts_of(4);
    detach("2 from 1", s[0], s[1]), counts_of(4);
    gone(4);
    put("- the middle one first\r\n");
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 3", s[1], s[2]);
    attach("3 <- 4", s[2], s[3]), counts_of(4);
    detach("3 from 2", s[1], s[2]), counts_of(4);
    enumerated(4);
    detach("4 from 2", s[1], s[3]), counts_of(4);
    detach("2 from 1", s[0], s[1]), counts_of(4);
    gone(4);
    put("- the first one first\r\n");
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 3", s[1], s[2]), counts_of(4);
    detach("2 from 1", s[0], s[1]), counts_of(4);
    enumerated(4);
    detach("3 from 1", s[0], s[2]), counts_of(4);
    gone(4);
    put("- the front one released\r\n");
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 3", s[1], s[2]);
    put("release: %d\r\n", IDirectDrawSurface_Release(s[0]));
    s[0] = s[3];
    s[3] = 0;
    counts_of(3);
    enumerated(3);
    gone(3);
}

/* Links that CreateSurface made. */
static void made_links(void)
{
    static const DWORD kinds[] = {SYS, VMEM};
    HRESULT hr;
    int i;
    for (i = 0; i < 2; i++) {
        put("-- a complex mipmap of 3 levels, caps %08X\r\n", kinds[i]);
        s[0] = mip(64, F565, kinds[i], 3);
        if (!s[0])
            continue;
        s[1] = next(s[0], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        s[2] = next(s[1], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        counts_of(3);
        detach("2 from 1", s[0], s[1]);
        detach("3 from 2", s[1], s[2]);
        detach("1 from 2", s[1], s[0]);
        detach("1 from 3", s[2], s[0]);
        detach("3 from 1", s[0], s[2]);
        attach("2 to 1", s[0], s[1]);
        attach("1 to 2", s[1], s[0]);
        listed(3);
        counts_of(3);
        IDirectDrawSurface_Release(s[2]);
        IDirectDrawSurface_Release(s[1]);
        put("release 1: %d\r\n", IDirectDrawSurface_Release(s[0]));
        s[0] = s[1] = s[2] = 0;
    }
    put("-- a complex front buffer of 2 buffers, off the screen\r\n");
    for (i = 0; i < 2; i++) {
        DDSURFACEDESC d;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_BACKBUFFERCOUNT;
        d.dwWidth = d.dwHeight = 64;
        d.dwBackBufferCount = 2;
        d.ddsCaps.dwCaps = DDSCAPS_COMPLEX | DDSCAPS_FLIP | DDSCAPS_OFFSCREENPLAIN | kinds[i];
        put("CreateSurface %08X\r\n", IDirectDraw_CreateSurface(dd, &d, &s[0], NULL));
        if (!s[0])
            continue;
        s[1] = next(s[0], BACK, &hr);
        s[2] = s[1] ? next(s[1], DDSCAPS_FLIP, &hr) : 0;
        buffers(3);
        if (s[1] && s[2]) {
            enumerated(3);
            detach("2 from 1", s[0], s[1]);
            detach("3 from 2", s[1], s[2]);
            detach("1 from 3", s[2], s[0]);
            detach("1 from 2", s[1], s[0]);
        }
        drop(s + 1, 2);
        drop(s, 1);
    }
}

/* The pixel that the screen shows at its corner. */
static void screen(const char *when)
{
    HDC dc = GetDC(0);
    put("  the screen %s:", when);
    put(" %06X\r\n", GetPixel(dc, 0, 0));
    ReleaseDC(0, dc);
}

/* A primary surface (1) behind another surface (2), over several flips,
   with three surfaces too, and what is left when they are apart. Each
   picture stays for `hold` ms, to be seen. The flips come to a whole
   number of rounds: after an odd number, surfaces made later shared
   memory. */
static void behind(const char *mode, DWORD hold)
{
    int i, n;
    for (n = 2; n < 4; n++) {
        put("- the primary (1) behind another surface (2), %s, ", mode);
        put("%d in the chain\r\n", n);
        s[0] = primary(0);
        s[1] = screen_sized(VID);
        s[2] = n > 2 ? screen_sized(VID) : 0;
        if (!s[0] || !s[1] || n > 2 && !s[2]) {
            drop(s, 3);
            continue;
        }
        for (i = 0; i < n; i++)
            fill(s[i], (WORD)(0x1111 * (i + 1)));
        screen("before");
        attach("2 <- 1", s[1], s[0]);
        if (n > 2)
            attach("1 <- 3", s[0], s[2]);
        buffers(n);
        enumerated(n);
        counts_of(n);
        for (i = 0; i < 4; i++) {
            flip_to("2", s[1], 0);
            colours(n);
            screen("then");
            Sleep(hold);
        }
        fill(s[0], 0x5555);
        put("1 filled with 5555\r\n");
        colours(n);
        screen("then");
        fill(s[1], 0x6666);
        put("2 filled with 6666\r\n");
        colours(n);
        screen("then");
        Sleep(hold);
        for (i = 4; i < 2 * n + (n & 1 ? 0 : 2); i++) {
            flip_to("2", s[1], 0);
            colours(n);
            screen("then");
            Sleep(hold);
        }
        detach("1 from 2", s[1], s[0]);
        colours(n);
        screen("then");
        buffers(n);
        gone(n);
        s[0] = s[1] = s[2] = 0;
        screen("at the end");
    }
}

/* Two depths over several flips, each surface written to in between. */
static void depths_over_flips(DWORD caps)
{
    int i;
    put("-- two depths, caps %08X\r\n", caps);
    for (i = 0; i < 2; i++) {
        four(caps, i ? R565 : P8, i ? P8 : R565);
        if (s[0] && s[1]) {
            attach("1 <- 2", s[0], s[1]);
            attach("2 <- 3", s[1], s[2]);
            flip("1", 0, 0, 3);
            flip("1", 0, 0, 3);
            flip("1", 0, 0, 3);
            flip("1 to 3", 0, s[2], 3);
            detach("3 from 2", s[1], s[2]);
            detach("2 from 1", s[0], s[1]);
            state_of(3);
        }
        drop(s, 4);
    }
}

/* SetSurfaceDesc with the program's memory, `pitch` bytes a row. */
static void own_memory(const char *what, IDirectDrawSurface *a, WORD v, int w, int h, int pitch)
{
    static WORD memory[128 * 128];
    IDirectDrawSurface3 *a3 = 0;
    DDSURFACEDESC d;
    HRESULT hr;
    int i;
    for (i = 0; i < 128 * 128; i++)
        memory[i] = v;
    IDirectDrawSurface_QueryInterface(a, &IID_IDirectDrawSurface3, &a3);
    put("SetSurfaceDesc of %s, %dx%d pitch %d:", what, w, h, pitch);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_WIDTH | DDSD_HEIGHT | DDSD_PITCH | DDSD_LPSURFACE | DDSD_PIXELFORMAT;
    d.dwWidth = w;
    d.dwHeight = h;
    d.lPitch = pitch;
    d.lpSurface = memory;
    format(&d.ddpfPixelFormat, R565);
    hr = a3 ? IDirectDrawSurface3_SetSurfaceDesc(a3, &d, 0) : E_NOINTERFACE;
    put(" %08X\r\n", hr);
    if (a3)
        IDirectDrawSurface3_Release(a3);
}

static void own_memories(void)
{
    IDirectDrawSurface *copy = 0;
    HRESULT hr;
    put("-- SetSurfaceDesc before a flip\r\n");
    four(PLAIN, R565, R565);
    own_memory("2", s[1], 0x7777, 64, 64, 160);
    attach("1 <- 2", s[0], s[1]);
    state_of(2);
    flip("1", 0, 0, 2);
    flip("1", 0, 0, 2);
    flip("1", 0, 0, 2);
    detach("2 from 1", s[0], s[1]);
    state_of(2);
    own_memory("1", s[0], 0x7777, 64, 64, 128);
    own_memory("2", s[1], 0x7777, 64, 64, 128);
    drop(s, 4);
    put("- the original of a duplicate, and the duplicate\r\n");
    four(PLAIN, R565, R565);
    put("DuplicateSurface %08X\r\n", IDirectDraw_DuplicateSurface(dd, s[0], &copy));
    if (copy) {
        own_memory("the original", s[0], 0x7777, 64, 64, 128);
        own_memory("the duplicate", copy, 0x7777, 64, 64, 128);
        put("release the duplicate: %d\r\n", IDirectDrawSurface_Release(copy));
        own_memory("the original after it", s[0], 0x7777, 64, 64, 128);
    }
    drop(s, 4);
    put("- a complex mipmap\r\n");
    s[0] = mip(64, F565, SYS, 2);
    s[1] = next(s[0], DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
    own_memory("its top, the same size", s[0], 0x7777, 64, 64, 128);
    own_memory("its level, the same size", s[1], 0x7777, 32, 32, 64);
    own_memory("its level, a larger size", s[1], 0x7777, 64, 64, 128);
    own_memory("its top, a smaller size", s[0], 0x7777, 16, 16, 32);
    walk(s[0]);
    state_of(2);
    drop(s + 1, 1);
    drop(s, 1);
}

static void exclusive4(HWND hwnd)
{
    put("-- exclusive mode\r\n");
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    put("SetCooperativeLevel %08X\r\n",
        IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    put("SetDisplayMode %08X\r\n", IDirectDraw_SetDisplayMode(dd, 640, 480, 16));
    behind("exclusive mode", 2000);
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
}

/* Two mipmaps of one size, each attached to the other, in a thread that
   the process doesn't wait for longer than 10 s. */
static DWORD WINAPI ring(void *unused)
{
    s[0] = make(64, 64, R565, MIP, 0);
    s[1] = make(64, 64, R565, MIP, 0);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 1", s[1], s[0]);
    put("described\r\n");
    say("1", s[0]);
    say("2", s[1]);
    detach("2 from 1", s[0], s[1]);
    say("1", s[0]);
    say("2", s[1]);
    return 0;
}

static void ring_with_watchdog(void)
{
    DWORD id, r;
    HANDLE t;
    put("-- two mipmaps of one size in a ring\r\n");
    t = CreateThread(0, 0, ring, 0, 0, &id);
    r = WaitForSingleObject(t, 10000);
    put(r == WAIT_TIMEOUT ? "the last call didn't return in 10 s\r\n" : "all returned\r\n");
}

#ifndef WITHOUT_START4
static void process(const char *part)
{
    char line[64];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    wsprintfA(line, "C:\\PRB\\DDMIP4.EXE %s", part);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    if (CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi))
        WaitForSingleObject(pi.hProcess, 120000);
}

static int part_is(const char *part)
{
    const char *line = GetCommandLineA();
    int n = lstrlenA(line), k = lstrlenA(part);
    return n > k && !lstrcmpiA(line + n - k, part);
}

void start(void)
{
    int second = part_is("exclusive"), third = part_is("ring");
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    CREATE create = (CREATE)GetProcAddress(lib, "DirectDrawCreate");
    HWND hwnd;
    HRESULT hr;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA(LOG2, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                      second || third ? OPEN_ALWAYS : CREATE_ALWAYS, 0, 0);
    hwnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "DDMIP4", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create ? create(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (FAILED(hr)) {
        put("done\r\n");
        ExitProcess(1);
    }
    if (second) {
        exclusive4(hwnd);
        ExitProcess(0);
    }
    IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
    if (third) {
        ring_with_watchdog();
        ExitProcess(0);
    }
    IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    if (dd4) {
        video_levels();
        game_loads();
        video_loads();
    }
    video_textures();
    references(PLAIN);
    references(VID);
    if (dd4)
        made_links();
    depths_over_flips(PLAIN);
    if (dd4)
        own_memories();
    behind("a window", 2000);
    IDirectDraw_Release(dd);
    process("exclusive");
    process("ring");
    put("done\r\n");
    ExitProcess(0);
}
#endif

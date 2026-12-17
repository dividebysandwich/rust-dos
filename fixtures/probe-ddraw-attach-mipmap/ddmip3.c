/* DDMIP3.EXE: more cases, with the helpers of ddmip.c and ddmip2.c:
   chains of three the other way round, a flipping mipmap whose level has
   a back buffer too, two attached surfaces that fit one request, a
   primary surface behind another, in a window and with a back buffer of
   its own, surfaces made as back buffers, buffers released once too
   often, more formats for Load, and Load into video memory where the
   card has textures there. Writes C:\PRB\DDMIP3.TXT. */
#ifndef LOG2
#define LOG2 "C:\\PRB\\DDMIP3.TXT"
#endif
#define WITHOUT_START
#include "ddmip2.c"

#define VMEM DDSCAPS_VIDEOMEMORY
#define BACK DDSCAPS_BACKBUFFER

static void chain_of_three(DWORD caps)
{
    put("-- a chain of three, caps %08X\r\n", caps);
    four(caps, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 3", s[1], s[2]);
    attach("2 <- 1", s[1], s[0]);
    attach("3 <- 2", s[2], s[1]);
    attach("3 <- 1", s[2], s[0]);
    attach("1 <- 3", s[0], s[2]);
    attach("1 <- 1", s[0], s[0]);
    detach("1 from 2", s[1], s[0]);
    detach("2 from 3", s[2], s[1]);
    detach("1 from 3", s[2], s[0]);
    detach("3 from 1", s[0], s[2]);
    enumerated(3);
    gone(4);
}

/* Four surfaces: a mipmap, its level, and a back buffer of each. */
static void flipping_mipmap(void)
{
    int i;
    put("-- a mipmap and its level with a back buffer each\r\n");
    s[0] = make(64, 64, R565, MIP, 0);
    s[1] = make(32, 32, R565, MIP, 0);
    s[2] = make(64, 64, R565, TEX, 0);
    s[3] = make(32, 32, R565, TEX, 0);
    for (i = 0; i < 4; i++)
        fill(s[i], (WORD)(0x1111 * (i + 1)));
    attach("mip 1 <- mip 2", s[0], s[1]);
    attach("mip 1 <- texture 3", s[0], s[2]);
    enumerated(3);
    listed(3);
    flip("1, its level has no back buffer", 0, 0, 4);
    attach("mip 2 <- texture 4", s[1], s[3]);
    state_of(4);
    flip("1", 0, 0, 4);
    flip("1 to 3", 0, s[2], 4);
    flip("2", 1, 0, 4);
    walk(s[0]);
    gone(4);
    put("- three levels, the first two with a back buffer\r\n");
    s[0] = make(64, 64, R565, MIP, 0);
    s[1] = make(32, 32, R565, MIP, 2);
    s[2] = make(64, 64, R565, TEX, 0);
    s[3] = make(32, 32, R565, TEX, 0);
    for (i = 0; i < 4; i++)
        fill(s[i], (WORD)(0x1111 * (i + 1)));
    attach("mip 1 <- mip 2, complex, of 2 levels", s[0], s[1]);
    attach("mip 1 <- texture 3", s[0], s[2]);
    attach("mip 2 <- texture 4", s[1], s[3]);
    flip("1", 0, 0, 4);
    gone(4);
}

/* The caps and the back buffer count a description has. */
static void buffers(int n)
{
    int i;
    for (i = 0; i < n; i++) {
        DDSURFACEDESC d;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        if (!s[i])
            continue;
        IDirectDrawSurface_GetSurfaceDesc(s[i], &d);
        put("  surface %d: caps %08X", i + 1, d.ddsCaps.dwCaps);
        put(", BACKBUFFERCOUNT %s %d\r\n", d.dwFlags & DDSD_BACKBUFFERCOUNT ? "set" : "not set",
            d.dwBackBufferCount);
    }
}

static void flip_to(const char *what, IDirectDrawSurface *a, IDirectDrawSurface *b)
{
    put("Flip %s:", what);
    put(" %08X\r\n", IDirectDrawSurface_Flip(a, b, DDFLIP_WAIT));
}

/* Which surface the screen's first pixel comes from: each surface is
   filled with its number first. */
static void colours(int n)
{
    int i;
    for (i = 0; i < n; i++) {
        DDSURFACEDESC d;
        HRESULT hr;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        hr = IDirectDrawSurface_Lock(s[i], NULL, &d, DDLOCK_WAIT, NULL);
        put("  surface %d: ", i + 1);
        if (FAILED(hr))
            put("Lock %08X\r\n", hr);
        else {
            put("%04X\r\n", *(WORD *)d.lpSurface);
            IDirectDrawSurface_Unlock(s[i], NULL);
        }
    }
}

static IDirectDrawSurface *depth_buffer(int w, int h, DWORD caps)
{
    IDirectDrawSurface *z = 0;
    DDSURFACEDESC d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH;
    d.dwWidth = w;
    d.dwHeight = h;
    d.dwZBufferBitDepth = 16;
    d.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | caps;
    hr = IDirectDraw_CreateSurface(dd, &d, &z, NULL);
    if (FAILED(hr))
        put("depth buffer caps %08X %08X\r\n", d.ddsCaps.dwCaps, hr);
    return z;
}

/* A depth buffer on `a`, in video and in system memory, of a's size and
   of another, then a second one, and back off. */
static void depth_on(const char *what, IDirectDrawSurface *a, int w, int h)
{
    static const DWORD memory[] = {VMEM, SYS};
    int i;
    if (!a)
        return;
    for (i = 0; i < 2; i++) {
        IDirectDrawSurface *z = depth_buffer(w, h, memory[i]);
        IDirectDrawSurface *z2 = depth_buffer(w, h, memory[i]);
        IDirectDrawSurface *half = depth_buffer(w / 2, h / 2, memory[i]);
        put("%s, a depth buffer in ", what);
        put("%s memory\r\n", i ? "system" : "video");
        if (half) {
            attach("  surface <- one of half the size", a, half);
            detach("  detach it", a, half);
        }
        if (z && z2) {
            IDirectDrawSurface *found;
            HRESULT hr;
            attach("  surface <- 1", a, z);
            attach("  surface <- 1 again", a, z);
            attach("  surface <- 2", a, z2);
            attach("  1 <- surface", z, a);
            say("surface", a);
            say("1", z);
            found = next(a, DDSCAPS_ZBUFFER, &hr);
            put("  GetAttachedSurface %08X", hr);
            put(" is %s\r\n", found == z ? "1" : found ? "another" : "none");
            if (found)
                IDirectDrawSurface_Release(found);
            detach("  surface from 1", z, a);
            detach("  2 from surface", a, z2);
            detach("  1 from surface", a, z);
            detach("  1 from surface again", a, z);
            say("surface", a);
            say("1", z);
        }
        if (z)
            IDirectDrawSurface_Release(z);
        if (z2)
            IDirectDrawSurface_Release(z2);
        if (half)
            IDirectDrawSurface_Release(half);
    }
}

static void depth_buffers(const char *mode, int w, int h)
{
    IDirectDrawSurface *a, *b;
    HRESULT hr;
    put("-- depth buffers, %s\r\n", mode);
    a = primary(0);
    depth_on("the primary surface", a, w, h);
    if (a)
        IDirectDrawSurface_Release(a);
    a = screen_sized(VID | DDSCAPS_3DDEVICE);
    depth_on("a render target in video memory", a, 640, 480);
    if (a)
        IDirectDrawSurface_Release(a);
    a = screen_sized(PLAIN | DDSCAPS_3DDEVICE);
    depth_on("a render target in system memory", a, 640, 480);
    if (a)
        IDirectDrawSurface_Release(a);
    if (mode[0] != 'e')
        return;
    a = primary(1);
    if (!a)
        return;
    b = next(a, BACK, &hr);
    depth_on("a flipping back buffer", b, w, h);
    depth_on("its primary surface", a, w, h);
    b ? IDirectDrawSurface_Release(b) : 0;
    IDirectDrawSurface_Release(a);
}

static void primaries(const char *mode)
{
    static const DWORD kinds[] = {PLAIN, BACK | SYS, VID, VMEM | BACK};
    int i, j, k;
    /* The primary surface first, then behind the other one. */
    for (k = 0; k < 8; k++) {
        i = k % 4;
        j = k / 4;
        put("- %s, ", mode);
        put("caps %08X\r\n", kinds[i]);
        do {
            s[0] = primary(0);
            s[1] = screen_sized(kinds[i]);
            if (!s[0] || !s[1]) {
                if (s[0])
                    IDirectDrawSurface_Release(s[0]);
                if (s[1])
                    IDirectDrawSurface_Release(s[1]);
                continue;
            }
            fill(s[0], 0x1111);
            fill(s[1], 0x2222);
            if (j) {
                attach("2 <- primary", s[1], s[0]);
                buffers(2);
                flip_to("2", s[1], 0);
                colours(2);
                flip_to("the primary", s[0], 0);
                colours(2);
                detach("detach the primary from 2", s[1], s[0]);
            } else {
                attach("primary <- 2", s[0], s[1]);
                buffers(2);
                flip_to("the primary", s[0], 0);
                colours(2);
                flip_to("the primary to itself", s[0], s[0]);
                colours(2);
                detach("detach 2 from the primary", s[0], s[1]);
            }
            buffers(2);
            gone(2);
        } while (0);
    }
}

/* Two surfaces, the first made as a back buffer. */
static void back_pair(DWORD a, DWORD b)
{
    s[0] = screen_sized(a);
    s[1] = screen_sized(b);
    if (s[0] && s[1]) {
        fill(s[0], 0x1111);
        fill(s[1], 0x2222);
        attach("1 <- 2", s[0], s[1]);
        buffers(2);
        flip_to("1", s[0], 0);
        colours(2);
        detach("detach 2 from 1", s[0], s[1]);
        buffers(2);
    }
    if (s[0])
        IDirectDrawSurface_Release(s[0]);
    if (s[1])
        IDirectDrawSurface_Release(s[1]);
}

static void exclusive(HWND hwnd)
{
    HRESULT hr;
    int i;
    put("-- exclusive mode\r\n");
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    put("SetCooperativeLevel %08X\r\n",
        IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    put("SetDisplayMode %08X\r\n", IDirectDraw_SetDisplayMode(dd, 640, 480, 16));
    depth_buffers("exclusive mode", 640, 480);
    put("- a primary surface with two attached\r\n");
    s[0] = primary(0);
    s[1] = screen_sized(VID);
    s[2] = screen_sized(VID);
    if (s[0] && s[1] && s[2]) {
        attach("primary <- 2", s[0], s[1]);
        attach("primary <- 3", s[0], s[2]);
        buffers(3);
        enumerated(3);
        listed(3);
    }
    gone(3);

    for (i = 1; i < 3; i++) {
        put("- a primary surface made with %d buffers\r\n", i);
        s[0] = primary(i);
        if (!s[0])
            continue;
        s[1] = next(s[0], BACK, &hr);
        s[2] = i > 1 ? next(s[1], DDSCAPS_FLIP, &hr) : 0;
        buffers(i + 1);
        enumerated(i + 1);
        listed(i + 1);
        flip_to("the primary to itself", s[0], s[0]);
        if (s[2])
            IDirectDrawSurface_Release(s[2]);
        IDirectDrawSurface_Release(s[1]);
        IDirectDrawSurface_Release(s[0]);
    }

    put("- surfaces made as back buffers\r\n");
    back_pair(SYS | BACK, SYS | BACK);
    primaries("exclusive mode");
    back_pair(VMEM | BACK, VID);
    back_pair(VMEM | BACK, VMEM | BACK);
    put("- the last cases are over\r\n");
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
}

/* The second or the third buffer of three released once too often. */
static void one_gone(int which)
{
    int i, left = which == 1 ? 2 : 1;
    put("-- buffer %d of a chain of three released twice\r\n", which + 1);
    four(PLAIN, R565, R565);
    attach("1 <- 2", s[0], s[1]);
    attach("2 <- 3", s[1], s[2]);
    for (i = 0; i < 2; i++)
        put("release: %d\r\n", IDirectDrawSurface_Release(s[which]));
    s[which] = s[3];
    s[3] = 0;
    say("1", s[0]);
    say("the other", s[left]);
    flip_to("1", s[0], 0);
    pixels(s[0]);
    pixels(s[left]);
    detach("detach the other from 1", s[0], s[left]);
    attach("1 <- 4", s[0], s[which]);
    say("1", s[0]);
    flip_to("1", s[0], 0);
    gone(3);
}

/* Load of two attached levels into a complex mipmap of two. */
enum { F565, F555, F1555, F4444, F888, F8888, FDXT1, FP8 };
static const char *named[] = {"565", "555", "1555", "4444", "888", "8888", "DXT1", "P8"};

static IDirectDrawSurface4 *level(int w, int f, DWORD caps, int levels)
{
    static const DWORD m[][5] = {
        {16, 0xF800, 0x7E0, 0x1F, 0},           {16, 0x7C00, 0x3E0, 0x1F, 0},
        {16, 0x7C00, 0x3E0, 0x1F, 0x8000},      {16, 0xF00, 0xF0, 0xF, 0xF000},
        {32, 0xFF0000, 0xFF00, 0xFF, 0},        {32, 0xFF0000, 0xFF00, 0xFF, 0xFF000000},
    };
    IDirectDrawSurface4 *a = 0;
    DDSURFACEDESC2 d;
    DDPIXELFORMAT *p = &d.ddpfPixelFormat;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = d.dwHeight = w;
    d.ddsCaps.dwCaps = caps | DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;
    if (levels) {
        d.dwFlags |= DDSD_MIPMAPCOUNT;
        d.dwMipMapCount = levels;
        d.ddsCaps.dwCaps |= DDSCAPS_COMPLEX;
    }
    p->dwSize = sizeof *p;
    if (f == FDXT1) {
        p->dwFlags = DDPF_FOURCC;
        p->dwFourCC = MAKEFOURCC('D', 'X', 'T', '1');
    } else if (f == FP8) {
        p->dwFlags = DDPF_RGB | DDPF_PALETTEINDEXED8;
        p->dwRGBBitCount = 8;
    } else {
        p->dwFlags = DDPF_RGB | (m[f][4] ? DDPF_ALPHAPIXELS : 0);
        p->dwRGBBitCount = m[f][0];
        p->dwRBitMask = m[f][1];
        p->dwGBitMask = m[f][2];
        p->dwBBitMask = m[f][3];
        p->dwRGBAlphaBitMask = m[f][4];
    }
    hr = IDirectDraw4_CreateSurface(dd4, &d, &a, NULL);
    if (FAILED(hr)) {
        put("CreateSurface %s", named[f]);
        put(" caps %08X %08X\r\n", d.ddsCaps.dwCaps, hr);
    }
    return a;
}

/* Every byte of a surface set to v, or with v -1 its first dword. */
static DWORD bytes(IDirectDrawSurface4 *a, int v)
{
    DDSURFACEDESC2 d;
    DWORD first = 0xDEADBEEF, x, y, wide, rows;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    if (FAILED(IDirectDrawSurface4_Lock(a, NULL, &d, DDLOCK_WAIT, NULL)))
        return first;
    if (v >= 0) {
        int dxt = d.ddpfPixelFormat.dwFlags & DDPF_FOURCC;
        wide = dxt ? d.dwWidth * 2 : d.dwWidth * d.ddpfPixelFormat.dwRGBBitCount / 8;
        rows = dxt ? d.dwHeight / 4 : d.dwHeight;
        if (dxt)
            d.lPitch = wide;
        for (y = 0; y < rows; y++)
            for (x = 0; x < wide; x++)
                ((BYTE *)d.lpSurface)[y * d.lPitch + x] = (BYTE)v;
    }
    first = *(DWORD *)d.lpSurface;
    IDirectDrawSurface4_Unlock(a, NULL);
    return first;
}

static void palette_of(const char *what, IDirectDrawSurface4 *a)
{
    IDirectDrawPalette *p = 0;
    HRESULT hr = IDirectDrawSurface4_GetPalette(a, &p);
    put("  palette of %s:", what);
    put(" %08X", hr);
    if (p) {
        PALETTEENTRY e;
        IDirectDrawPalette_GetEntries(p, 0, 1, 1, &e);
        put(" red %02X", e.peRed);
        IDirectDrawPalette_Release(p);
    }
    put("\r\n");
}

/* A source of formats `f` (with a palette on each level that `from` has a
   bit for) into a destination of format `g` in the memory of `where`. */
static void one_load(int f, int f2, int g, DWORD where, int small_, int from, int to)
{
    IDirectDrawSurface4 *a = level(64, f, SYS, 0), *b = level(small_, f2, SYS, 0);
    IDirectDrawSurface4 *c = level(64, g, where, 2), *n = 0;
    IDirectDrawPalette *p[3];
    IDirect3DTexture2 *x = 0, *y = 0;
    DDSCAPS2 want;
    HRESULT hr;
    int i;
    put("%s and ", named[f]);
    put("%s %dx%d into ", named[f2], small_, small_);
    put("%s, caps %08X, palettes %d %d:", named[g], where, from, to);
    for (i = 0; i < 3; i++)
        p[i] = reds((BYTE)(0x10 * (i + 1)));
    if (a && b && c) {
        zero(&want, sizeof want);
        want.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;
        IDirectDrawSurface4_GetAttachedSurface(c, &want, &n);
        IDirectDrawSurface4_AddAttachedSurface(a, b);
        bytes(a, 0x11);
        bytes(b, 0x22);
        bytes(c, 0);
        if (n)
            bytes(n, 0);
        if (from & 1)
            IDirectDrawSurface4_SetPalette(a, p[0]);
        if (from & 2)
            IDirectDrawSurface4_SetPalette(b, p[1]);
        if (to)
            IDirectDrawSurface4_SetPalette(c, p[2]);
        IDirectDrawSurface4_QueryInterface(c, &IID_IDirect3DTexture2, (void **)&x);
        IDirectDrawSurface4_QueryInterface(a, &IID_IDirect3DTexture2, (void **)&y);
        hr = x && y ? IDirect3DTexture2_Load(x, y) : E_NOINTERFACE;
        put(" %08X, pixels %08X %08X\r\n", hr, bytes(c, -1), n ? bytes(n, -1) : 0);
        if (g == FP8) {
            palette_of("the top", c);
            if (n)
                palette_of("the level", n);
        }
        if (x)
            IDirect3DTexture2_Release(x);
        if (y)
            IDirect3DTexture2_Release(y);
        if (n)
            IDirectDrawSurface4_Release(n);
    } else
        put(" not made\r\n");
    if (a)
        IDirectDrawSurface4_Release(a);
    if (b)
        IDirectDrawSurface4_Release(b);
    if (c)
        IDirectDrawSurface4_Release(c);
    for (i = 0; i < 3; i++)
        IDirectDrawPalette_Release(p[i]);
}

static void more_loads(void)
{
    static const int sets[][3] = {
        {F555, F555, F1555},  {F1555, F1555, F555},  {F888, F888, F8888}, {F8888, F8888, F888},
        {F1555, F555, F1555}, {F555, F1555, F1555},  {F565, F565, F555},  {FDXT1, FDXT1, F565},
        {F565, F565, FDXT1},  {FDXT1, FDXT1, FDXT1}, {F8888, F8888, F565},
    };
    int i, j, k;
    if (!dd4)
        return;
    put("-- Load between formats: the first dword of each level of the destination\r\n");
    for (i = 0; i < sizeof sets / sizeof sets[0]; i++)
        one_load(sets[i][0], sets[i][1], sets[i][2], SYS, 32, 0, 0);
    for (j = 0; j < 3; j++) {
        one_load(FP8, FP8, F565, SYS, 32, j, 0);
        one_load(F565, F565, FP8, SYS, 32, 0, j & 1);
        one_load(FP8, F565, FP8, SYS, 32, j & 1, j > 1);
    }
    for (k = 0; k < 2; k++) {
        DWORD where = k ? DDSCAPS_VIDEOMEMORY : SYS;
        put("- the same cases with caps %08X\r\n", where);
        one_load(F565, F565, F565, where, 32, 0, 0);
        one_load(F565, F565, F565, where, 16, 0, 0);
        one_load(F565, F4444, F565, where, 32, 0, 0);
        one_load(F4444, F4444, F565, where, 32, 0, 0);
        one_load(F555, F555, F1555, where, 32, 0, 0);
        for (i = 0; i < 4; i++)
            for (j = 0; j < 2; j++)
                one_load(FP8, FP8, FP8, where, 32, i, j);
    }
}

#ifndef WITHOUT_START3
/* The program again, for the cases in exclusive mode. After those of the
   first process CreateSurface in system memory never returned there. */
static void second_process(void)
{
    char line[] = "C:\\PRB\\DDMIP3.EXE exclusive";
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    zero(&si, sizeof si);
    si.cb = sizeof si;
    if (CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi))
        WaitForSingleObject(pi.hProcess, INFINITE);
}

void start(void)
{
    const char *line = GetCommandLineA();
    int second = lstrlenA(line) > 9 && !lstrcmpiA(line + lstrlenA(line) - 9, "exclusive");
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    CREATE create = (CREATE)GetProcAddress(lib, "DirectDrawCreate");
    HWND hwnd;
    HRESULT hr;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA(LOG2, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                      second ? OPEN_ALWAYS : CREATE_ALWAYS, 0, 0);
    SetFilePointer(log, 0, 0, FILE_END);
    hwnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "DDMIP3", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create ? create(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (SUCCEEDED(hr) && second) {
        exclusive(hwnd);
    } else if (SUCCEEDED(hr)) {
        IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
        IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
        chain_of_three(PLAIN);
        chain_of_three(VID);
        flipping_mipmap();
        one_gone(1);
        one_gone(2);
        more_loads();
        depth_buffers("a window", GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        put("-- a window\r\n");
        primaries("a window");
        if (dd4)
            IDirectDraw4_Release(dd4);
        IDirectDraw_Release(dd);
    }
    if (second) {
        put("done\r\n");
    } else {
        CloseHandle(log);
        second_process();
    }
    ExitProcess(0);
}
#endif

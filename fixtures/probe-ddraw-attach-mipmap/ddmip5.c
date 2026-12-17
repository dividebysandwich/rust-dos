/* DDMIP5.EXE: what Load leaves in the levels of a mipmap in video memory,
   where Lock and Blt don't give a Voodoo 3's texels: it draws with each
   level and reads the render target. With the helpers of the other four.
   Full screen at 640x480 in 16 bits, on IDirect3DDevice2 and 3 of the HAL.
   Writes C:\PRB\DDMIP5.TXT. */
#ifndef LOG2
#define LOG2 "C:\\PRB\\DDMIP5.TXT"
#define CASES loads_drawn
#endif
#define WITHOUT_START3
#define WITHOUT_START4
#include "ddmip4.c"

int _fltused;

static IDirectDrawSurface *target;
static IDirect3DDevice2 *device;

/* Draw with the texture `a` at the sizes of its levels, from 64x64 down,
   with the filter `min`, and write the pixel in the middle of each. */
static void drawn_with(IDirectDrawSurface *a, int levels, DWORD min)
{
    IDirect3DTexture2 *x = 0;
    D3DTEXTUREHANDLE handle = 0;
    D3DTLVERTEX v[4];
    DDSURFACEDESC d;
    HRESULT hr;
    int i, j, size, at;
    IDirectDrawSurface_QueryInterface(a, &IID_IDirect3DTexture2, (void **)&x);
    hr = x ? IDirect3DTexture2_GetHandle(x, device, &handle) : E_NOINTERFACE;
    if (hr)
        put("  GetHandle %08X\r\n", hr);
    IDirect3DDevice2_BeginScene(device);
    IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREHANDLE, handle);
    IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREMIN, min);
    for (hr = 0, i = 0, at = 0; i < levels; i++, at += 64) {
        size = 64 >> i;
        for (j = 0; j < 4; j++) {
            v[j].sx = (float)(at + (j & 1) * size);
            v[j].sy = (float)((j >> 1) * size);
            v[j].sz = .5f;
            v[j].rhw = 1;
            v[j].color = 0xFFFFFFFF;
            v[j].specular = 0xFF000000;
            v[j].tu = (float)(j & 1);
            v[j].tv = (float)(j >> 1);
        }
        hr |= IDirect3DDevice2_DrawPrimitive(device, D3DPT_TRIANGLESTRIP, D3DVT_TLVERTEX, v, 4, 0);
    }
    IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREHANDLE, 0);
    IDirect3DDevice2_EndScene(device);
    put("  drawn, TEXTUREMIN %d, ", min);
    put("%08X:", hr);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(target, NULL, &d, DDLOCK_WAIT, NULL);
    if (hr) {
        put(" Lock %08X\r\n", hr);
    } else {
        WORD p[4];
        for (i = 0; i < levels; i++) {
            size = 64 >> i;
            p[i] = ((WORD *)((BYTE *)d.lpSurface + size / 2 * d.lPitch))[i * 64 + size / 2];
        }
        IDirectDrawSurface_Unlock(target, NULL);
        for (i = 0; i < levels; i++)
            put(" %04X", p[i]);
        put("\r\n");
    }
    if (x)
        IDirect3DTexture2_Release(x);
}

static void drawn(IDirectDrawSurface *a, int levels)
{
    drawn_with(a, levels, D3DFILTER_MIPNEAREST);
    drawn_with(a, levels, D3DFILTER_MIPLINEAR);
    drawn_with(a, levels, D3DFILTER_LINEARMIPLINEAR);
    IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_MIPMAPLODBIAS, 0x3F800000);
    put("  MIPMAPLODBIAS 1:\r\n");
    drawn_with(a, levels, D3DFILTER_MIPNEAREST);
    IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_MIPMAPLODBIAS, 0);
    IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREMAPBLEND, D3DTBLEND_COPY);
    put("  TEXTUREMAPBLEND COPY:\r\n");
    drawn_with(a, levels, D3DFILTER_MIPNEAREST);
    IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREMAPBLEND, D3DTBLEND_MODULATE);
}

/* A palette whose entry i is grey, i * step. */
static IDirectDrawPalette *greys(int step)
{
    PALETTEENTRY e[256];
    IDirectDrawPalette *p = 0;
    int i;
    for (i = 0; i < 256; i++) {
        e[i].peRed = e[i].peGreen = e[i].peBlue = (BYTE)(i * step);
        e[i].peFlags = 0;
    }
    IDirectDraw_CreatePalette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, e, &p, NULL);
    return p;
}

static IDirect3DDevice3 *device3;

/* How many dwords of the card's memory, which a lock of the render target
   maps, hold the bytes of each of `levels` levels from `first` up. */
static void card_holds(const char *what, int first, int levels)
{
    DDSURFACEDESC d;
    DWORD n[4] = {0}, *p, *end, kb;
    HRESULT hr;
    int i;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(target, NULL, &d, DDLOCK_WAIT, NULL);
    if (hr) {
        put("  Lock %08X\r\n", hr);
        return;
    }
    /* VirtualQuery says nothing of what the driver maps. */
    p = (DWORD *)((DWORD)d.lpSurface & ~0xFFFF);
    end = p + 0x4000;
    for (i = 0; i < 256 && !IsBadReadPtr(p - 0x4000, 4); i++)
        p -= 0x4000;
    /* The card has 16 MB. */
    for (i = 0; i < 256 && end - p < 0x400000 && !IsBadReadPtr(end, 4); i++)
        end += 0x4000;
    kb = (DWORD)(end - p) >> 8;
    for (; p < end; p++) {
        DWORD k = (*p & 0xFF) - first;
        if (k < (DWORD)levels && *p == (*p & 0xFF) * 0x01010101)
            n[k]++;
    }
    IDirectDrawSurface_Unlock(target, NULL);
    put("  %s, dwords of each level", what);
    put(" in %u KB of the card's memory:", kb);
    for (i = 0; i < levels; i++)
        put(" %u", n[i]);
    put("\r\n");
}

/* The bytes in the middle of each level of `a` in video memory, which the
   driver doesn't lock: each one drawn as a texture of its own, and Load
   of the whole mipmap back into one in system memory (`f` its format),
   whose levels lock. Then one draw at the levels' sizes with the filters
   and the largest level set through IDirect3DDevice3. */
static void levels_read(IDirectDrawSurface *a, int f, int levels, int first)
{
    IDirectDrawSurface *at = a, *n, *back;
    IDirect3DTexture2 *x = 0, *y = 0;
    HRESULT hr;
    int i;
    card_holds("after Load", first, levels);
    put("  each level as a texture of its own:\r\n");
    IDirectDrawSurface_AddRef(at);
    /* An 8-bit level without a palette stops the driver. */
    for (i = 0; at && i < (f == FP8 ? 1 : levels); i++) {
        put("  level %d", i);
        drawn_with(at, 1, D3DFILTER_NEAREST);
        n = next(at, DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, &hr);
        IDirectDrawSurface_Release(at);
        at = n;
    }
    if (at)
        IDirectDrawSurface_Release(at);
    back = mip(64, f, SYS, levels);
    if (back) {
        if (f == FP8) {
            IDirectDrawPalette *p = greys(1);
            IDirectDrawSurface_SetPalette(back, p);
            IDirectDrawPalette_Release(p);
        }
        IDirectDrawSurface_QueryInterface(back, &IID_IDirect3DTexture2, (void **)&x);
        IDirectDrawSurface_QueryInterface(a, &IID_IDirect3DTexture2, (void **)&y);
        hr = x && y ? IDirect3DTexture2_Load(x, y) : E_NOINTERFACE;
        put("  Load back into system memory %08X,", hr);
        chain_bytes(back, 0);
        IDirectDrawSurface_Release(back);
    }
    if (device3 && y) {
        hr = IDirect3DDevice3_SetTextureStageState(device3, 0, D3DTSS_MINFILTER, D3DTFN_POINT);
        hr |= IDirect3DDevice3_SetTextureStageState(device3, 0, D3DTSS_MIPFILTER, D3DTFP_POINT);
        hr |= IDirect3DDevice3_SetTextureStageState(device3, 0, D3DTSS_MAXMIPLEVEL, 0);
        put("  stage states %08X\r\n", hr);
        drawn_with(a, levels, D3DFILTER_MIPNEAREST);
    }
    if (x)
        IDirect3DTexture2_Release(x);
    if (y)
        IDirect3DTexture2_Release(y);
}

/* Load of `n` attached levels of the formats `f` (the top) and `f2` (the
   others), each filled with a byte that no case before had, into a mipmap of format `g` and
   `to_n` levels. `from` palettes on the source's levels, `to` on the
   destination's. */
static int filled = 0x11;

static void load_drawn(int f, int f2, int g, int n, int to_n, int from, int to, int attached)
{
    IDirectDrawSurface *t[4] = {0};
    IDirectDrawPalette *p[8];
    IDirect3DTexture2 *x = 0, *y = 0;
    HRESULT hr;
    int i;
    for (i = 0; i < 8; i++)
        p[i] = greys(i + 1);
    put("%s and ", named[f]);
    put("%s into ", named[f2]);
    put("%s, %d levels into %d %s, ", named[g], n, to_n, attached ? "attached" : "complex");
    put("palettes on %d and %d, ", from, to);
    put("bytes from %02X:", filled);
    for (i = 0; i < n; i++) {
        s[i] = mip(64 >> i, i ? f2 : f, SYS, 0);
        if (i && s[i] && s[i - 1])
            put(" %08X", IDirectDrawSurface_AddAttachedSurface(s[i - 1], s[i]));
        if (s[i]) {
            IDirectDrawSurface4 *b = 0;
            IDirectDrawSurface_QueryInterface(s[i], &IID_IDirectDrawSurface4, (void **)&b);
            bytes(b, filled + i);
            IDirectDrawSurface4_Release(b);
            if (i < from)
                IDirectDrawSurface_SetPalette(s[i], p[i]);
        }
    }
    if (attached)
        for (i = 0; i < to_n; i++) {
            t[i] = mip(64 >> i, g, VMEM, 0);
            if (i && t[i] && t[i - 1])
                put(" %08X", IDirectDrawSurface_AddAttachedSurface(t[i - 1], t[i]));
        }
    else
        t[0] = mip(64, g, VMEM, to_n);
    if (s[0] && t[0]) {
        if (to)
            IDirectDrawSurface_SetPalette(t[0], p[4]);
        for (i = 1; i < to && t[i]; i++)
            IDirectDrawSurface_SetPalette(t[i], p[4 + i]);
        IDirectDrawSurface_QueryInterface(s[0], &IID_IDirect3DTexture2, (void **)&x);
        IDirectDrawSurface_QueryInterface(t[0], &IID_IDirect3DTexture2, (void **)&y);
        put("\r\n");
        if (f == g && f2 == g)
            card_holds("before Load", filled, to_n);
        hr = x && y ? IDirect3DTexture2_Load(y, x) : E_NOINTERFACE;
        put("  Load %08X\r\n", hr);
        /* The driver never comes back from a draw with an 8-bit texture
           that has no palette. */
        if (g != FP8 || to)
        {
            drawn(t[0], to_n);
            if (f == g && f2 == g)
                levels_read(t[0], g, to_n, filled);
        }
    } else
        put(" not made\r\n");
    if (x)
        IDirect3DTexture2_Release(x);
    if (y)
        IDirect3DTexture2_Release(y);
    drop(t, 4);
    drop(s, 4);
    for (i = 0; i < 8; i++)
        IDirectDrawPalette_Release(p[i]);
    filled += 4;
}

/* Which bytes of a source of format `f` the pixels of one of format `g`
   come from: the source's byte at (x, y) is x + 5 * y, and an 8-bit
   destination's palette is greys. Writes pixels of 64x64. */
static void bytes_drawn(int f, int g)
{
    static const int at[][2] = {
        {0, 0}, {1, 0}, {2, 0}, {3, 0}, {16, 0}, {31, 0}, {32, 0}, {63, 0}, {0, 1}, {1, 1}, {0, 2}, {0, 63},
        {31, 63}, {32, 63}, {63, 63},
    };
    IDirectDrawSurface *a = mip(64, f, SYS, 0), *b = mip(64, g, VMEM, 0);
    IDirectDrawPalette *p = greys(1);
    IDirect3DTexture2 *x = 0, *y = 0;
    DDSURFACEDESC d;
    HRESULT hr = E_FAIL;
    int i, j;
    put("%s into ", named[f]);
    put("%s: ", named[g]);
    if (a && b) {
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        hr = IDirectDrawSurface_Lock(a, NULL, &d, DDLOCK_WAIT, NULL);
        if (!hr) {
            /* The pitch of DXT is the size of all its blocks. */
            for (j = 0; j < (f == FDXT1 ? 1 : 64); j++)
                for (i = 0; i < d.lPitch; i++)
                    ((BYTE *)d.lpSurface)[j * d.lPitch + i] = (BYTE)(i + 5 * j);
            IDirectDrawSurface_Unlock(a, NULL);
        }
        put("pitch %d, ", d.lPitch);
        IDirectDrawSurface_SetPalette(b, p);
        IDirectDrawSurface_QueryInterface(a, &IID_IDirect3DTexture2, (void **)&x);
        IDirectDrawSurface_QueryInterface(b, &IID_IDirect3DTexture2, (void **)&y);
        hr = x && y ? IDirect3DTexture2_Load(y, x) : E_NOINTERFACE;
    }
    put("Load %08X\r\n", hr);
    if (hr == 0x88760037) {
        /* DDERR_EXCEPTION: 3dfx's driver 4.11.01.1151 doesn't return from
           what a program calls after it, so the log ends first. */
        put("done\r\n");
        ExitProcess(0);
    }
    if (!hr) {
        WORD v[15];
        drawn_with(b, 1, D3DFILTER_NEAREST);
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        if (!IDirectDrawSurface_Lock(target, NULL, &d, DDLOCK_WAIT, NULL)) {
            for (i = 0; i < 15; i++)
                v[i] = ((WORD *)((BYTE *)d.lpSurface + at[i][1] * d.lPitch))[at[i][0]];
            IDirectDrawSurface_Unlock(target, NULL);
            put("  pixels");
            for (i = 0; i < 15; i++)
                put(" %04X", v[i]);
            put("\r\n");
        }
    }
    if (x)
        IDirect3DTexture2_Release(x);
    if (y)
        IDirect3DTexture2_Release(y);
    if (a)
        IDirectDrawSurface_Release(a);
    if (b)
        IDirectDrawSurface_Release(b);
    IDirectDrawPalette_Release(p);
}

static void loads_drawn(void)
{
    static const int f[][3] = {
        {F565, F4444, F565},   {F4444, F4444, F565},   {F1555, F1555, F565},  {F565, F565, F1555},
        {F555, F555, F1555},   {F1555, F555, F1555},   {F4444, F4444, F1555}, {F565, F565, F4444},
        {F1555, F1555, F4444}, {F8888, F8888, F565},   {F8888, F8888, F1555}, {F8888, F8888, F4444},
        {F888, F888, F565},    {FP8, F565, F565},      {F565, FP8, F565},
    };
    int i, j;
    for (j = 0; j < 2; j++) {
        put("-- formats alike, into %s levels\r\n", j ? "attached" : "complex");
        load_drawn(F565, F565, F565, 4, 4, 0, 0, j);
        load_drawn(F1555, F1555, F1555, 4, 4, 0, 0, j);
        load_drawn(F4444, F4444, F4444, 4, 4, 0, 0, j);
        load_drawn(F565, F565, F565, 4, 2, 0, 0, j);
        load_drawn(F565, F565, F565, 2, 4, 0, 0, j);
        load_drawn(FP8, FP8, FP8, 4, 4, 4, 1, j);
        load_drawn(FP8, FP8, FP8, 4, 4, 1, 1, j);
        load_drawn(FP8, FP8, FP8, 4, 4, 0, 1, j);
        load_drawn(FP8, FP8, FP8, 4, 4, 4, 4, j);
        load_drawn(FP8, FP8, FP8, 4, 4, 4, 0, j);
        load_drawn(FP8, FP8, FP8, 4, 3, 4, 1, j);
    }
    put("-- other formats than the destination's\r\n");
    for (i = 0; i < sizeof f / sizeof f[0]; i++)
        load_drawn(f[i][0], f[i][1], f[i][2], 2, 2, 0, 0, 0);
    load_drawn(FP8, FP8, F565, 2, 2, 2, 0, 0);
    load_drawn(FP8, F565, FP8, 2, 2, 1, 1, 0);
    load_drawn(F565, F565, FP8, 2, 2, 0, 1, 0);
    put("-- the source's bytes, at 0,0 1,0 2,0 3,0 16,0 31,0 32,0 63,0 0,1 1,1 0,2 0,63 31,63 32,63 63,63\r\n");
    bytes_drawn(F565, F565);
    bytes_drawn(F4444, F565);
    bytes_drawn(FP8, F565);
    bytes_drawn(F888, F565);
    bytes_drawn(F8888, F565);
    bytes_drawn(FP8, FP8);
    bytes_drawn(F565, FP8);
    bytes_drawn(F8888, FP8);
    bytes_drawn(F565, F888);
    bytes_drawn(F565, F8888);
    /* Last, for what bytes_drawn says of DDERR_EXCEPTION. */
    bytes_drawn(F565, FDXT1);
    bytes_drawn(FDXT1, F565);
}

static void CASES(void);

void start(void)
{
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    CREATE create = (CREATE)GetProcAddress(lib, "DirectDrawCreate");
    IDirect3D3 *d3d3 = 0;
    IDirect3DViewport3 *view3 = 0;
    IDirectDrawSurface4 *target4 = 0;
    IDirect3DViewport2 *view = 0;
    D3DVIEWPORT2 vp;
    DDSURFACEDESC d;
    HWND hwnd;
    HRESULT hr;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA(LOG2, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, CREATE_ALWAYS, 0, 0);
    hwnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "DDMIP5", WS_POPUP, 0, 0, 64, 64, 0, 0, 0, 0);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    put("DirectDrawCreate %08X\r\n", hr = create(NULL, &dd, NULL));
    put("SetCooperativeLevel %08X\r\n",
        IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    put("SetDisplayMode %08X\r\n", IDirectDraw_SetDisplayMode(dd, 640, 480, 16));
    IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    IDirectDraw_QueryInterface(dd, &IID_IDirect3D3, (void **)&d3d3);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = 256;
    d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_VIDEOMEMORY;
    put("target %08X\r\n", IDirectDraw_CreateSurface(dd, &d, &target, NULL));
    if (target)
        IDirectDrawSurface_QueryInterface(target, &IID_IDirectDrawSurface4, (void **)&target4);
    hr = d3d3 && target4 ? IDirect3D3_CreateDevice(d3d3, &IID_IDirect3DHALDevice, target4, &device3, NULL) : E_FAIL;
    put("CreateDevice %08X\r\n", hr);
    if (device3)
        put("IDirect3DDevice2 of it %08X\r\n", IDirect3DDevice3_QueryInterface(device3, &IID_IDirect3DDevice2, (void **)&device));
    if (dd4 && device) {
        put("CreateViewport %08X\r\n", IDirect3D3_CreateViewport(d3d3, &view3, NULL));
        IDirect3DDevice3_AddViewport(device3, view3);
        IDirect3DViewport3_QueryInterface(view3, &IID_IDirect3DViewport2, (void **)&view);
        zero(&vp, sizeof vp);
        vp.dwSize = sizeof vp;
        vp.dwWidth = 256;
        vp.dwHeight = 64;
        vp.dvClipX = -1;
        vp.dvClipY = 1;
        vp.dvClipWidth = vp.dvClipHeight = 2;
        vp.dvMaxZ = 1;
        IDirect3DViewport2_SetViewport2(view, &vp);
        put("SetCurrentViewport %08X\r\n", IDirect3DDevice3_SetCurrentViewport(device3, view3));
        IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_ZENABLE, 0);
        IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
        IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_DITHERENABLE, 0);
        IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREMAPBLEND, D3DTBLEND_MODULATE);
        IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREMAG, D3DFILTER_NEAREST);
        IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_TEXTUREPERSPECTIVE, 1);
        {
            D3DDEVICEDESC hal, hel;
            DWORD bias = 0xDEADBEEF;
            zero(&hal, sizeof hal);
            zero(&hel, sizeof hel);
            hal.dwSize = hel.dwSize = sizeof hal;
            hr = IDirect3DDevice2_GetCaps(device, &hal, &hel);
            put("GetCaps %08X: ", hr);
            put("raster %08X, filters %08X, ", hal.dpcTriCaps.dwRasterCaps, hal.dpcTriCaps.dwTextureFilterCaps);
            put("texture %08X\r\n", hal.dpcTriCaps.dwTextureCaps);
            IDirect3DDevice2_GetRenderState(device, D3DRENDERSTATE_MIPMAPLODBIAS, &bias);
            put("MIPMAPLODBIAS %08X\r\n", bias);
        }
        CASES();
    }
    IDirectDraw_RestoreDisplayMode(dd);
    put("done\r\n");
    ExitProcess(0);
}

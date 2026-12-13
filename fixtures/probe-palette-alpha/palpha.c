/* Whether Direct3D takes a palettized texture's alpha from a palette
   made with DDPCAPS_ALPHA, and which alpha each legacy texture blend
   mode gives. Lemmings Revolution draws its sprites from 8-bit textures
   with such palettes, under D3DTBLEND_MODULATE and an alpha test.

   It logs the display's identifier and, for each Direct3D device that
   IDirect3D3 lists, its texture caps and blend caps and whether it
   offers 8-bit palettized textures. On the RGB device and the HAL it
   draws an 8x8 texture of four quadrants, palette entries 0 to 3:
   red with alpha 00, green with FF, blue with 80 and white with 40,
   over a 64x64 target of 16 bits cleared to gray (80,80,80), as one
   quad of vertices with diffuse 80FFFFFF. Each draw is logged with the
   target's pixel at the middle of each quadrant, read through Lock.
   The palettes: one made with DDPCAPS_ALPHA, and one with the same
   entries without it. The draws:
     MODULATE, blend SRCALPHA/INVSRCALPHA
     MODULATE, alpha test GREATER 239, no blend
     MODULATEMASK, blend
     MODULATEALPHA, blend
     DECAL, blend
     stage states: color MODULATE, alpha SELECTARG1(TEXTURE), blend
   Writes C:\PALPHA\PALPHA.TXT, then shuts Windows down. */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>

static const GUID iid_dd4 = {0x9c59509a, 0x39bd, 0x11d1,
                             {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID iid_d3d3 = {0xbb223240, 0xe72b, 0x11d0,
                              {0xa9, 0xb4, 0x00, 0xaa, 0x00, 0xc0, 0x99, 0x3e}};
static const GUID iid_tex2 = {0x93281502, 0x8cf8, 0x11d0,
                              {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
static const GUID iid_rgb = {0xa4665c60, 0x2673, 0x11cf,
                             {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID iid_hal = {0x84e63de0, 0x46aa, 0x11cf,
                             {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static char text[65536];
static char *out;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\PALPHA", NULL);
    file = CreateFileA("C:\\PALPHA\\PALPHA.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        FlushFileBuffers(file);
        CloseHandle(file);
    }
}

static HRESULT CALLBACK device_found(GUID *guid, char *description,
                                     char *name, D3DDEVICEDESC *hal,
                                     D3DDEVICEDESC *hel, void *context)
{
    D3DDEVICEDESC *d = hal->dwFlags ? hal : hel;
    (void)guid;
    (void)context;
    (void)description;
    out += wsprintfA(out,
                     "device \"%s\" %s texcaps %08lx texblend %08lx"
                     " alphacmp %08lx\r\n",
                     name, hal->dwFlags ? "hal" : "hel",
                     d->dpcTriCaps.dwTextureCaps,
                     d->dpcTriCaps.dwTextureBlendCaps,
                     d->dpcTriCaps.dwAlphaCmpCaps);
    return D3DENUMRET_OK;
}

static HRESULT CALLBACK format_found(DDPIXELFORMAT *f, void *context)
{
    if (f->dwFlags & DDPF_PALETTEINDEXED8)
        *(BOOL *)context = TRUE;
    return D3DENUMRET_OK;
}

struct target {
    IDirectDrawSurface4 *surface;
    IDirect3DDevice3 *device;
    IDirect3DViewport3 *viewport;
};

static void read_back(IDirectDrawSurface4 *s)
{
    static const int at[4][2] = {{16, 16}, {48, 16}, {16, 48}, {48, 48}};
    DDSURFACEDESC2 d;
    HRESULT hr;
    int i;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface4_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) {
        out += wsprintfA(out, " Lock %08lx\r\n", hr);
        return;
    }
    for (i = 0; i < 4; i++) {
        WORD v = *(WORD *)((BYTE *)d.lpSurface + at[i][1] * d.lPitch +
                           at[i][0] * 2);
        out += wsprintfA(out, " %04x", v);
    }
    out += wsprintfA(out, "\r\n");
    IDirectDrawSurface4_Unlock(s, NULL);
}

static void quad(struct target *t)
{
    D3DTLVERTEX v[4];
    D3DRECT r = {{0}, {0}, {64}, {64}};
    int i;
    HRESULT hr;
    zero(v, sizeof v);
    for (i = 0; i < 4; i++) {
        v[i].sx = (i & 1) ? 64.0f : 0.0f;
        v[i].sy = (i & 2) ? 64.0f : 0.0f;
        v[i].sz = 0.5f;
        v[i].rhw = 1.0f;
        v[i].color = 0x80FFFFFF;
        v[i].specular = 0xFF000000;
        v[i].tu = (i & 1) ? 1.0f : 0.0f;
        v[i].tv = (i & 2) ? 1.0f : 0.0f;
    }
    IDirect3DViewport3_Clear2(t->viewport, 1, &r, D3DCLEAR_TARGET,
                              0xFF808080, 1.0f, 0);
    hr = IDirect3DDevice3_BeginScene(t->device);
    if (SUCCEEDED(hr)) {
        hr = IDirect3DDevice3_DrawPrimitive(t->device, D3DPT_TRIANGLESTRIP,
                                            D3DFVF_TLVERTEX, v, 4, 0);
        IDirect3DDevice3_EndScene(t->device);
    }
    out += wsprintfA(out, "%08lx", hr);
    read_back(t->surface);
}

static void states(IDirect3DDevice3 *d, DWORD blend, BOOL blending,
                   BOOL test)
{
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREMAPBLEND,
                                    blend);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ALPHABLENDENABLE,
                                    blending);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_SRCBLEND,
                                    D3DBLEND_SRCALPHA);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_DESTBLEND,
                                    D3DBLEND_INVSRCALPHA);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ALPHATESTENABLE, test);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ALPHAREF, 239);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ALPHAFUNC,
                                    D3DCMP_GREATER);
}

static void draws(struct target *t, IDirect3DTexture2 *tex)
{
    IDirect3DDevice3 *d = t->device;
    HRESULT hr = IDirect3DDevice3_SetTexture(d, 0, tex);
    out += wsprintfA(out, "  SetTexture %08lx\r\n", hr);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ZENABLE, FALSE);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_CULLMODE,
                                    D3DCULL_NONE);
    IDirect3DDevice3_SetTextureStageState(d, 0, D3DTSS_MAGFILTER,
                                          D3DTFG_POINT);
    IDirect3DDevice3_SetTextureStageState(d, 0, D3DTSS_MINFILTER,
                                          D3DTFN_POINT);
    states(d, D3DTBLEND_MODULATE, TRUE, FALSE);
    out += wsprintfA(out, "  MODULATE blend: ");
    quad(t);
    states(d, D3DTBLEND_MODULATE, FALSE, TRUE);
    out += wsprintfA(out, "  MODULATE test: ");
    quad(t);
    states(d, D3DTBLEND_MODULATEMASK, TRUE, FALSE);
    out += wsprintfA(out, "  MODULATEMASK blend: ");
    quad(t);
    states(d, D3DTBLEND_MODULATEALPHA, TRUE, FALSE);
    out += wsprintfA(out, "  MODULATEALPHA blend: ");
    quad(t);
    states(d, D3DTBLEND_DECAL, TRUE, FALSE);
    out += wsprintfA(out, "  DECAL blend: ");
    quad(t);
    states(d, D3DTBLEND_MODULATE, TRUE, FALSE);
    IDirect3DDevice3_SetTextureStageState(d, 0, D3DTSS_COLOROP,
                                          D3DTOP_MODULATE);
    IDirect3DDevice3_SetTextureStageState(d, 0, D3DTSS_COLORARG1,
                                          D3DTA_TEXTURE);
    IDirect3DDevice3_SetTextureStageState(d, 0, D3DTSS_COLORARG2,
                                          D3DTA_DIFFUSE);
    IDirect3DDevice3_SetTextureStageState(d, 0, D3DTSS_ALPHAOP,
                                          D3DTOP_SELECTARG1);
    IDirect3DDevice3_SetTextureStageState(d, 0, D3DTSS_ALPHAARG1,
                                          D3DTA_TEXTURE);
    out += wsprintfA(out, "  stage SELECTARG1(TEXTURE) blend: ");
    quad(t);
    IDirect3DDevice3_SetTexture(d, 0, NULL);
}

/* An 8x8 texture with indices 0 to 3 in its quadrants, and its palette,
   made with `caps`; then the draws. */
static void texture(IDirectDraw4 *dd, struct target *t, DWORD memory,
                    DWORD caps)
{
    PALETTEENTRY pe[256];
    IDirectDrawPalette *pal = NULL;
    IDirectDrawSurface4 *s = NULL;
    IDirect3DTexture2 *tex = NULL;
    DDSURFACEDESC2 d;
    HRESULT hr;
    int x, y;
    zero(pe, sizeof pe);
    for (x = 4; x < 256; x++)
        pe[x].peFlags = 0xFF;
    pe[0].peRed = 0xFF;
    pe[0].peFlags = 0x00;
    pe[1].peGreen = 0xFF;
    pe[1].peFlags = 0xFF;
    pe[2].peBlue = 0xFF;
    pe[2].peFlags = 0x80;
    pe[3].peRed = pe[3].peGreen = pe[3].peBlue = 0xFF;
    pe[3].peFlags = 0x40;
    hr = IDirectDraw4_CreatePalette(dd, caps, pe, &pal, NULL);
    out += wsprintfA(out, " palette caps %08lx: CreatePalette %08lx", caps,
                     hr);
    if (SUCCEEDED(hr)) {
        PALETTEENTRY back[4];
        DWORD got = 0;
        IDirectDrawPalette_GetCaps(pal, &got);
        IDirectDrawPalette_GetEntries(pal, 0, 0, 4, back);
        out += wsprintfA(out, " GetCaps %08lx flags %02x %02x %02x %02x",
                         got, back[0].peFlags, back[1].peFlags,
                         back[2].peFlags, back[3].peFlags);
    }
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = d.dwHeight = 8;
    d.ddsCaps.dwCaps = DDSCAPS_TEXTURE | memory;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_PALETTEINDEXED8;
    d.ddpfPixelFormat.dwRGBBitCount = 8;
    hr = IDirectDraw4_CreateSurface(dd, &d, &s, NULL);
    out += wsprintfA(out, " CreateSurface %08lx", hr);
    if (FAILED(hr) || !pal)
        goto done;
    hr = IDirectDrawSurface4_SetPalette(s, pal);
    out += wsprintfA(out, " SetPalette %08lx\r\n", hr);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    if (SUCCEEDED(IDirectDrawSurface4_Lock(s, NULL, &d, DDLOCK_WAIT, NULL))) {
        for (y = 0; y < 8; y++)
            for (x = 0; x < 8; x++)
                ((BYTE *)d.lpSurface)[y * d.lPitch + x] =
                    (BYTE)((x >= 4) | (y >= 4) << 1);
        IDirectDrawSurface4_Unlock(s, NULL);
    }
    hr = IDirectDrawSurface4_QueryInterface(s, &iid_tex2, (void **)&tex);
    if (SUCCEEDED(hr)) {
        draws(t, tex);
        IDirect3DTexture2_Release(tex);
    }
done:
    out += wsprintfA(out, "\r\n");
    save();
    if (s)
        IDirectDrawSurface4_Release(s);
    if (pal)
        IDirectDrawPalette_Release(pal);
}

static void device(IDirectDraw4 *dd, IDirect3D3 *d3d, const GUID *guid,
                   const char *name, DWORD memory)
{
    struct target t;
    DDSURFACEDESC2 d;
    D3DVIEWPORT2 vp;
    BOOL p8 = FALSE;
    HRESULT hr;
    zero(&t, sizeof t);
    out += wsprintfA(out, "== %s\r\n", name);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | memory;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = DDPF_RGB;
    d.ddpfPixelFormat.dwRGBBitCount = 16;
    d.ddpfPixelFormat.dwRBitMask = 0xF800;
    d.ddpfPixelFormat.dwGBitMask = 0x07E0;
    d.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = IDirectDraw4_CreateSurface(dd, &d, &t.surface, NULL);
    out += wsprintfA(out, "target CreateSurface %08lx\r\n", hr);
    if (FAILED(hr))
        return;
    hr = IDirect3D3_CreateDevice(d3d, guid, t.surface, &t.device, NULL);
    out += wsprintfA(out, "CreateDevice %08lx\r\n", hr);
    if (FAILED(hr))
        goto done;
    IDirect3DDevice3_EnumTextureFormats(t.device, format_found, &p8);
    out += wsprintfA(out, "offers P8 textures: %d\r\n", p8);
    hr = IDirect3D3_CreateViewport(d3d, &t.viewport, NULL);
    if (FAILED(hr))
        goto done;
    IDirect3DDevice3_AddViewport(t.device, t.viewport);
    zero(&vp, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = vp.dwHeight = 64;
    vp.dvClipX = -1.0f;
    vp.dvClipY = 1.0f;
    vp.dvClipWidth = vp.dvClipHeight = 2.0f;
    vp.dvMaxZ = 1.0f;
    IDirect3DViewport3_SetViewport2(t.viewport, &vp);
    IDirect3DDevice3_SetCurrentViewport(t.device, t.viewport);
    texture(dd, &t, DDSCAPS_SYSTEMMEMORY, DDPCAPS_8BIT | DDPCAPS_ALPHA);
    texture(dd, &t, DDSCAPS_SYSTEMMEMORY, DDPCAPS_8BIT);
    if (memory == DDSCAPS_VIDEOMEMORY) {
        texture(dd, &t, DDSCAPS_VIDEOMEMORY, DDPCAPS_8BIT | DDPCAPS_ALPHA);
        texture(dd, &t, DDSCAPS_VIDEOMEMORY, DDPCAPS_8BIT);
    }
    IDirect3DViewport3_Release(t.viewport);
done:
    if (t.device)
        IDirect3DDevice3_Release(t.device);
    IDirectDrawSurface4_Release(t.surface);
    save();
}

void entry(void)
{
    IDirectDraw *dd1 = NULL;
    IDirectDraw4 *dd = NULL;
    IDirect3D3 *d3d = NULL;
    DDDEVICEIDENTIFIER id;
    DWORD v = GetVersion();
    HWND wnd;
    HRESULT hr;
    out = text;
    out += wsprintfA(out, "GetVersion %08lx\r\n", v);
    hr = DirectDrawCreate(NULL, &dd1, NULL);
    out += wsprintfA(out, "DirectDrawCreate %08lx\r\n", hr);
    if (FAILED(hr))
        goto end;
    IDirectDraw_QueryInterface(dd1, &iid_dd4, (void **)&dd);
    IDirectDraw_QueryInterface(dd1, &iid_d3d3, (void **)&d3d);
    if (!dd || !d3d) {
        out += wsprintfA(out, "no IDirectDraw4 or IDirect3D3\r\n");
        goto end;
    }
    zero(&id, sizeof id);
    hr = IDirectDraw4_GetDeviceIdentifier(dd, &id, 0);
    out += wsprintfA(out, "GetDeviceIdentifier %08lx driver \"%s\" \"%s\"\r\n",
                     hr, id.szDriver, id.szDescription);
    IDirect3D3_EnumDevices(d3d, device_found, NULL);
    wnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "PALPHA",
                          WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL,
                          NULL, NULL);
    hr = IDirectDraw4_SetCooperativeLevel(
        dd, wnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_FPUSETUP);
    out += wsprintfA(out, "SetCooperativeLevel %08lx\r\n", hr);
    hr = IDirectDraw4_SetDisplayMode(dd, 640, 480, 16, 0, 0);
    out += wsprintfA(out, "SetDisplayMode %08lx\r\n", hr);
    save();
    device(dd, d3d, &iid_rgb, "RGB", DDSCAPS_SYSTEMMEMORY);
    device(dd, d3d, &iid_hal, "HAL", DDSCAPS_VIDEOMEMORY);
    IDirectDraw4_RestoreDisplayMode(dd);
    IDirectDraw4_SetCooperativeLevel(dd, wnd, DDSCL_NORMAL);
    DestroyWindow(wnd);
end:
    out += wsprintfA(out, "done\r\n");
    save();
    if (!(v & 0x80000000))
        ExitProcess(0);
    ExitWindowsEx(EWX_SHUTDOWN, 0);
    ExitProcess(0);
}

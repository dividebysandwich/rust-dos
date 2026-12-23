/* D3DSTAGE.EXE: what a texture stage 0 whose COLOROP is DISABLE draws on
   Windows 98 SE while a texture is bound to it and ALPHAOP names the
   texture, next to the other colour and alpha operations, with a texture
   and with none, then with a second stage on, and with a texture whose
   texels all have its colour key. It draws through IDirect3DDevice3 on the RGB device and
   the HAL, into a 16-bit surface (in video memory for a
   HAL), and writes the colour in the middle of the surface, with
   blending off and with SRCALPHA and INVSRCALPHA, which shows the
   alpha. Writes C:\PRB\D3DSTAGE.TXT. Built without the C runtime
   (build.cmd). */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>

int _fltused;
static HANDLE log;
static IDirectDraw *dd;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    /* Opened and closed for each line, so that the file's length on the
       disk counts each line even if the program stops. */
    log = CreateFileA("C:\\PRB\\D3DSTAGE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    CloseHandle(log);
}

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static IDirect3DDevice3 *d3;
static IDirect3D3 *i3;
static IDirect3DViewport3 *view;
static IDirectDrawSurface4 *target;

typedef struct {
    float x, y, z, rhw;
    DWORD color;
    float u, v;
} TVERTEX;

/* Fill the target with blue. */
static void clear(void)
{
    DDBLTFX fx;
    zero(&fx, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0x001F;
    IDirectDrawSurface4_Blt(target, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

/* The colour in the middle of the target. The card may still be drawing
   when Lock returns, so a blue pixel is read again for up to 200 ms. */
static WORD middle(void)
{
    DDSURFACEDESC2 sd;
    WORD p;
    DWORD from = GetTickCount();
again:
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    if (IDirectDrawSurface4_Lock(target, 0, &sd, DDLOCK_WAIT, 0))
        return 0xDEAD;
    p = ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[32];
    IDirectDrawSurface4_Unlock(target, 0);
    if (p == 0x001F && GetTickCount() - from < 200) {
        Sleep(10);
        goto again;
    }
    return p;
}

/* A green quad over the whole surface, its alpha C0. */
static WORD quad(HRESULT *hr)
{
    TVERTEX v[4];
    int i;
    zero(v, sizeof v);
    for (i = 0; i < 4; i++) {
        v[i].x = i & 1 ? 64.0f : 0;
        v[i].y = i & 2 ? 16.0f : 0;
        v[i].z = .5f;
        v[i].rhw = 1;
        v[i].color = 0xC000FF00;
        v[i].u = i & 1 ? 1.0f : 0;
        v[i].v = i & 2 ? 1.0f : 0;
    }
    clear();
    IDirect3DDevice3_BeginScene(d3);
    *hr = IDirect3DDevice3_DrawPrimitive(d3, D3DPT_TRIANGLESTRIP,
        D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1, v, 4, 0);
    IDirect3DDevice3_EndScene(d3);
    return middle();
}

/* A 16x16 texture whose texels are all `texel`, 4-4-4-4, or 5-6-5 with
   `hal` 4 (video memory) and 5 (system memory). */
static HRESULT texture(int hal, WORD texel, IDirect3DTexture2 **out)
{
    DDSURFACEDESC2 sd;
    IDirectDraw4 *dd4;
    IDirectDrawSurface4 *s = 0;
    HRESULT hr;
    int x, y;
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = sd.dwHeight = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_TEXTURE | (hal && hal != 5 ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_ALPHAPIXELS;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRGBAlphaBitMask = 0xF000;
    sd.ddpfPixelFormat.dwRBitMask = 0xF00;
    sd.ddpfPixelFormat.dwGBitMask = 0xF0;
    sd.ddpfPixelFormat.dwBBitMask = 0xF;
    if (hal >= 4) {
        sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
        sd.ddpfPixelFormat.dwRGBAlphaBitMask = 0;
        sd.ddpfPixelFormat.dwRBitMask = 0xF800;
        sd.ddpfPixelFormat.dwGBitMask = 0x7E0;
        sd.ddpfPixelFormat.dwBBitMask = 0x1F;
    } else if (hal >= 2) {
        /* Its color key is the texel itself, so every texel is keyed, or
           another one, so none is. */
        sd.dwFlags |= DDSD_CKSRCBLT;
        sd.ddckCKSrcBlt.dwColorSpaceLowValue = hal == 2 ? texel : 0x000F;
        sd.ddckCKSrcBlt.dwColorSpaceHighValue = hal == 2 ? texel : 0x000F;
    }
    hr = IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    if (!hr)
        hr = IDirectDraw4_CreateSurface(dd4, &sd, &s, 0);
    if (!hr)
        hr = IDirectDrawSurface4_Lock(s, 0, &sd, DDLOCK_WAIT, 0);
    if (!hr) {
        for (y = 0; y < 16; y++)
            for (x = 0; x < 16; x++)
                ((WORD *)((BYTE *)sd.lpSurface + y * sd.lPitch))[x] = texel;
        IDirectDrawSurface4_Unlock(s, 0);
        hr = IDirectDrawSurface4_QueryInterface(s, &IID_IDirect3DTexture2, (void **)out);
    }
    return hr;
}

static void draws(IDirect3DTexture2 *tex)
{
    static const DWORD ops[4] = { D3DTOP_DISABLE, D3DTOP_SELECTARG1, D3DTOP_SELECTARG2, D3DTOP_MODULATE };
    static const char *const names[4] = { "DISABLE", "SELECTARG1", "SELECTARG2", "MODULATE" };
    static const DWORD args[2] = { D3DTA_TEXTURE, D3DTA_TFACTOR };
    static const char *const from[2] = { "texture", "factor" };
    int c, a, g;
    put("  %s\r\n", tex ? "a texture bound" : "no texture");
    for (g = 0; g < 2; g++)
        for (c = 0; c < 4; c++)
            for (a = 0; a < 4; a++) {
                HRESULT s = 0, h1, h2;
                WORD plain, blended;
                s |= IDirect3DDevice3_SetTexture(d3, 0, tex);
                s |= IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_COLOROP, ops[c]);
                s |= IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_COLORARG1, args[g]);
                s |= IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_COLORARG2, D3DTA_DIFFUSE);
                s |= IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_ALPHAOP, ops[a]);
                s |= IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_ALPHAARG1, args[g]);
                s |= IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_ALPHAARG2, D3DTA_DIFFUSE);
                IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHABLENDENABLE, 0);
                plain = quad(&h1);
                IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHABLENDENABLE, 1);
                blended = quad(&h2);
                put("    ARG1 %s, COLOROP %s, ALPHAOP %s: %04X, blended %04X, %08lX %08lX %08lX\r\n",
                    from[g], names[c], names[a], plain, blended, s, h1, h2);
            }
}

static void stage(DWORD n, IDirect3DTexture2 *tex, DWORD cop, DWORD aop)
{
    IDirect3DDevice3_SetTexture(d3, n, tex);
    IDirect3DDevice3_SetTextureStageState(d3, n, D3DTSS_COLOROP, cop);
    IDirect3DDevice3_SetTextureStageState(d3, n, D3DTSS_COLORARG1, D3DTA_TEXTURE);
    IDirect3DDevice3_SetTextureStageState(d3, n, D3DTSS_COLORARG2, D3DTA_CURRENT);
    IDirect3DDevice3_SetTextureStageState(d3, n, D3DTSS_ALPHAOP, aop);
    IDirect3DDevice3_SetTextureStageState(d3, n, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
    IDirect3DDevice3_SetTextureStageState(d3, n, D3DTSS_ALPHAARG2, D3DTA_CURRENT);
    IDirect3DDevice3_SetTextureStageState(d3, n, D3DTSS_TEXCOORDINDEX, 0);
}

/* Both stages on: which alpha stage 1 gets and gives. */
static void two(IDirect3DTexture2 *tex, IDirect3DTexture2 *second, DWORD cop, const char *name)
{
    static const DWORD ops[4] = { D3DTOP_DISABLE, D3DTOP_SELECTARG1, D3DTOP_SELECTARG2, D3DTOP_MODULATE };
    static const char *const names[4] = { "DISABLE", "SELECTARG1", "SELECTARG2", "MODULATE" };
    int a, b;
    put("  two stages, COLOROP %s then MODULATE\r\n", name);
    for (a = 0; a < 4; a++)
        for (b = 0; b < 4; b++) {
            HRESULT v, h1, h2;
            DWORD passes = 0;
            WORD plain, blended;
            stage(0, tex, cop, ops[a]);
            stage(1, second, D3DTOP_MODULATE, ops[b]);
            v = IDirect3DDevice3_ValidateDevice(d3, &passes);
            IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHABLENDENABLE, 0);
            plain = quad(&h1);
            IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHABLENDENABLE, 1);
            blended = quad(&h2);
            put("    ALPHAOP %s then %s: %04X, blended %04X, valid %08lX, %lu passes, %08lX %08lX\r\n",
                names[a], names[b], plain, blended, v, passes, h1, h2);
        }
    stage(1, 0, D3DTOP_DISABLE, D3DTOP_DISABLE);
}

/* A texture whose texels all have its color key, with the stage on and
   off: a quad that the key cuts out leaves the blue. */
static void keyed(IDirect3DTexture2 *tex)
{
    HRESULT h1, h2;
    WORD on, off;
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHABLENDENABLE, 0);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_COLORKEYENABLE, 1);
    stage(0, tex, D3DTOP_SELECTARG1, D3DTOP_SELECTARG1);
    on = quad(&h1);
    stage(0, tex, D3DTOP_DISABLE, D3DTOP_SELECTARG1);
    off = quad(&h2);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_COLORKEYENABLE, 0);
    put("  every texel keyed: COLOROP SELECTARG1 %04X, DISABLE %04X, %08lX %08lX\r\n", on, off, h1, h2);
}

/* One line: the pixel without and with blending, and ValidateDevice. */
static void drawn(const char *what, const char *a, const char *b)
{
    HRESULT v, h1, h2;
    DWORD passes = 0;
    WORD plain, blended;
    v = IDirect3DDevice3_ValidateDevice(d3, &passes);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHABLENDENABLE, 0);
    plain = quad(&h1);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHABLENDENABLE, 1);
    blended = quad(&h2);
    put("    %s %s %s: %04X, blended %04X, valid %08lX, %lu passes, %08lX %08lX\r\n", what, a, b,
        plain, blended, v, passes, h1, h2);
}

/* The other operations beside a DISABLE, stage 1 on after a stage 0 that
   is off, and stage 1 with the diffuse alpha as its ALPHAARG2. */
static void others(IDirect3DTexture2 *tex, IDirect3DTexture2 *second)
{
    static const DWORD ops[4] = { D3DTOP_DISABLE, D3DTOP_SELECTARG1, D3DTOP_SELECTARG2, D3DTOP_MODULATE };
    static const char *const names[4] = { "DISABLE", "SELECTARG1", "SELECTARG2", "MODULATE" };
    static const DWORD more[8] = { D3DTOP_MODULATE2X, D3DTOP_MODULATE4X, D3DTOP_ADD, D3DTOP_ADDSIGNED,
        D3DTOP_SUBTRACT, D3DTOP_BLENDDIFFUSEALPHA, D3DTOP_BLENDTEXTUREALPHA, D3DTOP_BLENDCURRENTALPHA };
    static const char *const called[8] = { "MODULATE2X", "MODULATE4X", "ADD", "ADDSIGNED", "SUBTRACT",
        "BLENDDIFFUSEALPHA", "BLENDTEXTUREALPHA", "BLENDCURRENTALPHA" };
    int a, b;
    put("  other operations\r\n");
    for (a = 0; a < 8; a++) {
        stage(0, tex, D3DTOP_DISABLE, more[a]);
        drawn("COLOROP DISABLE, ALPHAOP", called[a], "");
    }
    for (a = 0; a < 8; a++) {
        stage(0, tex, more[a], D3DTOP_DISABLE);
        drawn("COLOROP", called[a], "ALPHAOP DISABLE");
    }
    put("  two stages, COLOROP DISABLE then MODULATE\r\n");
    for (a = 0; a < 4; a++)
        for (b = 0; b < 4; b++) {
            stage(0, tex, D3DTOP_DISABLE, ops[a]);
            stage(1, second, D3DTOP_MODULATE, ops[b]);
            drawn("ALPHAOP", names[a], names[b]);
        }
    put("  two stages, COLOROP SELECTARG1 then MODULATE, the second ALPHAARG2 DIFFUSE\r\n");
    for (a = 0; a < 4; a++)
        for (b = 0; b < 4; b++) {
            stage(0, tex, D3DTOP_SELECTARG1, ops[a]);
            stage(1, second, D3DTOP_MODULATE, ops[b]);
            IDirect3DDevice3_SetTextureStageState(d3, 1, D3DTSS_ALPHAARG2, D3DTA_DIFFUSE);
            drawn("ALPHAOP", names[a], names[b]);
        }
    stage(1, 0, D3DTOP_DISABLE, D3DTOP_DISABLE);
}

/* The diffuse alpha as stage 1's ALPHAARG1, beside its texture's and the
   current alpha, and a stage 0 whose texture has no alpha. */
static void arguments(IDirect3DTexture2 *tex, IDirect3DTexture2 *second, IDirect3DTexture2 *opaque)
{
    static const DWORD ops[4] = { D3DTOP_DISABLE, D3DTOP_SELECTARG1, D3DTOP_SELECTARG2, D3DTOP_MODULATE };
    static const char *const names[4] = { "DISABLE", "SELECTARG1", "SELECTARG2", "MODULATE" };
    static const struct { DWORD a1, a2; const char *name; } args[4] = {
        { D3DTA_DIFFUSE, D3DTA_TEXTURE, "DIFFUSE and TEXTURE" },
        { D3DTA_DIFFUSE, D3DTA_CURRENT, "DIFFUSE and CURRENT" },
        { D3DTA_TEXTURE, D3DTA_DIFFUSE, "TEXTURE and DIFFUSE" },
        { D3DTA_TEXTURE, D3DTA_CURRENT, "TEXTURE and CURRENT" },
    };
    int o, g, a, b;
    for (o = 0; o < 2; o++)
        for (g = 0; g < 4; g++) {
            if (!o && g > 1)
                break; /* drawn above */
            put("  two stages, COLOROP SELECTARG1 then MODULATE, stage 0's texture %s, the second's "
                "alpha arguments %s\r\n", o ? "without alpha" : "with alpha", args[g].name);
            for (a = 0; a < 4; a++)
                for (b = 1; b < 4; b++) {
                    stage(0, o ? opaque : tex, D3DTOP_SELECTARG1, ops[a]);
                    stage(1, second, D3DTOP_MODULATE, ops[b]);
                    IDirect3DDevice3_SetTextureStageState(d3, 1, D3DTSS_ALPHAARG1, args[g].a1);
                    IDirect3DDevice3_SetTextureStageState(d3, 1, D3DTSS_ALPHAARG2, args[g].a2);
                    drawn("ALPHAOP", names[a], names[b]);
                }
        }
    stage(1, 0, D3DTOP_DISABLE, D3DTOP_DISABLE);
}

/* An alpha test that lets the diffuse alpha (C0) through and neither the
   textures' (88 and 44) nor their product with it. A quad that it cuts
   out leaves the blue. */
static void tested(IDirect3DTexture2 *tex, IDirect3DTexture2 *second)
{
    put("  alpha test, GREATEREQUAL A0\r\n");
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHAREF, 0xA0);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHAFUNC, D3DCMP_GREATEREQUAL);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHATESTENABLE, 1);
    stage(0, tex, D3DTOP_SELECTARG1, D3DTOP_SELECTARG1);
    drawn("COLOROP SELECTARG1, ALPHAOP", "SELECTARG1", "");
    stage(0, tex, D3DTOP_SELECTARG1, D3DTOP_DISABLE);
    drawn("COLOROP SELECTARG1, ALPHAOP", "DISABLE", "");
    stage(0, tex, D3DTOP_DISABLE, D3DTOP_SELECTARG1);
    drawn("COLOROP DISABLE, ALPHAOP", "SELECTARG1", "");
    stage(0, tex, D3DTOP_SELECTARG1, D3DTOP_SELECTARG1);
    stage(1, second, D3DTOP_MODULATE, D3DTOP_DISABLE);
    drawn("two stages, ALPHAOP", "SELECTARG1", "DISABLE");
    stage(0, tex, D3DTOP_SELECTARG1, D3DTOP_DISABLE);
    stage(1, second, D3DTOP_MODULATE, D3DTOP_SELECTARG2);
    drawn("two stages, ALPHAOP", "DISABLE", "SELECTARG2");
    stage(1, 0, D3DTOP_DISABLE, D3DTOP_DISABLE);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ALPHATESTENABLE, 0);
}

/* A texture with a colour key, with each ALPHAOP. */
static void keys(IDirect3DTexture2 *tex, const char *what)
{
    static const DWORD ops[4] = { D3DTOP_DISABLE, D3DTOP_SELECTARG1, D3DTOP_SELECTARG2, D3DTOP_MODULATE };
    static const char *const names[4] = { "DISABLE", "SELECTARG1", "SELECTARG2", "MODULATE" };
    int a;
    put("  %s, COLOROP SELECTARG1\r\n", what);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_COLORKEYENABLE, 1);
    for (a = 0; a < 4; a++) {
        stage(0, tex, D3DTOP_SELECTARG1, ops[a]);
        drawn("ALPHAOP", names[a], "");
    }
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_COLORKEYENABLE, 0);
}

/* What the device says of the texture factor. */
static void factor(void)
{
    D3DDEVICEDESC hw, sw;
    DWORD state = 0, arg = 0, passes = 0;
    HRESULT v;
    zero(&hw, sizeof hw);
    zero(&sw, sizeof sw);
    hw.dwSize = sizeof hw;
    sw.dwSize = sizeof sw;
    IDirect3DDevice3_GetCaps(d3, &hw, &sw);
    IDirect3DDevice3_SetTexture(d3, 0, 0);
    IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
    IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_COLORARG1, D3DTA_TFACTOR);
    IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1);
    IDirect3DDevice3_SetTextureStageState(d3, 0, D3DTSS_ALPHAARG1, D3DTA_TFACTOR);
    IDirect3DDevice3_GetRenderState(d3, D3DRENDERSTATE_TEXTUREFACTOR, &state);
    IDirect3DDevice3_GetTextureStageState(d3, 0, D3DTSS_COLORARG1, &arg);
    v = IDirect3DDevice3_ValidateDevice(d3, &passes);
    put("  factor %08lX, COLORARG1 %lX, valid %08lX, %lu passes\r\n", state, arg, v, passes);
    put("  stages %u, textures %u at once\r\n",
        hw.dwDevCaps ? hw.wMaxTextureBlendStages : sw.wMaxTextureBlendStages,
        hw.dwDevCaps ? hw.wMaxSimultaneousTextures : sw.wMaxSimultaneousTextures);
}

static void one(const GUID *id, const char *name, int hal)
{
    DDSURFACEDESC2 sd;
    IDirectDraw4 *dd4 = 0;
    IDirect3DTexture2 *tex = 0, *second = 0, *key = 0, *opaque = 0;
    D3DVIEWPORT2 vp;
    HRESULT hr;

    put("- %s\r\n", name);
    d3 = 0, i3 = 0, view = 0, target = 0;
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 64;
    sd.dwHeight = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE
        | (hal ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0xF800;
    sd.ddpfPixelFormat.dwGBitMask = 0x7E0;
    sd.ddpfPixelFormat.dwBBitMask = 0x1F;
    hr = IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    if (!hr)
        hr = IDirectDraw4_CreateSurface(dd4, &sd, &target, 0);
    if (!hr)
        hr = IDirectDraw4_QueryInterface(dd4, &IID_IDirect3D3, (void **)&i3);
    if (!hr)
        hr = IDirect3D3_CreateViewport(i3, &view, 0);
    if (!hr)
        hr = IDirect3D3_CreateDevice(i3, id, target, &d3, 0);
    if (!hr)
        hr = texture(hal, 0x8F00, &tex);
    if (!hr)
        hr = texture(hal, 0x4FFF, &second);
    put("  made %08lX\r\n", hr);
    if (hr)
        return;
    zero(&vp, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = 64;
    vp.dwHeight = 16;
    vp.dvClipX = -1;
    vp.dvClipY = 1;
    vp.dvClipWidth = 2;
    vp.dvClipHeight = 2;
    vp.dvMaxZ = 1;
    IDirect3DDevice3_AddViewport(d3, view);
    IDirect3DViewport3_SetViewport2(view, &vp);
    IDirect3DDevice3_SetCurrentViewport(d3, view);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_ZENABLE, 0);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_DITHERENABLE, 0);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_SRCBLEND, D3DBLEND_SRCALPHA);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_DESTBLEND, D3DBLEND_INVSRCALPHA);
    IDirect3DDevice3_SetRenderState(d3, D3DRENDERSTATE_TEXTUREFACTOR, 0x40FFFFFF);
    draws(tex);
    draws(0);
    factor();
    two(tex, second, D3DTOP_SELECTARG1, "SELECTARG1");
    others(tex, second);
    tested(tex, second);
    /* The first texture is red, so its product with the green is black:
       a white one shows the alpha in the blended blue. */
    IDirect3DTexture2_Release(tex);
    if (!texture(hal, 0x8FFF, &tex))
        two(tex, second, D3DTOP_MODULATE, "MODULATE");
    IDirect3DTexture2_Release(tex);
    if (!texture(hal, 0x8F00, &tex) && !texture(hal ? 4 : 5, 0xF800, &opaque))
        arguments(tex, second, opaque);
    hr = texture(hal ? 2 : 0, 0x8F00, &key);
    if (hal && !hr) {
        keyed(key);
        keys(key, "every texel keyed");
        IDirect3DTexture2_Release(key);
        if (!texture(3, 0x8F00, &key))
            keys(key, "no texel keyed");
    }
}

static GUID ids[8];
static char names[8][40];
static int hals[8], found;

static HRESULT CALLBACK seen(GUID *id, char *desc, char *name, D3DDEVICEDESC *hw, D3DDEVICEDESC *sw, void *p)
{
    put("device %s\r\n", name);
    if (found < 8) {
        ids[found] = *id;
        lstrcpynA(names[found], name, 40);
        hals[found++] = hw->dcmColorModel != 0;
    }
    return D3DENUMRET_OK;
}

void start(void)
{
    IDirect3D2 *e;
    HRESULT hr;
    HRESULT(WINAPI * create)(GUID *, IDirectDraw **, IUnknown *);
    int i;

    log = CreateFileA("C:\\PRB\\D3DSTAGE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    CloseHandle(log);
    create = (void *)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hr = create(0, &dd, 0);
    put("DirectDrawCreate %08lX\r\n", hr);
    if (!hr)
        hr = IDirectDraw_SetCooperativeLevel(dd, 0, DDSCL_NORMAL);
    if (!hr)
        hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&e);
    if (!hr)
        hr = IDirect3D2_EnumDevices(e, seen, 0);
    put("EnumDevices %08lX\r\n", hr);
    put("Each line has the 5-6-5 colours drawn over blue (001F) by a quad\r\n"
        "whose vertices are green with alpha C0. The texture is red with\r\n"
        "alpha 88, and the texture factor white with alpha 40. The second\r\n"
        "stage's texture is white with alpha 44.\r\n");
    for (i = 0; i < found; i++)
        if (hals[i] || names[i][1] == 'G')
            one(&ids[i], names[i], hals[i]);
    put("done\r\n");
    ExitProcess(0);
}
